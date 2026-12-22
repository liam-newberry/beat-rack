//! Stage files on the destination volume. Only publish a complete, synced file.
use std::path::Path;

pub fn publish<T>(
    path: &Path,
    write: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    publish_checked(path, write, || Ok(()))
}

/// Recheck the destination after the possibly slow write and flush.
pub fn publish_checked<T>(
    path: &Path,
    write: impl FnOnce(&Path) -> Result<T, String>,
    check: impl FnOnce() -> Result<(), String>,
) -> Result<T, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = tempfile::Builder::new()
        .prefix(".beat-rack-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let staged = dir
        .path()
        .join(path.file_name().ok_or("Missing file name")?);
    let result = write(&staged)?;
    std::fs::File::open(&staged)
        .and_then(|file| file.sync_all())
        .map_err(|e| e.to_string())?;
    check()?;
    std::fs::rename(staged, path).map_err(|e| e.to_string())?;
    Ok(result)
}

#[test]
fn interrupted_render_keeps_previous_mix_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mix.wav");
    std::fs::write(&path, b"master").unwrap();
    let result: Result<(), String> = publish(&path, |tmp| {
        std::fs::write(tmp, b"partial").unwrap();
        Err("encoder failed".into())
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"master");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn conflict_during_staging_preserves_external_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song.beatrack");
    std::fs::write(&path, b"original").unwrap();
    let result = publish_checked(
        &path,
        |stage| {
            std::fs::write(stage, b"mine").unwrap();
            std::fs::write(&path, b"newer").unwrap();
            Ok(())
        },
        || {
            if std::fs::read(&path).unwrap() == b"original" {
                Ok(())
            } else {
                Err("conflict".into())
            }
        },
    );
    assert!(result.is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"newer");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}
