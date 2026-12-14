//! Small, dependency-free helpers shared across the application.

use std::path::Path;

/// Convert a Rust string into a NUL-terminated wide string.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Decode a wide buffer up to the first NUL.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Decode a NUL-terminated wide pointer.
///
/// # Safety
/// `ptr` must either be null or point to a valid NUL-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
        if len > 32_768 {
            break;
        }
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Human readable byte size using binary units.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else if bytes >= MB * 100.0 {
        format!("{:.0} MB", bytes / MB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes / KB)
    } else {
        format!("{bytes:.0} B")
    }
}

/// Compact CPU percentage, e.g. `0.4%`, `12%`.
pub fn format_cpu(percent: f32) -> String {
    if percent < 0.05 {
        "0%".to_owned()
    } else if percent < 10.0 {
        format!("{percent:.1}%")
    } else {
        format!("{:.0}%", percent)
    }
}

/// Normalize a path for use as a stable identity key.
pub fn normalized_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    s.trim_end_matches('\\').to_lowercase()
}

/// Case-insensitive `path` containment check with component boundaries.
pub fn path_is_under(path: &Path, dir: &Path) -> bool {
    let path = normalized_path(path);
    let mut dir = normalized_path(dir);
    if dir.is_empty() {
        return false;
    }
    if !dir.ends_with('\\') {
        dir.push('\\');
    }
    path.starts_with(&dir)
}

/// Lowercase file stem (`chrome.exe` -> `chrome`).
pub fn exe_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Clamp a string for one-line display without breaking on invalid UTF-8.
pub fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn bytes_are_human_readable() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn paths_are_normalized() {
        let p = PathBuf::from(r"C:\Program Files\App\App.EXE");
        assert_eq!(normalized_path(&p), r"c:\program files\app\app.exe");
        assert_eq!(exe_stem(&p), "app");
    }

    #[test]
    fn truncation_is_char_safe() {
        assert_eq!(truncate_chars("abc", 5), "abc");
        assert_eq!(truncate_chars("abcdef", 4), "abc…");
        assert_eq!(truncate_chars("Tiếng Việt", 5), "Tiến…");
    }

    #[test]
    fn wide_roundtrip() {
        let w = wide("EndTask");
        assert_eq!(from_wide(&w), "EndTask");
    }
}
