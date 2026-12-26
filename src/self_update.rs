use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::catalog::{self, AssetChoice, ChecksumChoice, ChecksumKind, PackageKind};
use crate::install;
use crate::net;
use crate::util;
use crate::version::Version;

/// GitHub API URL for opp Launcher's own latest release.
pub const LAUNCHER_RELEASE_URL: &str =
    "https://api.github.com/repos/opencodepers/meridian-launcher/releases/latest";

/// A quiet self-update check runs at most once in this many hours.
pub const CHECK_WINDOW_HOURS: i64 = 24;

/// The launcher exe name stays as it is so existing installs keep working.
pub const LAUNCHER_EXE_NAME: &str = "opencode-launcher.exe";

/// One-line messages shown in About.
pub const CHECKSUM_FAILED: &str = "Checksum failed. Download deleted.";
pub const NOT_WRITABLE: &str =
    "Launcher folder is not writable. Move opp Launcher to a folder you can write to.";
pub const RESTART_NOTICE: &str = "Launcher update ready. Restart opp Launcher to finish it.";

/// A newer opp Launcher release with its Windows x64 zip and optional checksum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LauncherUpdate {
    pub tag: String,
    pub version: Version,
    pub html_url: String,
    pub download: AssetChoice,
    pub checksum: Option<ChecksumChoice>,
}

impl LauncherUpdate {
    pub fn is_newer_than(&self, current: &Version) -> bool {
        self.version > *current
    }

    /// Version string for labels, such as `v0.2.0`.
    pub fn label(&self) -> String {
        self.version.tag()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelfUpdateError {
    Cancelled,
    /// The SHA-256 did not match. The downloaded archive was deleted.
    ChecksumMismatch,
    /// The folder that holds the current exe cannot be written.
    FolderNotWritable,
    Message(String),
}

impl SelfUpdateError {
    pub fn user_message(&self) -> String {
        match self {
            SelfUpdateError::Cancelled => "Launcher update cancelled.".to_string(),
            SelfUpdateError::ChecksumMismatch => CHECKSUM_FAILED.to_string(),
            SelfUpdateError::FolderNotWritable => NOT_WRITABLE.to_string(),
            SelfUpdateError::Message(message) => util::one_line(message),
        }
    }
}

/// Parse a `releases/latest` answer for opp Launcher. Picks the Windows x64
/// zip by name and the `SHA256SUMS` asset when the release has one.
pub fn parse_launcher_release(raw: &Value) -> Result<LauncherUpdate, String> {
    let tag = raw
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Release has no tag.".to_string())?;
    let version =
        Version::parse_loose(tag).map_err(|_| format!("Release tag '{tag}' is not a version."))?;
    let html_url = raw
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/opencodepers/meridian-launcher")
        .to_string();

    let mut assets: Vec<(String, String, u64)> = Vec::new();
    if let Some(items) = raw.get("assets").and_then(Value::as_array) {
        for item in items {
            let Some(name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = item.get("browser_download_url").and_then(Value::as_str) else {
                continue;
            };
            assets.push((
                name.to_string(),
                url.to_string(),
                item.get("size").and_then(Value::as_u64).unwrap_or(0),
            ));
        }
    }

    let (name, url, size) = assets
        .iter()
        .find(|(name, _, _)| is_launcher_zip(name))
        .ok_or_else(|| "No opp Launcher Windows x64 .zip in this release.".to_string())?;
    let download = AssetChoice {
        name: name.clone(),
        url: url.clone(),
        size: *size,
        kind: PackageKind::Zip,
    };

    let checksum = assets
        .iter()
        .find(|(name, _, _)| {
            name.eq_ignore_ascii_case("SHA256SUMS") || name.eq_ignore_ascii_case("SHA256SUMS.txt")
        })
        .map(|(name, url, _)| ChecksumChoice {
            name: name.clone(),
            url: url.clone(),
            kind: ChecksumKind::SumsList,
        });

    Ok(LauncherUpdate {
        tag: tag.to_string(),
        version,
        html_url,
        download,
        checksum,
    })
}

fn is_launcher_zip(name: &str) -> bool {
    let Some(segment) = name
        .strip_prefix("opencode-launcher-")
        .and_then(|rest| rest.strip_suffix("-windows-x64.zip"))
    else {
        return false;
    };
    let bytes = segment.as_bytes();
    !bytes.is_empty() && bytes[0].is_ascii_digit()
}

/// Turn a raw release answer into an offered update. Returns `Ok(None)` when
/// the release is not newer than `current`; an answer without a usable
/// Windows zip is an error.
pub fn available_update(current: &Version, raw: &Value) -> Result<Option<LauncherUpdate>, String> {
    let update = parse_launcher_release(raw)?;
    if update.is_newer_than(current) {
        Ok(Some(update))
    } else {
        Ok(None)
    }
}

/// Last launcher release answer, kept in `cache/launcher-release.json` so the
/// start-up check runs at most once a day.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LauncherReleaseCache {
    pub checked_at: DateTime<Utc>,
    pub raw: Value,
}

impl LauncherReleaseCache {
    pub fn load(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        util::write_json_atomic(path, self)
    }

    pub fn is_fresh(&self, now: DateTime<Utc>) -> bool {
        self.is_fresh_within(now, Duration::hours(CHECK_WINDOW_HOURS))
    }

    /// True when the last check is newer than `within`.
    pub fn is_fresh_within(&self, now: DateTime<Utc>, within: Duration) -> bool {
        now - self.checked_at < within
    }
}

/// True when the start-up check should ask GitHub (no cache or older than a
/// day). About always asks, so it does not use this.
pub fn should_check_at_start(cache: Option<&LauncherReleaseCache>, now: DateTime<Utc>) -> bool {
    match cache {
        Some(cache) => !cache.is_fresh(now),
        None => true,
    }
}

/// True when a quiet check should run, using the saved check interval from
/// Settings. No cache always asks.
pub fn should_check_within(
    cache: Option<&LauncherReleaseCache>,
    now: DateTime<Utc>,
    within: std::time::Duration,
) -> bool {
    let within = Duration::from_std(within).unwrap_or(Duration::MAX);
    match cache {
        Some(cache) => !cache.is_fresh_within(now, within),
        None => true,
    }
}

/// Quiet network fetch of the launcher's latest release JSON.
pub fn fetch_latest_release() -> Result<Value, String> {
    let agent = net::agent();
    let response = agent
        .get(LAUNCHER_RELEASE_URL)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|err| net::friendly_request_error(&err))?;
    let body = response
        .into_string()
        .map_err(|_| "GitHub sent an answer that could not be read.".to_string())?;
    serde_json::from_str(&body)
        .map_err(|_| "GitHub returned an answer that is not valid JSON.".to_string())
}

/// The waiting file written beside the current exe. The swap happens on the
/// next start; the running exe is never replaced.
pub fn waiting_path(exe_path: &Path) -> PathBuf {
    let parent = exe_path.parent().unwrap_or_else(|| Path::new(""));
    let stem = exe_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("opencode-launcher");
    parent.join(format!("{stem}.new.exe"))
}

/// Check that the folder holding the current exe can be written. A waiting
/// file goes there, so a read-only folder stops the update before download.
pub fn check_install_folder(exe_path: &Path) -> Result<(), SelfUpdateError> {
    let Some(folder) = exe_path.parent() else {
        return Err(SelfUpdateError::FolderNotWritable);
    };
    if folder.as_os_str().is_empty() || install::ensure_writable(folder) {
        Ok(())
    } else {
        Err(SelfUpdateError::FolderNotWritable)
    }
}

/// SHA-256 of a file as lower-case hex.
pub fn sha256_file(path: &Path) -> Result<String, SelfUpdateError> {
    let mut file = File::open(path)
        .map_err(|err| SelfUpdateError::Message(format!("Could not open the download: {err}")))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|err| {
            SelfUpdateError::Message(format!("Could not read the download: {err}"))
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Verify and stage a downloaded launcher archive. The archive is always
/// deleted when this returns. On success the new exe is written to the
/// waiting file beside `exe_path` and its path is returned.
///
/// The running exe is never touched here.
pub fn install_archive(
    archive_path: &Path,
    expected_sha256: Option<&str>,
    exe_path: &Path,
) -> Result<PathBuf, SelfUpdateError> {
    let result = install_archive_inner(archive_path, expected_sha256, exe_path);
    // The download is never kept, including after a checksum failure.
    let _ = fs::remove_file(archive_path);
    result
}

fn install_archive_inner(
    archive_path: &Path,
    expected_sha256: Option<&str>,
    exe_path: &Path,
) -> Result<PathBuf, SelfUpdateError> {
    check_install_folder(exe_path)?;

    if let Some(expected) = expected_sha256 {
        let actual = sha256_file(archive_path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(SelfUpdateError::ChecksumMismatch);
        }
    }

    let waiting = waiting_path(exe_path);
    let temp = waiting.with_extension("exe.part");
    let _ = fs::remove_file(&temp);

    let extract_result = extract_launcher_exe(archive_path, &temp);
    if let Err(err) = extract_result {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp, &waiting) {
        let _ = fs::remove_file(&temp);
        return Err(SelfUpdateError::Message(format!(
            "Could not write the waiting launcher file: {err}"
        )));
    }
    Ok(waiting)
}

fn extract_launcher_exe(archive_path: &Path, destination: &Path) -> Result<(), SelfUpdateError> {
    let file = File::open(archive_path)
        .map_err(|err| SelfUpdateError::Message(format!("Could not open the download: {err}")))?;
    let mut archive = ZipArchive::new(file).map_err(|_| {
        SelfUpdateError::Message("The launcher download is not a valid zip archive.".to_string())
    })?;

    // Prefer the known exe name; otherwise take the first .exe in the zip.
    let mut chosen: Option<usize> = None;
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index(index) else {
            continue;
        };
        let lower = entry.name().to_ascii_lowercase();
        if !lower.ends_with(".exe") {
            continue;
        }
        let base = lower.rsplit(['/', '\\']).next().unwrap_or("");
        if base == LAUNCHER_EXE_NAME {
            chosen = Some(index);
            break;
        }
        if chosen.is_none() {
            chosen = Some(index);
        }
    }
    let Some(index) = chosen else {
        return Err(SelfUpdateError::Message(
            "No .exe was found in the launcher download.".to_string(),
        ));
    };

    let mut entry = archive
        .by_index(index)
        .map_err(|_| SelfUpdateError::Message("The launcher zip could not be read.".to_string()))?;
    let mut out = File::create(destination).map_err(|err| {
        SelfUpdateError::Message(format!("Could not write the waiting launcher file: {err}"))
    })?;
    std::io::copy(&mut entry, &mut out).map_err(|err| {
        SelfUpdateError::Message(format!("Could not write the waiting launcher file: {err}"))
    })?;
    out.flush().map_err(|err| {
        SelfUpdateError::Message(format!("Could not write the waiting launcher file: {err}"))
    })?;
    Ok(())
}

/// Download, verify and stage a launcher update. Progress is `(downloaded,
/// total)` bytes. The archive is removed when the function returns.
pub fn download_update<F>(
    update: &LauncherUpdate,
    exe_path: &Path,
    downloads_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<PathBuf, SelfUpdateError>
where
    F: FnMut(u64, u64),
{
    check_install_folder(exe_path)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(SelfUpdateError::Cancelled);
    }

    fs::create_dir_all(downloads_dir).map_err(|err| {
        SelfUpdateError::Message(format!("Could not create the downloads folder: {err}"))
    })?;

    let agent = net::agent();
    let expected_hash = if let Some(choice) = &update.checksum {
        let text = net::fetch_text(&agent, &choice.url)
            .map_err(|err| SelfUpdateError::Message(format!("Checksum download failed: {err}")))?;
        let hash = catalog::checksum_for_asset(choice.kind, &text, &update.download.name)
            .map_err(SelfUpdateError::Message)?;
        Some(hash)
    } else {
        None
    };

    let file_name = Path::new(&update.download.name)
        .file_name()
        .and_then(|part| part.to_str())
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .unwrap_or("opencode-launcher.zip")
        .to_string();
    let part = downloads_dir.join(format!("{file_name}.part"));
    let _ = fs::remove_file(&part);

    let downloaded = download_to_file(
        &agent,
        &update.download.url,
        update.download.size,
        &part,
        cancel,
        &mut on_progress,
    );
    if let Err(err) = downloaded {
        let _ = fs::remove_file(&part);
        return Err(err);
    }

    if cancel.load(Ordering::Relaxed) {
        let _ = fs::remove_file(&part);
        return Err(SelfUpdateError::Cancelled);
    }

    install_archive(&part, expected_hash.as_deref(), exe_path)
}

fn download_to_file(
    agent: &ureq::Agent,
    url: &str,
    fallback_size: u64,
    part: &Path,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<u64, SelfUpdateError> {
    let response = agent.get(url).call().map_err(|err| {
        SelfUpdateError::Message(format!(
            "Download failed: {}",
            net::friendly_request_error(&err)
        ))
    })?;
    let total = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(fallback_size);

    let mut reader = response.into_reader();
    let mut file = File::create(part)
        .map_err(|err| SelfUpdateError::Message(format!("Could not save the download: {err}")))?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;

    on_progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(SelfUpdateError::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|err| SelfUpdateError::Message(format!("Download failed: {err}")))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(|err| {
            SelfUpdateError::Message(format!("Could not save the download: {err}"))
        })?;
        downloaded += read as u64;
        if downloaded - last_reported >= 64 * 1024 || (total > 0 && downloaded >= total) {
            last_reported = downloaded;
            on_progress(downloaded, total);
        }
    }
    file.flush()
        .map_err(|err| SelfUpdateError::Message(format!("Could not save the download: {err}")))?;
    let final_total = total.max(downloaded);
    on_progress(downloaded, final_total);
    Ok(downloaded)
}

/// Replace `exe` with the waiting file when one exists. Used on platforms
/// where a running exe can be replaced (Linux and macOS dev builds).
pub fn swap_waiting(waiting: &Path, exe: &Path) -> Result<(), String> {
    if !waiting.is_file() {
        return Ok(());
    }
    fs::rename(waiting, exe).map_err(|err| format!("Could not swap in the new launcher: {err}"))
}

/// Start-up swap for a waiting launcher update from a previous run. The old
/// process has already exited when the next start begins.
///
/// Returns true when the swap was handed to a helper process that waits for
/// this process to exit (Windows), so the caller must exit now. Returns false
/// when nothing was waiting or the swap happened directly.
pub fn apply_waiting_on_start(exe_path: &Path) -> bool {
    let waiting = waiting_path(exe_path);
    if !waiting.is_file() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = format!(
            "timeout /t 1 /nobreak >nul & move /Y \"{}\" \"{}\" & start \"\" \"{}\"",
            waiting.display(),
            exe_path.display(),
            exe_path.display()
        );
        match std::process::Command::new("cmd")
            .args(["/C", script.as_str()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        {
            Ok(_) => true,
            // Could not start the helper; keep running and try next start.
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = swap_waiting(&waiting, exe_path);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_file_sits_beside_the_current_exe() {
        let exe = Path::new("/opt/opp/opencode-launcher.exe");
        assert_eq!(
            waiting_path(exe),
            PathBuf::from("/opt/opp/opencode-launcher.new.exe")
        );
        assert_eq!(waiting_path(exe).parent(), exe.parent());
    }

    #[test]
    fn check_window_follows_the_saved_interval() {
        let now = DateTime::parse_from_rfc3339("2026-12-26T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let cache = LauncherReleaseCache {
            checked_at: now - Duration::minutes(45),
            raw: Value::Null,
        };
        // Fresh within the default 30 minutes? No. Fresh within an hour? Yes.
        assert!(should_check_within(
            Some(&cache),
            now,
            std::time::Duration::from_secs(30 * 60)
        ));
        assert!(!should_check_within(
            Some(&cache),
            now,
            std::time::Duration::from_secs(60 * 60)
        ));
        assert!(should_check_within(
            None,
            now,
            std::time::Duration::from_secs(60 * 60)
        ));
        // The old daily window keeps working: 45 minutes old is fresh for a
        // day, 25 hours old is not.
        assert!(cache.is_fresh(now));
        let stale = LauncherReleaseCache {
            checked_at: now - Duration::hours(25),
            raw: Value::Null,
        };
        assert!(!stale.is_fresh(now));
    }

    #[test]
    fn launcher_zip_name_pattern() {
        assert!(is_launcher_zip("opencode-launcher-0.2.0-windows-x64.zip"));
        assert!(!is_launcher_zip("opencode-launcher-windows-x64.zip"));
        assert!(!is_launcher_zip("opencode-launcher-0.2.0-linux-x64.zip"));
        assert!(!is_launcher_zip(
            "opencode-launcher-0.2.0-windows-x64.zip.bak"
        ));
    }
}
