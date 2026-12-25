//! Presets you save yourself: one JSON file each, under the app's data folder.

use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

/// The saved preset names in `dir`, sorted.
pub fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| p.file_stem().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    out.sort_by_key(|n| n.to_lowercase());
    out
}

fn file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 64
        || name.starts_with('.')
        || name.contains(['/', '\\', ':', '\0'])
    {
        return Err("use a short name without slashes or colons".into());
    }
    Ok(dir.join(format!("{name}.json")))
}

/// Saves a new preset. An existing one of that name is left alone.
pub fn save<T: Serialize>(dir: &Path, name: &str, value: &T) -> Result<(), String> {
    use std::io::Write;
    let path = file(dir, name)?;
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut f = std::fs::File::create_new(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "a preset with that name exists".into()
        } else {
            e.to_string()
        }
    })?;
    f.write_all(json.as_bytes()).map_err(|e| {
        _ = std::fs::remove_file(&path); // half a preset would only fail to load
        e.to_string()
    })
}

pub fn load<T: DeserializeOwned>(dir: &Path, name: &str) -> Result<T, String> {
    let text = std::fs::read_to_string(file(dir, name)?).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_save_once_and_load() {
        let dir = std::env::temp_dir().join(format!("beat-rack-presets-{}", std::process::id()));
        save(&dir, "Warm", &3.5f32).unwrap();
        assert!(save(&dir, "Warm", &1.0f32).is_err(), "never overwritten");
        assert!(save(&dir, "../up", &1.0f32).is_err() && save(&dir, " ", &1.0f32).is_err());
        assert_eq!(names(&dir), ["Warm"]);
        assert_eq!(load::<f32>(&dir, "Warm"), Ok(3.5));
        std::fs::remove_dir_all(&dir).ok();
    }
}
