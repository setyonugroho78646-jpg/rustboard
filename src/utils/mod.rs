//! Small shared helpers with no external dependencies.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Audio formats RustBoard claims support for. Keep in sync with `Cargo.toml` rodio features
/// and the formats actually verified in the README.
pub const SUPPORTED_EXTENSIONS: [&str; 4] = ["wav", "mp3", "ogg", "flac"];

pub const SUPPORTED_FORMATS_LABEL: &str = "WAV, MP3, OGG, FLAC";

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Generates a process-unique identifier without pulling in a UUID crate.
pub fn new_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos:x}-{n:x}")
}

/// Formats a duration as `m:ss`, or `h:mm:ss` for long sounds.
pub fn format_duration(ms: u64) -> String {
    let total_secs = ms / 1000;
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hours = total_secs / 3600;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

/// Case-insensitive path comparison suitable for Windows duplicate detection.
pub fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => normalize(&ca) == normalize(&cb),
        _ => normalize(a) == normalize(b),
    }
}

fn normalize(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    let trimmed = s.strip_prefix(r"\\?\").unwrap_or(&s).trim_end_matches('\\');
    trimmed.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn formats_short_and_long_durations() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(2_500), "0:02");
        assert_eq!(format_duration(59_999), "0:59");
        assert_eq!(format_duration(60_000), "1:00");
        assert_eq!(format_duration(3_725_000), "1:02:05");
    }

    #[test]
    fn recognizes_supported_extensions_case_insensitively() {
        assert!(is_supported_audio(&PathBuf::from(r"C:\a\boom.WAV")));
        assert!(is_supported_audio(&PathBuf::from("x.mp3")));
        assert!(is_supported_audio(&PathBuf::from("x.Ogg")));
        assert!(is_supported_audio(&PathBuf::from("x.flac")));
        assert!(!is_supported_audio(&PathBuf::from("x.txt")));
        assert!(!is_supported_audio(&PathBuf::from("no_extension")));
    }

    #[test]
    fn ids_are_unique() {
        let a = new_id("snd");
        let b = new_id("snd");
        assert_ne!(a, b);
        assert!(a.starts_with("snd-"));
    }

    #[test]
    fn same_path_is_case_insensitive() {
        assert!(same_path(
            &PathBuf::from(r"C:\Audio\Boom.WAV"),
            &PathBuf::from(r"c:\audio\boom.wav")
        ));
        assert!(!same_path(
            &PathBuf::from(r"C:\Audio\Boom.wav"),
            &PathBuf::from(r"C:\Audio\Boom2.wav")
        ));
    }
}
