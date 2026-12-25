//! Hosts Audio Unit (v2) plugins, macOS's native plugin format: find them, instantiate one, send it
//! MIDI and pull audio from it. Instances are built on the UI thread and rendered on the audio
//! thread; `render` and `midi` never allocate.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSView, NSWindow, NSWindowStyleMask};
use objc2_audio_toolbox::{
    AURenderCallbackStruct, AudioComponent, AudioComponentCopyName, AudioComponentDescription,
    AudioComponentFindNext, AudioComponentInstanceDispose, AudioComponentInstanceNew, AudioUnit,
    AudioUnitCocoaViewInfo, AudioUnitGetParameter, AudioUnitGetProperty, AudioUnitGetPropertyInfo,
    AudioUnitInitialize, AudioUnitParameterInfo, AudioUnitRender, AudioUnitRenderActionFlags,
    AudioUnitSetParameter, AudioUnitSetProperty, AudioUnitUninitialize, MusicDeviceMIDIEvent,
};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags,
};
use objc2_core_foundation::{
    CFData, CFPropertyListCreateData, CFPropertyListCreateWithData, CFPropertyListFormat,
    CFRetained, CFString, CFType, CFURL,
};
use objc2_foundation::{NSBundle, NSSize, NSString, NSURL};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::sync::Mutex;

const fn fourcc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
static SAFE_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn disable_plugins() {
    SAFE_MODE.store(true, std::sync::atomic::Ordering::Release);
}
pub fn safe_mode() -> bool {
    SAFE_MODE.load(std::sync::atomic::Ordering::Acquire)
}

pub const INSTRUMENT: u32 = fourcc(b"aumu");
pub const EFFECT: u32 = fourcc(b"aufx");
// From AudioUnitProperties.h / CoreAudioBaseTypes.h.
const PROP_CLASS_INFO: u32 = 0;
const PROP_COCOA_UI: u32 = 31;
const PROP_STREAM_FORMAT: u32 = 8;
thread_local!(static OFFLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Runs `f` with the instances it opens kept out of the live registry, so an export or bounce
/// doesn't take over the windows and state of the plugins that are playing.
pub fn offline<T>(f: impl FnOnce() -> T) -> T {
    let was = OFFLINE.replace(true);
    let out = f();
    OFFLINE.set(was);
    out
}

const PROP_LATENCY: u32 = 12; // kAudioUnitProperty_Latency
const PROP_MAX_FRAMES: u32 = 14;
const PROP_PARAMETER_LIST: u32 = 3;
const PROP_SET_RENDER_CALLBACK: u32 = 23;
const PROP_PARAMETER_INFO: u32 = 4;
const PARAM_HAS_CF_NAME: u32 = 1 << 27;
const PARAM_CF_NAME_RELEASE: u32 = 1 << 4;
const PARAM_WRITABLE: u32 = 1 << 31;
const SCOPE_GLOBAL: u32 = 0;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;
const FORMAT_LPCM: u32 = fourcc(b"lpcm");
const FLAGS_FLOAT_PACKED_NONINTERLEAVED: u32 = 1 | (1 << 3) | (1 << 5);

/// An installed plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Plugin {
    pub kind: u32,
    pub sub: u32,
    pub maker: u32,
}

impl Plugin {
    fn desc(self) -> AudioComponentDescription {
        AudioComponentDescription {
            componentType: self.kind,
            componentSubType: self.sub,
            componentManufacturer: self.maker,
            componentFlags: 0,
            componentFlagsMask: 0,
        }
    }

    fn component(self) -> Option<AudioComponent> {
        let mut d = self.desc();
        let c = unsafe { AudioComponentFindNext(null_mut(), NonNull::from(&mut d)) };
        (!c.is_null()).then_some(c)
    }
}

fn name_of(c: AudioComponent) -> String {
    let mut s: *const CFString = std::ptr::null();
    if unsafe { AudioComponentCopyName(c, NonNull::from(&mut s)) } != 0 {
        return "Unknown plugin".into();
    }
    NonNull::new(s as *mut CFString).map_or_else(
        || "Unknown plugin".into(),
        |p| unsafe { CFRetained::from_raw(p) }.to_string(),
    )
}

/// Installed plugins of one kind (INSTRUMENT or EFFECT) with their "Maker: Name" titles, sorted.
pub fn list(kind: u32) -> Vec<(Plugin, String)> {
    if safe_mode() {
        return vec![];
    }
    let mut want = Plugin {
        kind,
        sub: 0,
        maker: 0,
    }
    .desc();
    let mut out = vec![];
    let mut c: AudioComponent = null_mut();
    loop {
        c = unsafe { AudioComponentFindNext(c, NonNull::from(&mut want)) };
        if c.is_null() {
            break;
        }
        let mut d = want;
        if unsafe { objc2_audio_toolbox::AudioComponentGetDescription(c, NonNull::from(&mut d)) }
            == 0
        {
            out.push((
                Plugin {
                    kind: d.componentType,
                    sub: d.componentSubType,
                    maker: d.componentManufacturer,
                },
                name_of(c),
            ));
        }
    }
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}

/// Where a running instance sits: a channel (by id) or a mixer effect slot (track, slot).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Chan(u32),
    Fx(usize, usize),
}

/// The newest instance opened for each slot (as a unit pointer), so the UI thread can reach the
/// instance the audio thread renders: hosts may read state and show views alongside rendering.
static LIVE: Mutex<Vec<(Slot, usize)>> = Mutex::new(Vec::new());

thread_local! {
    /// Open plugin windows (main thread only) with the unit each one shows.
    static WINDOWS: RefCell<Vec<(usize, Retained<NSWindow>)>> = const { RefCell::new(Vec::new()) };
}

fn live(slot: Slot) -> Option<AudioUnit> {
    LIVE.lock()
        .ok()?
        .iter()
        .find(|(s, _)| *s == slot)
        .map(|&(_, u)| u as AudioUnit)
}

/// The full state of the instance in `slot` (its preset and every setting), as plist bytes.
pub fn state_of(slot: Slot) -> Option<Vec<u8>> {
    read_state(live(slot)?)
}

/// A parameter's current value on the instance in `slot`.
pub fn param_of(slot: Slot, id: u32) -> Option<f32> {
    let mut v = 0.0f32;
    (unsafe { AudioUnitGetParameter(live(slot)?, id, SCOPE_GLOBAL, 0, NonNull::from(&mut v)) } == 0)
        .then_some(v)
}

/// Puts a saved state back on the instance running in `slot` (for undo).
pub fn restore(slot: Slot, bytes: &[u8]) -> bool {
    live(slot).is_some_and(|unit| write_state(unit, bytes))
}

/// Forgets the instance in `slot`, which is about to be replaced: its state isn't the project's.
pub fn forget(slot: Slot) {
    if let Ok(mut live) = LIVE.lock() {
        live.retain(|(s, _)| *s != slot);
    }
}

/// Whether any plugin window is on screen. Main thread only.
pub fn any_window_open() -> bool {
    WINDOWS.with_borrow(|ws| ws.iter().any(|(_, w)| w.isVisible()))
}

fn read_state(unit: AudioUnit) -> Option<Vec<u8>> {
    let mut plist: *mut CFType = null_mut();
    let mut size = size_of::<*mut CFType>() as u32;
    if unsafe {
        AudioUnitGetProperty(
            unit,
            PROP_CLASS_INFO,
            SCOPE_GLOBAL,
            0,
            NonNull::from(&mut plist).cast(),
            NonNull::from(&mut size),
        )
    } != 0
    {
        return None;
    }
    // The caller owns the returned property list.
    let plist = unsafe { CFRetained::from_raw(NonNull::new(plist)?) };
    let data = unsafe {
        CFPropertyListCreateData(
            None,
            Some(&plist),
            CFPropertyListFormat::BinaryFormat_v1_0,
            0,
            null_mut(),
        )
    }?;
    Some(data.to_vec())
}

fn write_state(unit: AudioUnit, bytes: &[u8]) -> bool {
    let data = CFData::from_bytes(bytes);
    let Some(plist) =
        (unsafe { CFPropertyListCreateWithData(None, Some(&data), 0, null_mut(), null_mut()) })
    else {
        return false;
    };
    let ptr: *const CFType = &*plist;
    unsafe {
        AudioUnitSetProperty(
            unit,
            PROP_CLASS_INFO,
            SCOPE_GLOBAL,
            0,
            (&ptr as *const *const CFType).cast(),
            size_of::<*const CFType>() as u32,
        ) == 0
    }
}

/// An AudioUnit as the Cocoa UI protocol declares it (`ComponentInstance`), so objc2's
/// message-send type check matches the factory's method signature.
#[repr(transparent)]
struct ComponentInstance(AudioUnit);

unsafe impl objc2::Encode for ComponentInstance {
    const ENCODING: objc2::Encoding = objc2::Encoding::Pointer(&objc2::Encoding::Struct(
        "ComponentInstanceRecord",
        &[objc2::Encoding::Array(1, &objc2::Encoding::LongLong)],
    ));
}

/// The plugin's own editor view, from its Cocoa UI factory. None for plugins without one.
fn cocoa_view(unit: AudioUnit) -> Option<Retained<NSView>> {
    let mut size = 0u32;
    if unsafe {
        AudioUnitGetPropertyInfo(unit, PROP_COCOA_UI, SCOPE_GLOBAL, 0, &mut size, null_mut())
    } != 0
        || (size as usize) < size_of::<AudioUnitCocoaViewInfo>()
    {
        return None;
    }
    // A bundle URL followed by one or more class names, all owned by us.
    let mut buf = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
    if unsafe {
        AudioUnitGetProperty(
            unit,
            PROP_COCOA_UI,
            SCOPE_GLOBAL,
            0,
            NonNull::from(&mut buf[..]).cast(),
            NonNull::from(&mut size),
        )
    } != 0
    {
        return None;
    }
    let url = unsafe { CFRetained::from_raw(NonNull::new(buf[0] as *mut CFURL)?) };
    let names: Vec<CFRetained<CFString>> = buf[1..size as usize / size_of::<usize>()]
        .iter()
        .filter_map(|&p| NonNull::new(p as *mut CFString))
        .map(|p| unsafe { CFRetained::from_raw(p) })
        .collect();
    // CFURL and NSURL are toll-free bridged.
    let bundle = NSBundle::bundleWithURL(unsafe { &*(&*url as *const CFURL as *const NSURL) })?;
    let class = bundle.classNamed(&NSString::from_str(&names.first()?.to_string()))?;
    let factory: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![class, new] };
    unsafe {
        objc2::msg_send![&*factory?, uiViewForAudioUnit: ComponentInstance(unit), withSize: NSSize::new(800.0, 600.0)]
    }
}

/// Opens (or brings forward) the editor window of the instance in `slot`. Main thread only.
pub fn show_window(slot: Slot, title: &str) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let unit = live(slot).ok_or("The plugin isn't running.")?;
    if let Some(w) = WINDOWS.with_borrow(|ws| {
        ws.iter()
            .find(|(u, _)| *u == unit as usize)
            .map(|(_, w)| w.clone())
    }) {
        w.makeKeyAndOrderFront(None);
        return Ok(());
    }
    let view = cocoa_view(unit).ok_or("This plugin has no window of its own; use the sliders.")?;
    let style =
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
    let win = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            view.frame(),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // We keep our own reference; AppKit must not free the window on close as well.
    unsafe { win.setReleasedWhenClosed(false) };
    win.setTitle(&NSString::from_str(title));
    win.setContentView(Some(&view));
    win.center();
    win.makeKeyAndOrderFront(None);
    WINDOWS.with_borrow_mut(|ws| ws.push((unit as usize, win)));
    Ok(())
}

fn close_where(f: impl Fn(usize) -> bool) {
    if MainThreadMarker::new().is_none() {
        return;
    }
    let mut closing = vec![];
    WINDOWS.with_borrow_mut(|ws| {
        ws.retain(|(u, w)| {
            if f(*u) {
                closing.push(w.clone());
                false
            } else {
                true
            }
        })
    });
    for w in closing {
        w.close();
    }
}

/// Closes every plugin window (before the instances behind them go away). Main thread only.
pub fn close_windows() {
    close_where(|_| true);
}

/// Parameter lists by plugin, read once from a throwaway instance.
static PARAMS: Mutex<Vec<(Plugin, std::sync::Arc<Vec<ParamInfo>>)>> = Mutex::new(Vec::new());

/// A plugin's parameters (empty if it can't be opened). Cached; call off the audio thread.
pub fn params_of(p: Plugin) -> std::sync::Arc<Vec<ParamInfo>> {
    if let Some(hit) = PARAMS
        .lock()
        .ok()
        .and_then(|c| c.iter().find(|x| x.0 == p).map(|x| x.1.clone()))
    {
        return hit;
    }
    let info = std::sync::Arc::new(
        Au::new(p, 44_100.0, 512)
            .map(|au| au.params())
            .unwrap_or_default(),
    );
    if let Ok(mut c) = PARAMS.lock() {
        c.push((p, info.clone()));
    }
    info
}

/// One automatable plugin parameter.
#[derive(Clone, Debug)]
pub struct ParamInfo {
    pub id: u32,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// Two-channel AudioBufferList (the C struct ends in a 1-element array; this is its 2-buffer layout).
#[repr(C)]
struct StereoList {
    count: u32,
    bufs: [AudioBuffer; 2],
}

/// A running plugin instance rendering non-interleaved stereo f32.
pub struct Au {
    unit: AudioUnit,
    left: Vec<f32>,
    right: Vec<f32>,
    list: Box<StereoList>,
    time: f64,
    /// Frames the plugin reports it delays audio by.
    // shortcut: read once when opened; a plugin whose latency changes with its settings is realigned after reopening.
    pub latency: usize,
    /// Effects pull their input from here through `pull_input` (boxed so its address stays put).
    input: Box<[Vec<f32>; 2]>,
}

/// The effect's render callback: copies our input block into the buffers the plugin asks to fill.
unsafe extern "C-unwind" fn pull_input(
    refcon: NonNull<c_void>,
    _: NonNull<AudioUnitRenderActionFlags>,
    _: NonNull<AudioTimeStamp>,
    _: u32,
    frames: u32,
    data: *mut AudioBufferList,
) -> i32 {
    let input = unsafe { &mut *refcon.as_ptr().cast::<[Vec<f32>; 2]>() };
    let Some(list) = (unsafe { data.as_mut() }) else {
        return -50;
    };
    let n = (list.mNumberBuffers as usize).min(2);
    let bufs = unsafe { std::slice::from_raw_parts_mut(list.mBuffers.as_mut_ptr(), n) };
    let frames = (frames as usize).min(input[0].len());
    for (b, src) in bufs.iter_mut().zip(input.iter_mut()) {
        if b.mData.is_null() {
            b.mData = src.as_mut_ptr().cast();
        } else {
            let dst = unsafe { std::slice::from_raw_parts_mut(b.mData.cast::<f32>(), frames) };
            dst.copy_from_slice(&src[..frames]);
        }
        b.mDataByteSize = (frames * 4) as u32;
    }
    0
}

// The AU is only ever touched by one thread at a time: built on the UI thread, then moved to the audio thread.
unsafe impl Send for Au {}

fn check(status: i32, what: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{what} failed (OSStatus {status})"))
    }
}

impl Au {
    /// Instantiates and initializes `p` at `sr`, rendering at most `max_frames` per call.
    pub fn new(p: Plugin, sr: f32, max_frames: u32) -> Result<Au, String> {
        if safe_mode() {
            return Err("Audio Units disabled in Safe Mode".into());
        }
        let c = p.component().ok_or("plugin not found")?;
        let mut unit: AudioUnit = null_mut();
        check(
            unsafe { AudioComponentInstanceNew(c, NonNull::from(&mut unit)) },
            "opening the plugin",
        )?;
        // From here `au` owns the instance, so any early return disposes it.
        let n = max_frames as usize;
        let mut au = Au {
            unit,
            left: vec![0.0; n],
            right: vec![0.0; n],
            list: Box::new(StereoList {
                count: 2,
                bufs: [AudioBuffer {
                    mNumberChannels: 1,
                    mDataByteSize: 0,
                    mData: null_mut(),
                }; 2],
            }),
            time: 0.0,
            latency: 0,
            input: Box::new([vec![0.0; n], vec![0.0; n]]),
        };
        let fmt = AudioStreamBasicDescription {
            mSampleRate: sr as f64,
            mFormatID: FORMAT_LPCM,
            mFormatFlags: FLAGS_FLOAT_PACKED_NONINTERLEAVED,
            mBytesPerPacket: 4,
            mFramesPerPacket: 1,
            mBytesPerFrame: 4,
            mChannelsPerFrame: 2,
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        let set = |prop, scope, data: *const c_void, size: usize| unsafe {
            AudioUnitSetProperty(unit, prop, scope, 0, data, size as u32)
        };
        let fmt_ptr = &fmt as *const _ as *const c_void;
        check(
            set(PROP_STREAM_FORMAT, SCOPE_OUTPUT, fmt_ptr, size_of_val(&fmt)),
            "setting the output format",
        )?;
        if p.kind == EFFECT {
            check(
                set(PROP_STREAM_FORMAT, SCOPE_INPUT, fmt_ptr, size_of_val(&fmt)),
                "setting the input format",
            )?;
            let cb = AURenderCallbackStruct {
                inputProc: Some(pull_input),
                inputProcRefCon: (&mut *au.input as *mut [Vec<f32>; 2]).cast(),
            };
            check(
                set(
                    PROP_SET_RENDER_CALLBACK,
                    SCOPE_INPUT,
                    &cb as *const _ as *const c_void,
                    size_of_val(&cb),
                ),
                "connecting the effect input",
            )?;
        }
        check(
            set(
                PROP_MAX_FRAMES,
                SCOPE_GLOBAL,
                &max_frames as *const u32 as *const c_void,
                4,
            ),
            "setting the block size",
        )?;
        check(
            unsafe { AudioUnitInitialize(unit) },
            "initializing the plugin",
        )?;
        let (mut secs, mut size) = (0.0f64, size_of::<f64>() as u32);
        if unsafe {
            AudioUnitGetProperty(
                unit,
                PROP_LATENCY,
                SCOPE_GLOBAL,
                0,
                NonNull::from(&mut secs).cast(),
                NonNull::from(&mut size),
            )
        } == 0
        {
            au.latency = (secs.clamp(0.0, 1.0) * sr as f64).round() as usize;
        }
        Ok(au)
    }

    /// The plugin's writable global parameters. Call on the UI thread.
    pub fn params(&self) -> Vec<ParamInfo> {
        let mut size = 0u32;
        if unsafe {
            AudioUnitGetPropertyInfo(
                self.unit,
                PROP_PARAMETER_LIST,
                SCOPE_GLOBAL,
                0,
                &mut size,
                null_mut(),
            )
        } != 0
            || size == 0
        {
            return vec![];
        }
        let mut ids = vec![0u32; size as usize / 4];
        if unsafe {
            AudioUnitGetProperty(
                self.unit,
                PROP_PARAMETER_LIST,
                SCOPE_GLOBAL,
                0,
                NonNull::from(&mut ids[..]).cast(),
                NonNull::from(&mut size),
            )
        } != 0
        {
            return vec![];
        }
        ids.truncate(size as usize / 4);
        ids.into_iter()
            .filter_map(|id| {
                let mut info: AudioUnitParameterInfo = unsafe { std::mem::zeroed() };
                let mut sz = size_of::<AudioUnitParameterInfo>() as u32;
                if unsafe {
                    AudioUnitGetProperty(
                        self.unit,
                        PROP_PARAMETER_INFO,
                        SCOPE_GLOBAL,
                        id,
                        NonNull::from(&mut info).cast(),
                        NonNull::from(&mut sz),
                    )
                } != 0
                {
                    return None;
                }
                let flags = info.flags.0;
                let cf = (flags & PARAM_HAS_CF_NAME != 0)
                    .then_some(info.cfNameString)
                    .filter(|p| !p.is_null());
                let name = match cf {
                    Some(p) if flags & PARAM_CF_NAME_RELEASE != 0 => {
                        unsafe { CFRetained::from_raw(NonNull::new_unchecked(p as *mut CFString)) }
                            .to_string()
                    }
                    Some(p) => unsafe { &*p }.to_string(),
                    None => unsafe { std::ffi::CStr::from_ptr(info.name.as_ptr()) }
                        .to_string_lossy()
                        .into_owned(),
                };
                (flags & PARAM_WRITABLE != 0 && info.maxValue > info.minValue).then_some(
                    ParamInfo {
                        id,
                        name,
                        min: info.minValue,
                        max: info.maxValue,
                        default: info.defaultValue,
                    },
                )
            })
            .collect()
    }

    /// Registers this instance as the one playing in `slot` (for windows and state capture).
    pub fn tag(&self, slot: Slot) {
        if OFFLINE.get() {
            return;
        }
        if let Ok(mut live) = LIVE.lock() {
            live.retain(|(s, _)| *s != slot);
            live.push((slot, self.unit as usize));
        }
    }

    /// Restores a state from `state`. False if the plugin rejects it.
    pub fn set_state(&mut self, bytes: &[u8]) -> bool {
        write_state(self.unit, bytes)
    }

    /// A global parameter's current value. Real-time safe.
    pub fn get_param(&self, id: u32) -> f32 {
        let mut v = 0.0f32;
        unsafe { AudioUnitGetParameter(self.unit, id, SCOPE_GLOBAL, 0, NonNull::from(&mut v)) };
        v
    }

    /// Sets a global parameter. Real-time safe.
    pub fn set_param(&mut self, id: u32, value: f32) {
        unsafe { AudioUnitSetParameter(self.unit, id, SCOPE_GLOBAL, 0, value, 0) };
    }

    /// Runs an effect over one block of input (≤ max_frames) and returns its output.
    pub fn process(&mut self, inl: &[f32], inr: &[f32]) -> (&[f32], &[f32]) {
        let n = inl.len().min(self.input[0].len());
        self.input[0][..n].copy_from_slice(&inl[..n]);
        self.input[1][..n].copy_from_slice(&inr[..n]);
        self.render(n)
    }

    /// Silences every held note (MIDI "all notes off" and "all sound off").
    pub fn all_notes_off(&mut self) {
        self.midi(0xB0, 123, 0, 0);
        self.midi(0xB0, 120, 0, 0);
    }

    /// Sends a MIDI channel message, `offset` frames into the next render.
    pub fn midi(&mut self, status: u8, d1: u8, d2: u8, offset: u32) {
        unsafe { MusicDeviceMIDIEvent(self.unit, status as u32, d1 as u32, d2 as u32, offset) };
    }

    /// Renders `frames` (≤ max_frames) and returns (left, right). Silence if the plugin fails.
    pub fn render(&mut self, frames: usize) -> (&[f32], &[f32]) {
        let frames = frames.min(self.left.len());
        let bytes = (frames * 4) as u32;
        // The plugin may swap in its own buffer pointers, so point them back at ours every call.
        self.list.bufs[0] = AudioBuffer {
            mNumberChannels: 1,
            mDataByteSize: bytes,
            mData: self.left.as_mut_ptr().cast(),
        };
        self.list.bufs[1] = AudioBuffer {
            mNumberChannels: 1,
            mDataByteSize: bytes,
            mData: self.right.as_mut_ptr().cast(),
        };
        let mut ts: AudioTimeStamp = unsafe { std::mem::zeroed() };
        ts.mSampleTime = self.time;
        ts.mFlags = AudioTimeStampFlags::SampleTimeValid;
        let mut flags = AudioUnitRenderActionFlags(0);
        let list = NonNull::from(&mut *self.list).cast();
        let ok = unsafe {
            AudioUnitRender(
                self.unit,
                &mut flags,
                NonNull::from(&ts),
                0,
                frames as u32,
                list,
            )
        } == 0;
        self.time += frames as f64;
        let (l, r) = (
            self.list.bufs[0].mData as *const f32,
            self.list.bufs[1].mData as *const f32,
        );
        if !ok || l.is_null() || r.is_null() {
            self.left[..frames].fill(0.0);
            self.right[..frames].fill(0.0);
        } else {
            // SAFETY: after a successful render each buffer pointer holds `frames` samples.
            unsafe {
                take_output(&mut self.left, l, frames);
                take_output(&mut self.right, r, frames);
            }
        }
        (&self.left[..frames], &self.right[..frames])
    }
}

/// Copies `frames` of plugin output at `src` into `dst` (unless it is already there), silencing
/// anything non-finite so one bad sample can't poison the effects after it.
///
/// # Safety
/// `src` must point to `frames` readable floats: `dst` itself or a buffer the plugin owns.
unsafe fn take_output(dst: &mut [f32], src: *const f32, frames: usize) {
    if src != dst.as_ptr() {
        dst[..frames].copy_from_slice(unsafe { std::slice::from_raw_parts(src, frames) });
    }
    for x in &mut dst[..frames] {
        if !x.is_finite() {
            *x = 0.0;
        }
    }
}

/// An AU effect running inside the per-sample mixer: buffers one block in, renders, and plays the
/// result back a block later (BLOCK frames of latency, 0.7 ms at 48 kHz).
pub struct AuFx {
    pub au: Au,
    inl: [f32; crate::engine::BLOCK],
    inr: [f32; crate::engine::BLOCK],
    out: [(f32, f32); crate::engine::BLOCK],
    idx: usize,
}

impl AuFx {
    pub fn new(au: Au) -> Self {
        AuFx {
            au,
            inl: [0.0; crate::engine::BLOCK],
            inr: [0.0; crate::engine::BLOCK],
            out: [(0.0, 0.0); crate::engine::BLOCK],
            idx: 0,
        }
    }

    /// The plugin's own delay plus the block buffered here.
    pub fn latency(&self) -> usize {
        self.au.latency + crate::engine::BLOCK
    }

    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let o = self.out[self.idx];
        self.inl[self.idx] = l;
        self.inr[self.idx] = r;
        self.idx += 1;
        if self.idx == crate::engine::BLOCK {
            self.idx = 0;
            let (ol, or) = self.au.process(&self.inl, &self.inr);
            for (d, (a, b)) in self.out.iter_mut().zip(ol.iter().zip(or)) {
                *d = (*a, *b);
            }
        }
        o
    }
}

impl Drop for Au {
    fn drop(&mut self) {
        let me = self.unit as usize;
        // A window must close before its unit is disposed.
        // shortcut: an instance dropped off the main thread can't close its window; the app closes them all before restarting audio.
        close_where(|u| u == me);
        if let Ok(mut live) = LIVE.lock() {
            live.retain(|(_, u)| *u != me);
        }
        unsafe {
            AudioUnitUninitialize(self.unit);
            AudioComponentInstanceDispose(self.unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Apple's General MIDI synth, present on every Mac.
    const DLS: Plugin = Plugin {
        kind: INSTRUMENT,
        sub: fourcc(b"dls "),
        maker: fourcc(b"appl"),
    };

    fn energy(au: &mut Au, blocks: usize) -> f32 {
        let mut e = 0.0;
        for _ in 0..blocks {
            let (l, r) = au.render(512);
            assert!(l.iter().chain(r).all(|x| x.is_finite()));
            e += l.iter().chain(r).map(|x| x * x).sum::<f32>();
        }
        e
    }

    #[test]
    fn apple_synth_plays_a_note() {
        assert!(
            list(INSTRUMENT).iter().any(|(p, _)| *p == DLS),
            "DLS synth missing from the list"
        );
        let mut au = Au::new(DLS, 48_000.0, 512).unwrap();
        assert!(energy(&mut au, 20) < 1e-6, "silent before any note");
        au.midi(0x90, 60, 110, 0);
        let on = energy(&mut au, 40);
        assert!(on > 0.01, "note on is audible: {on}");
        au.midi(0x80, 60, 0, 0);
        energy(&mut au, 200); // let the release ring out
        assert!(energy(&mut au, 20) < on * 0.01, "note off stops it");
    }

    #[test]
    fn parameters_list_and_set() {
        let delay = Plugin {
            kind: EFFECT,
            sub: fourcc(b"dely"),
            maker: fourcc(b"appl"),
        };
        let mut au = Au::new(delay, 48_000.0, 512).unwrap();
        let ps = au.params();
        assert!(
            ps.len() >= 3 && ps.iter().all(|p| !p.name.is_empty() && p.max > p.min),
            "{ps:?}"
        );
        au.set_param(ps[0].id, ps[0].max);
    }

    #[test]
    fn effect_processes_its_input() {
        // Apple's peak limiter at defaults passes a quiet sine through (after its lookahead).
        let lim = Plugin {
            kind: EFFECT,
            sub: fourcc(b"lmtr"),
            maker: fourcc(b"appl"),
        };
        let mut au = Au::new(lim, 48_000.0, 512).unwrap();
        let sine: Vec<f32> = (0..512).map(|i| (i as f32 * 0.05).sin() * 0.1).collect();
        let mut e = 0.0;
        for _ in 0..20 {
            let (l, r) = au.process(&sine, &sine);
            assert!(l.iter().chain(r).all(|x| x.is_finite()));
            e += l.iter().map(|x| x * x).sum::<f32>();
        }
        let input = sine.iter().map(|x| x * x).sum::<f32>() * 20.0;
        assert!(e > input * 0.5 && e < input * 1.5, "out {e} vs in {input}");
        // And silence in gives silence out.
        let zero = [0.0f32; 512];
        for _ in 0..40 {
            au.process(&zero, &zero);
        }
        assert!(au.process(&zero, &zero).0.iter().all(|x| x.abs() < 1e-4));
    }

    #[test]
    fn state_survives_a_reopen() {
        use crate::project::{PluginParams, b64_decode, b64_encode};
        for n in 0..10 {
            let b: Vec<u8> = (0..n).map(|i| (i * 37 + 5) as u8).collect();
            assert_eq!(b64_decode(&b64_encode(&b)).unwrap(), b);
        }
        let delay = Plugin {
            kind: EFFECT,
            sub: fourcc(b"dely"),
            maker: fourcc(b"appl"),
        };
        let mut pp = PluginParams::new("Delay", delay);
        let (a, b) = (Slot::Fx(900, 0), Slot::Fx(900, 1));
        let ids: Vec<ParamInfo> = Au::new(delay, 48_000.0, 512).unwrap().params();
        let mut au = pp.open(48_000.0, 512, a).unwrap();
        // A change made in the plugin's own window, which the project knows nothing about.
        let target = ids[1].min + (ids[1].max - ids[1].min) * 0.37;
        au.set_param(ids[1].id, target);
        assert_eq!(param_of(a, ids[1].id), Some(target));
        pp.state = Some(b64_encode(&state_of(a).expect("delay has a state")));
        let _again = pp.open(48_000.0, 512, b).unwrap();
        let got = param_of(b, ids[1].id).unwrap();
        assert!(
            (got - target).abs() < 1e-4,
            "restored {got}, wanted {target}"
        );
        // Undo puts an earlier state back on a running instance.
        let before = state_of(b).unwrap();
        let mut again = _again;
        again.set_param(ids[1].id, ids[1].min);
        assert!(restore(b, &before));
        assert!((param_of(b, ids[1].id).unwrap() - target).abs() < 1e-4);
        drop(au);
        assert!(
            state_of(a).is_none(),
            "a dropped instance leaves the registry"
        );
    }

    #[test]
    fn effects_list_and_open() {
        let fx = list(EFFECT);
        assert!(!fx.is_empty());
        // Apple's built-in delay opens as a stereo float effect.
        let delay = Plugin {
            kind: EFFECT,
            sub: fourcc(b"dely"),
            maker: fourcc(b"appl"),
        };
        assert!(fx.iter().any(|(p, _)| *p == delay));
        Au::new(delay, 48_000.0, 512).unwrap();
    }
}
