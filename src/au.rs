//! Hosts Audio Unit (v2) plugins, macOS's native plugin format: find them, instantiate one, send it
//! MIDI and pull audio from it. Instances are built on the UI thread and rendered on the audio
//! thread; `render` and `midi` never allocate.

use objc2_audio_toolbox::{
    AudioComponent, AudioComponentCopyName, AudioComponentDescription, AudioComponentFindNext, AudioComponentInstanceDispose, AudioComponentInstanceNew, AudioUnit, AudioUnitInitialize,
    AURenderCallbackStruct, AudioUnitGetProperty, AudioUnitGetPropertyInfo, AudioUnitParameterInfo, AudioUnitRender, AudioUnitRenderActionFlags, AudioUnitSetParameter, AudioUnitSetProperty, AudioUnitUninitialize,
    MusicDeviceMIDIEvent,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags};
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

const fn fourcc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
pub const INSTRUMENT: u32 = fourcc(b"aumu");
pub const EFFECT: u32 = fourcc(b"aufx");
// From AudioUnitProperties.h / CoreAudioBaseTypes.h.
const PROP_STREAM_FORMAT: u32 = 8;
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
        AudioComponentDescription { componentType: self.kind, componentSubType: self.sub, componentManufacturer: self.maker, componentFlags: 0, componentFlagsMask: 0 }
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
    NonNull::new(s as *mut CFString).map_or_else(|| "Unknown plugin".into(), |p| unsafe { CFRetained::from_raw(p) }.to_string())
}

/// Installed plugins of one kind (INSTRUMENT or EFFECT) with their "Maker: Name" titles, sorted.
pub fn list(kind: u32) -> Vec<(Plugin, String)> {
    let mut want = Plugin { kind, sub: 0, maker: 0 }.desc();
    let mut out = vec![];
    let mut c: AudioComponent = null_mut();
    loop {
        c = unsafe { AudioComponentFindNext(c, NonNull::from(&mut want)) };
        if c.is_null() {
            break;
        }
        let mut d = want;
        if unsafe { objc2_audio_toolbox::AudioComponentGetDescription(c, NonNull::from(&mut d)) } == 0 {
            out.push((Plugin { kind: d.componentType, sub: d.componentSubType, maker: d.componentManufacturer }, name_of(c)));
        }
    }
    out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    out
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
    /// Effects pull their input from here through `pull_input` (boxed so its address stays put).
    input: Box<[Vec<f32>; 2]>,
}

/// The effect's render callback: copies our input block into the buffers the plugin asks to fill.
unsafe extern "C-unwind" fn pull_input(refcon: NonNull<c_void>, _: NonNull<AudioUnitRenderActionFlags>, _: NonNull<AudioTimeStamp>, _: u32, frames: u32, data: *mut AudioBufferList) -> i32 {
    let input = unsafe { &mut *refcon.as_ptr().cast::<[Vec<f32>; 2]>() };
    let Some(list) = (unsafe { data.as_mut() }) else { return -50 };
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
    if status == 0 { Ok(()) } else { Err(format!("{what} failed (OSStatus {status})")) }
}

impl Au {
    /// Instantiates and initializes `p` at `sr`, rendering at most `max_frames` per call.
    pub fn new(p: Plugin, sr: f32, max_frames: u32) -> Result<Au, String> {
        let c = p.component().ok_or("plugin not found")?;
        let mut unit: AudioUnit = null_mut();
        check(unsafe { AudioComponentInstanceNew(c, NonNull::from(&mut unit)) }, "opening the plugin")?;
        // From here `au` owns the instance, so any early return disposes it.
        let n = max_frames as usize;
        let mut au = Au { unit, left: vec![0.0; n], right: vec![0.0; n], list: Box::new(StereoList { count: 2, bufs: [AudioBuffer { mNumberChannels: 1, mDataByteSize: 0, mData: null_mut() }; 2] }), time: 0.0, input: Box::new([vec![0.0; n], vec![0.0; n]]) };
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
        let set = |prop, scope, data: *const c_void, size: usize| unsafe { AudioUnitSetProperty(unit, prop, scope, 0, data, size as u32) };
        let fmt_ptr = &fmt as *const _ as *const c_void;
        check(set(PROP_STREAM_FORMAT, SCOPE_OUTPUT, fmt_ptr, size_of_val(&fmt)), "setting the output format")?;
        if p.kind == EFFECT {
            check(set(PROP_STREAM_FORMAT, SCOPE_INPUT, fmt_ptr, size_of_val(&fmt)), "setting the input format")?;
            let cb = AURenderCallbackStruct { inputProc: Some(pull_input), inputProcRefCon: (&mut *au.input as *mut [Vec<f32>; 2]).cast() };
            check(set(PROP_SET_RENDER_CALLBACK, SCOPE_INPUT, &cb as *const _ as *const c_void, size_of_val(&cb)), "connecting the effect input")?;
        }
        check(set(PROP_MAX_FRAMES, SCOPE_GLOBAL, &max_frames as *const u32 as *const c_void, 4), "setting the block size")?;
        check(unsafe { AudioUnitInitialize(unit) }, "initializing the plugin")?;
        Ok(au)
    }

    /// The plugin's writable global parameters. Call on the UI thread.
    pub fn params(&self) -> Vec<ParamInfo> {
        let mut size = 0u32;
        if unsafe { AudioUnitGetPropertyInfo(self.unit, PROP_PARAMETER_LIST, SCOPE_GLOBAL, 0, &mut size, null_mut()) } != 0 || size == 0 {
            return vec![];
        }
        let mut ids = vec![0u32; size as usize / 4];
        if unsafe { AudioUnitGetProperty(self.unit, PROP_PARAMETER_LIST, SCOPE_GLOBAL, 0, NonNull::from(&mut ids[..]).cast(), NonNull::from(&mut size)) } != 0 {
            return vec![];
        }
        ids.truncate(size as usize / 4);
        ids.into_iter()
            .filter_map(|id| {
                let mut info: AudioUnitParameterInfo = unsafe { std::mem::zeroed() };
                let mut sz = size_of::<AudioUnitParameterInfo>() as u32;
                if unsafe { AudioUnitGetProperty(self.unit, PROP_PARAMETER_INFO, SCOPE_GLOBAL, id, NonNull::from(&mut info).cast(), NonNull::from(&mut sz)) } != 0 {
                    return None;
                }
                let flags = info.flags.0;
                let cf = (flags & PARAM_HAS_CF_NAME != 0).then_some(info.cfNameString).filter(|p| !p.is_null());
                let name = match cf {
                    Some(p) if flags & PARAM_CF_NAME_RELEASE != 0 => unsafe { CFRetained::from_raw(NonNull::new_unchecked(p as *mut CFString)) }.to_string(),
                    Some(p) => unsafe { &*p }.to_string(),
                    None => unsafe { std::ffi::CStr::from_ptr(info.name.as_ptr()) }.to_string_lossy().into_owned(),
                };
                (flags & PARAM_WRITABLE != 0 && info.maxValue > info.minValue).then(|| ParamInfo { id, name, min: info.minValue, max: info.maxValue, default: info.defaultValue })
            })
            .collect()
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
        self.list.bufs[0] = AudioBuffer { mNumberChannels: 1, mDataByteSize: bytes, mData: self.left.as_mut_ptr().cast() };
        self.list.bufs[1] = AudioBuffer { mNumberChannels: 1, mDataByteSize: bytes, mData: self.right.as_mut_ptr().cast() };
        let mut ts: AudioTimeStamp = unsafe { std::mem::zeroed() };
        ts.mSampleTime = self.time;
        ts.mFlags = AudioTimeStampFlags::SampleTimeValid;
        let mut flags = AudioUnitRenderActionFlags(0);
        let list = NonNull::from(&mut *self.list).cast();
        let ok = unsafe { AudioUnitRender(self.unit, &mut flags, NonNull::from(&ts), 0, frames as u32, list) } == 0;
        self.time += frames as f64;
        let (l, r) = (self.list.bufs[0].mData as *const f32, self.list.bufs[1].mData as *const f32);
        if !ok || l.is_null() || r.is_null() {
            self.left[..frames].fill(0.0);
            self.right[..frames].fill(0.0);
            return (&self.left[..frames], &self.right[..frames]);
        }
        unsafe { (std::slice::from_raw_parts(l, frames), std::slice::from_raw_parts(r, frames)) }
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
        AuFx { au, inl: [0.0; crate::engine::BLOCK], inr: [0.0; crate::engine::BLOCK], out: [(0.0, 0.0); crate::engine::BLOCK], idx: 0 }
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
    const DLS: Plugin = Plugin { kind: INSTRUMENT, sub: fourcc(b"dls "), maker: fourcc(b"appl") };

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
        assert!(list(INSTRUMENT).iter().any(|(p, _)| *p == DLS), "DLS synth missing from the list");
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
        let delay = Plugin { kind: EFFECT, sub: fourcc(b"dely"), maker: fourcc(b"appl") };
        let mut au = Au::new(delay, 48_000.0, 512).unwrap();
        let ps = au.params();
        assert!(ps.len() >= 3 && ps.iter().all(|p| !p.name.is_empty() && p.max > p.min), "{ps:?}");
        au.set_param(ps[0].id, ps[0].max);
    }

    #[test]
    fn effect_processes_its_input() {
        // Apple's peak limiter at defaults passes a quiet sine through (after its lookahead).
        let lim = Plugin { kind: EFFECT, sub: fourcc(b"lmtr"), maker: fourcc(b"appl") };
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
    fn effects_list_and_open() {
        let fx = list(EFFECT);
        assert!(!fx.is_empty());
        // Apple's built-in delay opens as a stereo float effect.
        let delay = Plugin { kind: EFFECT, sub: fourcc(b"dely"), maker: fourcc(b"appl") };
        assert!(fx.iter().any(|(p, _)| *p == delay));
        Au::new(delay, 48_000.0, 512).unwrap();
    }
}
