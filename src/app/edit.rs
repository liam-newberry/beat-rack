use super::{App, View};
use crate::project::{
    AudioClip, AutoTarget, Automation, Clip, Instrument, Note, PLAYLIST_ROWS, SamplerParams,
};
use crate::sounds::{self, auto_slices, display_name};
use std::path::Path;
use std::sync::Arc;

impl App {
    pub fn add_audio_clip(&mut self, source: &str, row: Option<u32>, start: f64) {
        let src = source.to_string();
        let s = self.sample(&src);
        if s.data.len() <= 2 {
            return; // load failed; `sample` set the status
        }
        if !s.zones.is_empty() {
            self.status = format!(
                "{} is an instrument: load it into a channel instead.",
                display_name(source)
            );
            return;
        }
        let secs = s.data.len() as f64 / s.rate as f64;
        let end = self
            .project
            .bar_at(self.project.step_after(self.project.at(start), secs));
        let len = (end - start - 1e-6).ceil().max(1.0);
        let row = row.unwrap_or_else(|| self.free_row(start, len));
        let track = self
            .project
            .channels
            .get(self.sel_channel)
            .map_or(0, |c| c.track);
        let source_bpm = sounds::bpm_from_name(&src).unwrap_or(0.0);
        let audio = AudioClip {
            source: src,
            gain: 1.0,
            track,
            source_bpm,
            ..Default::default()
        };
        self.project.playlist.push(Clip {
            audio: Some(audio),
            ..Clip::pattern(0, row, start, len)
        });
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        self.status = format!(
            "Added {} to the playlist at bar {}",
            display_name(source),
            start as u32 + 1
        );
    }

    pub(super) fn free_row(&self, start: f64, len: f64) -> u32 {
        (0..PLAYLIST_ROWS)
            .find(|&r| {
                !self
                    .project
                    .playlist
                    .iter()
                    .any(|c| c.row == r && c.start < start + len && start < c.start + c.len)
            })
            .unwrap_or(PLAYLIST_ROWS - 1)
    }

    /// Peak envelope (one value per 256 frames) for drawing waveforms.
    /// Also returns the sample's rate, to map peaks to time.
    pub fn peaks(&mut self, source: &str) -> (Arc<Vec<f32>>, f32) {
        let s = self.sample(source);
        if let Some(p) = self.peaks.get(source) {
            return (p.clone(), s.rate);
        }
        let levels: Vec<f32> = s.levels().collect();
        let p = Arc::new(
            levels
                .chunks(256)
                .map(|c| c.iter().copied().fold(0.0f32, f32::max))
                .collect(),
        );
        self.peaks.insert(source.to_string(), Arc::clone(&p));
        (p, s.rate)
    }

    pub(super) fn create_automation(&mut self, target: AutoTarget) {
        // A plugin parameter starts from what the plugin is playing now (its window may have changed it).
        let live = match target {
            AutoTarget::Plugin { ch, param, .. } => {
                crate::au::param_of(crate::au::Slot::Chan(ch), param)
            }
            AutoTarget::PluginFx {
                track, slot, param, ..
            } => crate::au::param_of(crate::au::Slot::Fx(track, slot), param),
            _ => None,
        };
        let v = live
            .or_else(|| target.current(&self.project))
            .map_or(0.5, |x| target.norm(x));
        let (start, len) = (self.song_from as f64, 4.0);
        let row = self.free_row(start, len);
        let steps = self.project.at(start + len) - self.project.at(start);
        let auto = Automation {
            target,
            points: vec![(0.0, v), (steps, v)],
            curves: vec![],
        };
        self.project.playlist.push(Clip {
            auto: Some(auto),
            ..Clip::pattern(0, row, start, len)
        });
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        self.view = View::Playlist;
        self.status = format!(
            "Automation clip for {} added at bar {}. Edit its points below the playlist.",
            target.name(&self.project),
            self.song_from + 1
        );
    }

    pub fn load_sample_dialog(&mut self, ch: usize) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Sound or SFZ instrument", crate::ui::browser::SOUND_EXTS)
            .pick_file()
        else {
            return;
        };
        self.set_sample(ch, &path);
    }

    pub fn set_sample(&mut self, ch: usize, path: &Path) {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sfz"))
        {
            self.set_source(ch, &path.to_string_lossy()); // loads in the background
            return;
        }
        match sounds::load(path) {
            Ok(s) => {
                let src = path.to_string_lossy().to_string();
                self.cache.insert(src.clone(), s);
                self.set_source(ch, &src);
            }
            Err(e) => self.status = format!("Could not load {}: {e}", path.display()),
        }
    }

    /// Points channel `ch` at a file path or built-in sound, keeping its sampler settings
    /// (except that built-in 808s come pre-tuned).
    pub fn set_source(&mut self, ch: usize, source: &str) {
        // A slicer keeps being a slicer: load the new loop and chop it.
        if let Some(Instrument::Slicer(_)) = self.project.channels.get(ch).map(|c| &c.inst) {
            let slices = auto_slices(&self.sample(source));
            if let Some(c) = self.project.channels.get_mut(ch) {
                if let Instrument::Slicer(p) = &mut c.inst {
                    p.source = source.into();
                    p.slices = slices;
                }
                c.name = display_name(source);
            }
            self.status = format!("Loaded {} into the slicer", display_name(source));
            return;
        }
        let fresh = SamplerParams::for_source(source);
        if let Some(c) = self.project.channels.get_mut(ch) {
            let keep = match &c.inst {
                Instrument::Sampler(p) if fresh.one_shot => SamplerParams {
                    source: source.into(),
                    trim_start: 0.,
                    trim_end: 0.,
                    ..p.clone()
                },
                _ => fresh,
            };
            c.inst = Instrument::Sampler(keep);
            c.name = display_name(source);
        }
        self.status = format!("Loaded {}", display_name(source));
    }

    /// Adds the core sounds of a built-in kit as new channels.
    pub fn load_kit(&mut self, kit: &str) {
        let first = self.project.channels.len();
        let sounds = crate::kits::starter_set(kit);
        if first + sounds.len() > crate::project::MAX_CHANNELS {
            self.status = format!(
                "Free up {} channels to load the entire kit.",
                first + sounds.len() - crate::project::MAX_CHANNELS
            );
            return;
        }
        for sound in sounds {
            let src = format!("builtin:{kit}/{sound}");
            self.project.add_channel(
                sound,
                Instrument::Sampler(SamplerParams::for_source(&src)),
                0,
            );
        }
        self.sel_channel = first.min(self.project.channels.len().saturating_sub(1));
        self.status = format!("Added the {kit} kit to the Channel Rack.");
    }

    fn slicer_source(&self, ch: usize) -> Option<String> {
        match self.project.channels.get(ch).map(|c| &c.inst) {
            Some(Instrument::Slicer(p)) if !p.source.is_empty() => Some(p.source.clone()),
            _ => None,
        }
    }

    fn set_slices(&mut self, ch: usize, slices: Vec<u32>) {
        if let Some(Instrument::Slicer(p)) = self.project.channels.get_mut(ch).map(|c| &mut c.inst)
        {
            p.slices = slices;
            p.slices.sort_unstable();
            p.slices.dedup();
            p.slices.truncate(crate::project::MAX_SLICES);
        }
    }

    pub fn slicer_auto(&mut self, ch: usize) {
        if let Some(src) = self.slicer_source(ch) {
            let slices = auto_slices(&self.sample(&src));
            self.status = format!("Found {} slices", slices.len());
            self.set_slices(ch, slices);
        }
    }

    pub fn slicer_equal(&mut self, ch: usize, n: u32) {
        if let Some(src) = self.slicer_source(ch) {
            let len = self.sample(&src).data.len() as u64;
            self.set_slices(
                ch,
                (0..n as u64).map(|i| (len * i / n as u64) as u32).collect(),
            );
        }
    }

    /// Writes one note per slice into the current pattern, timed so the loop plays back as recorded.
    pub fn slicer_fill(&mut self, ch: usize) {
        let Some(src) = self.slicer_source(ch) else {
            return;
        };
        let s = self.sample(&src);
        let Some(Instrument::Slicer(p)) = self.project.channels.get(ch).map(|c| c.inst.clone())
        else {
            return;
        };
        let id = self.project.channels[ch].id;
        let step_frames =
            s.rate as f64 * 60.0 / self.project.bpm as f64 / 4.0 / 2f64.powf(p.tune as f64 / 12.0);
        let len = s.data.len() as u32;
        let notes: Vec<Note> = p
            .slices
            .iter()
            .enumerate()
            .map(|(i, &start)| {
                let end = p.slices.get(i + 1).copied().unwrap_or(len);
                Note::new(
                    start as f64 / step_frames,
                    (end.saturating_sub(start) as f64 / step_frames).max(0.25),
                    crate::project::SLICE_ROOT + i as u8,
                    0.85,
                )
            })
            .collect();
        let total = len as f64 / step_frames;
        let bar = self.project.bar();
        let pat = self.pattern();
        pat.len = pat.len.max(((total / bar).ceil() * bar).min(512.0) as u32);
        pat.notes.insert(id, notes);
        self.status = format!("Filled the pattern with {} slices", p.slices.len());
    }
}
