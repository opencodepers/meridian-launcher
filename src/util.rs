use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;

/// Write JSON to a temporary file and rename it over the target.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|err| format!("Could not encode {}: {err}", path.display()))?;

    let mut tmp_name = path.as_os_str().to_os_string();
    tmp_name.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp_name);

    fs::write(&tmp, bytes).map_err(|err| format!("Could not write {}: {err}", tmp.display()))?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not save {}: {err}", path.display()));
    }
    Ok(())
}

/// Short relative time for the status bar: `just now`, `4 min ago`, `2 h ago`.
pub fn relative_time(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let seconds = (now - then).num_seconds();
    if seconds < 45 {
        return "just now".to_string();
    }
    if seconds < 90 {
        return "1 min ago".to_string();
    }
    if seconds < 3_600 {
        return format!("{} min ago", seconds / 60);
    }
    if seconds < 7_200 {
        return "1 h ago".to_string();
    }
    if seconds < 86_400 {
        return format!("{} h ago", seconds / 3_600);
    }
    if seconds < 172_800 {
        return "1 day ago".to_string();
    }
    if seconds < 604_800 {
        return format!("{} days ago", seconds / 86_400);
    }
    then.format("%d %b %Y").to_string()
}

/// Turn any error into one clean line for the UI.
pub fn one_line(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        "Something went wrong.".to_string()
    } else {
        collapsed
    }
}

/// Fit a message to an approximate character budget, adding an ellipsis.
pub fn short_message(text: &str, max_chars: usize) -> String {
    let clean = one_line(text);
    if clean.chars().count() <= max_chars {
        return clean;
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = clean.chars().take(keep).collect();
    out = out.trim_end().to_string();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_time_reads_naturally() {
        let now = DateTime::parse_from_rfc3339("2026-12-15T21:24:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let at = |secs: i64| now - chrono::Duration::seconds(secs);
        assert_eq!(relative_time(at(10), now), "just now");
        assert_eq!(relative_time(at(240), now), "4 min ago");
        assert_eq!(relative_time(at(7_200), now), "2 h ago");
        assert_eq!(relative_time(at(172_800), now), "2 days ago");
        assert_eq!(
            relative_time(at(1), now + chrono::Duration::seconds(5)),
            "just now"
        );
    }

    #[test]
    fn one_line_and_short_message() {
        assert_eq!(one_line("a\n b\tc"), "a b c");
        assert_eq!(short_message("abcdefghij", 5), "abcd…");
        assert_eq!(short_message("short", 20), "short");
    }
}
