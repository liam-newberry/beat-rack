//! A log people can send when something goes wrong: ~/Library/Logs/Beat Rack/Beat Rack.log. An
//! app opened from the Finder has nowhere to print, so errors and crashes are written here.

use std::fmt::Display;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Past this size the log moves to `Beat Rack.log.old` when the app starts.
const KEEP_BYTES: u64 = 1 << 20;

pub fn path() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join("Library/Logs/Beat Rack/Beat Rack.log")
}

/// Writes `msg` to the log (and to the terminal, when there is one).
pub fn line(msg: impl Display) {
    eprintln!("{msg}");
    append(&path(), &msg.to_string());
}

/// Starts the session's log and records any panic, with where it happened and a backtrace,
/// before the usual panic report runs.
pub fn install() {
    let path = path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > KEEP_BYTES) {
        _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    append(
        &path,
        &format!("Beat Rack {} started", env!("CARGO_PKG_VERSION")),
    );
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let trace = std::backtrace::Backtrace::force_capture();
        append(&path, &format!("CRASH: {info}\n{trace}"));
        report(info);
    }));
}

fn append(path: &Path, msg: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Some(dir) = path.parent() {
        _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        _ = writeln!(f, "[{secs}] {msg}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_append_with_a_time() {
        let dir = std::env::temp_dir().join(format!("beat-rack-log-{}", std::process::id()));
        let path = dir.join("logs/test.log");
        super::append(&path, "one");
        super::append(&path, "two");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with('[') && lines[0].ends_with("] one"));
        assert!(lines[1].ends_with("] two"));
        _ = std::fs::remove_dir_all(&dir);
    }
}
