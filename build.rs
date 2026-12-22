//! Embeds the recorded sample kits in assets/kits into the binary, with friendly names.

use std::fmt::Write;
use std::path::Path;

fn title(word: &str) -> String {
    let mut c = word.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Sonic Pi files: `bd_haus` → ("Sonic Pi Drums", "Kick Haus"), `tabla_na` → ("Sonic Pi Tabla", "Tabla Na").
fn sonic_pi_name(stem: &str) -> Option<(&'static str, usize, String)> {
    let mut words: Vec<&str> = stem.split('_').collect();
    let (kit, order, lead) = match *words.first()? {
        "bd" => ("Sonic Pi Drums", 0, "Kick"),
        "sn" => ("Sonic Pi Drums", 1, "Snare"),
        "hat" => ("Sonic Pi Drums", 3, "Hat"),
        "ride" => ("Sonic Pi Drums", 4, "Ride"),
        "drum" => ("Sonic Pi Drums", 2, "Drum"),
        "elec" => ("Sonic Pi Electronic", 0, "Elec"),
        "perc" => ("Sonic Pi Electronic", 1, "Perc"),
        "vinyl" => ("Sonic Pi Electronic", 2, "Vinyl"),
        "tabla" => ("Sonic Pi Tabla", 0, "Tabla"),
        _ => return None,
    };
    words.remove(0);
    // drum_bass_hard is a bass drum.
    let rest: Vec<String> = words
        .iter()
        .map(|w| {
            if lead == "Drum" && *w == "bass" {
                "Kick".into()
            } else {
                title(w)
            }
        })
        .collect();
    let name = if lead == "Drum" {
        rest.join(" ")
    } else {
        format!("{lead} {}", rest.join(" "))
    };
    Some((kit, order, name.trim().to_string()))
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/kits");
    println!("cargo:rerun-if-changed=assets/kits");
    let mut entries: Vec<(String, usize, String, String, String)> = vec![]; // kit, order, sort key, sound, path
    for dir in ["sonic-pi"] {
        let Ok(read) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for e in read.flatten() {
            let path = e.path();
            if !path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("wav"))
            {
                continue;
            }
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let named = sonic_pi_name(&stem).map(|(kit, o, n)| (kit, o, n.clone(), n));
            if let Some((kit, order, key, name)) = named {
                entries.push((
                    kit.to_string(),
                    order,
                    key,
                    name,
                    path.display().to_string(),
                ));
            }
        }
    }
    entries.sort_by(|a, b| (&a.0, a.1, &a.2).cmp(&(&b.0, b.1, &b.2)));
    let mut out = String::from(
        "/// (kit, sound, WAV bytes) for the recorded kits in assets/kits.\npub static SAMPLE_FILES: &[(&str, &str, &[u8])] = &[\n",
    );
    for (kit, _, _, name, path) in &entries {
        writeln!(out, "    ({kit:?}, {name:?}, include_bytes!({path:?})),").unwrap();
    }
    out.push_str("];\n");
    // Generate a stable catalog of synthesizer settings, including legacy preset names.
    out.push_str("pub static CIRCUIT_SOUNDS: &[&str] = &[");
    for (sound, knobs) in [
        ("Kick", &["tone", "decay"][..]),
        ("Snare", &["tone", "snappy"]),
        ("Clap", &[]),
        ("Rim", &[]),
        ("Closed Hat", &[]),
        ("Open Hat", &["decay"]),
        ("Cymbal", &["tone", "decay"]),
        ("Low Tom", &["tune"]),
        ("Mid Tom", &["tune"]),
        ("Hi Tom", &["tune"]),
        ("Low Conga", &["tune"]),
        ("Mid Conga", &["tune"]),
        ("Hi Conga", &["tune"]),
        ("Cowbell", &[]),
        ("Claves", &[]),
        ("Maracas", &[]),
    ] {
        let values = ["0", "2.5", "5", "7.5", "10"];
        for index in 0..5usize.pow(knobs.len() as u32) {
            let mut name = sound.to_owned();
            if !knobs.is_empty() {
                let settings = knobs
                    .iter()
                    .enumerate()
                    .map(|(i, k)| {
                        format!(
                            "{} {}",
                            k,
                            values[index / 5usize.pow((knobs.len() - i - 1) as u32) % 5]
                        )
                    })
                    .collect::<Vec<_>>();
                write!(name, " ({})", settings.join(", ")).unwrap();
            }
            writeln!(out, "{name:?},").unwrap();
        }
    }
    out.push_str("];");
    // Multi-sample instruments: one WAV per recorded note, named like `C4vL` / `D#4vH` (note, soft/loud).
    out.push_str("/// (instrument, note file stem, WAV bytes) for the multi-sample instruments in assets/kits.\npub static INSTRUMENT_FILES: &[(&str, &str, &[u8])] = &[\n");
    for (dir, name) in [("upright-piano-kw", "Upright Piano")] {
        let Ok(read) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        let mut files: Vec<_> = read
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")))
            .collect();
        files.sort();
        for path in files {
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            writeln!(
                out,
                "    ({name:?}, {stem:?}, include_bytes!({:?})),",
                path.display().to_string()
            )
            .unwrap();
        }
    }
    out.push_str("];\n");
    std::fs::write(
        Path::new(&std::env::var("OUT_DIR").unwrap()).join("sample_kits.rs"),
        out,
    )
    .unwrap();
}
