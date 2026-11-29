//! Hosts Audio Unit (v2) plugins, macOS's native plugin format: find them, instantiate one, send it
//! MIDI and pull audio from it. Instances are built on the UI thread and rendered on the audio
//! thread; `render` and `midi` never allocate.

use objc2_audio_toolbox::{
    AudioComponent, AudioComponentCopyName, AudioComponentDescription, AudioComponentFindNext, AudioComponentInstanceDispose, AudioComponentInstanceNew, AudioUnit, AudioUnitInitialize,
    AudioUnitRender, AudioUnitRenderActionFlags, AudioUnitSetProperty, AudioUnitUninitialize, MusicDeviceMIDIEvent,
};
use objc2_core_audio_types::{AudioBuffer, AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags};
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
const SCOPE_GLOBAL: u32 = 0;
const SCOPE_INPUT: u32 = 1;
const SCOPE_OUTPUT: u32 = 2;
const FORMAT_LPCM: u32 = fourcc(b"lpcm");
const FLAGS_FLOAT_PACKED_NONINTERLEAVED: u32 = 1 | (1 << 3) | (1 << 5);

/// An installed plugin.
#[derive(Clone, Copy, Debug, PartialEq)]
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
        let au = Au { unit, left: vec![0.0; max_frames as usize], right: vec![0.0; max_frames as usize], list: Box::new(StereoList { count: 2, bufs: [AudioBuffer { mNumberChannels: 1, mDataByteSize: 0, mData: null_mut() }; 2] }), time: 0.0 };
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
        }
        check(set(PROP_MAX_FRAMES, SCOPE_GLOBAL, &max_frames as *const u32 as *const c_void, 4), "setting the block size")?;
        check(unsafe { AudioUnitInitialize(unit) }, "initializing the plugin")?;
        Ok(au)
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
    fn effects_list_and_open() {
        let fx = list(EFFECT);
        assert!(!fx.is_empty());
        // Apple's built-in delay opens as a stereo float effect.
        let delay = Plugin { kind: EFFECT, sub: fourcc(b"dely"), maker: fourcc(b"appl") };
        assert!(fx.iter().any(|(p, _)| *p == delay));
        Au::new(delay, 48_000.0, 512).unwrap();
    }
}
