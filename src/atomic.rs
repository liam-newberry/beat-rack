//! Stage files on the destination volume. Only publish a complete, synced file.
use std::path::Path;

pub fn publish<T>(
    path: &Path,
    write: impl FnOnce(&Path) -> Result<T, String>,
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
        .and_then(|_| std::fs::rename(staged, path))
        .map_err(|e| e.to_string())?;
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
