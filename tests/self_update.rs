//! Launcher self-update checks with fake releases and fake downloads.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use opencode_launcher::self_update::{
    self, LauncherReleaseCache, SelfUpdateError, CHECKSUM_FAILED, NOT_WRITABLE,
};
use opencode_launcher::version::Version;
use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn current() -> Version {
    Version::parse_loose("0.1.0").expect("current version is semver")
}

fn make_zip(path: &Path, exe_name: &str, exe_bytes: &[u8]) {
    let file = File::create(path).unwrap();
    let mut writer = ZipWriter::new(file);
    writer
        .start_file(exe_name, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(exe_bytes).unwrap();
    writer.finish().unwrap();
}

fn fake_release_with_checksum() -> serde_json::Value {
    json!({
        "tag_name": "v0.2.0",
        "html_url": "https://github.com/opencodepers/meridian-launcher/releases/tag/v0.2.0",
        "assets": [
            {
                "name": "SHA256SUMS",
                "browser_download_url": "https://example.invalid/SHA256SUMS",
                "size": 120
            },
            {
                "name": "opencode-launcher-0.2.0-windows-x64.zip",
                "browser_download_url": "https://example.invalid/opencode-launcher-0.2.0-windows-x64.zip",
                "size": 5000
            }
        ]
    })
}

#[test]
fn no_usable_release_offers_no_update() {
    // A release without the Windows x64 zip cannot be installed.
    let no_zip = json!({
        "tag_name": "v0.2.0",
        "assets": [
            { "name": "notes.txt", "browser_download_url": "https://example.invalid/notes", "size": 3 },
            { "name": "opencode-launcher-0.2.0-linux-x64.tar.gz", "browser_download_url": "https://example.invalid/linux", "size": 4 }
        ]
    });
    assert!(self_update::parse_launcher_release(&no_zip).is_err());
    assert!(self_update::available_update(&current(), &no_zip).is_err());

    // No assets at all.
    let empty = json!({ "tag_name": "v0.2.0", "assets": [] });
    assert!(self_update::parse_launcher_release(&empty).is_err());

    // A current or older release is not offered as an update.
    let same = json!({
        "tag_name": "v0.1.0",
        "assets": [{
            "name": "opencode-launcher-0.1.0-windows-x64.zip",
            "browser_download_url": "https://example.invalid/old.zip",
            "size": 10
        }]
    });
    assert_eq!(
        self_update::available_update(&current(), &same).unwrap(),
        None
    );
    let older = json!({
        "tag_name": "v0.0.9",
        "assets": [{
            "name": "opencode-launcher-0.0.9-windows-x64.zip",
            "browser_download_url": "https://example.invalid/older.zip",
            "size": 10
        }]
    });
    assert_eq!(
        self_update::available_update(&current(), &older).unwrap(),
        None
    );
}

#[test]
fn newer_release_is_offered_and_staged_beside_the_exe() {
    let raw = fake_release_with_checksum();
    let update = self_update::available_update(&current(), &raw)
        .unwrap()
        .expect("newer release is offered");
    assert_eq!(update.label(), "v0.2.0");
    assert_eq!(
        update.download.name,
        "opencode-launcher-0.2.0-windows-x64.zip"
    );
    let checksum = update.checksum.expect("SHA256SUMS asset is picked");
    assert_eq!(checksum.name, "SHA256SUMS");

    // Fake download: a zip with a new exe.
    let dir = tempfile::tempdir().unwrap();
    let install_dir = dir.path().join("launcher");
    fs::create_dir_all(&install_dir).unwrap();
    let exe = install_dir.join("opencode-launcher.exe");
    fs::write(&exe, b"old launcher").unwrap();

    let archive = dir.path().join(&update.download.name);
    make_zip(&archive, "opencode-launcher.exe", b"new launcher binary");
    let hash = self_update::sha256_file(&archive).unwrap();
    let sums = format!("{hash}  {}\n", update.download.name);
    let expected =
        opencode_launcher::catalog::checksum_for_asset(checksum.kind, &sums, &update.download.name)
            .unwrap();
    assert_eq!(expected, hash);

    let waiting = self_update::install_archive(&archive, Some(&expected), &exe).unwrap();
    assert_eq!(waiting, self_update::waiting_path(&exe));
    assert_eq!(
        waiting.parent(),
        exe.parent(),
        "waiting file is beside the exe"
    );
    assert!(!archive.exists(), "download is removed after success");
    assert_eq!(
        fs::read(&exe).unwrap(),
        b"old launcher",
        "the running exe is never replaced"
    );
    assert_eq!(fs::read(&waiting).unwrap(), b"new launcher binary");

    // Next start: the waiting file is swapped in.
    self_update::swap_waiting(&waiting, &exe).unwrap();
    assert!(!waiting.exists());
    assert_eq!(fs::read(&exe).unwrap(), b"new launcher binary");
}

#[test]
fn bad_checksum_deletes_the_download_and_keeps_the_old_exe() {
    let dir = tempfile::tempdir().unwrap();
    let install_dir = dir.path().join("launcher");
    fs::create_dir_all(&install_dir).unwrap();
    let exe = install_dir.join("opencode-launcher.exe");
    fs::write(&exe, b"old launcher").unwrap();

    let archive = dir.path().join("opencode-launcher-0.2.0-windows-x64.zip");
    make_zip(&archive, "opencode-launcher.exe", b"new launcher binary");
    let wrong_hash = "0".repeat(64);

    let err = self_update::install_archive(&archive, Some(&wrong_hash), &exe).unwrap_err();
    assert_eq!(err, SelfUpdateError::ChecksumMismatch);
    assert_eq!(err.user_message(), "Checksum failed. Download deleted.");
    assert_eq!(err.user_message(), CHECKSUM_FAILED);
    assert!(
        !archive.exists(),
        "the download is deleted on a bad checksum"
    );
    assert!(
        !self_update::waiting_path(&exe).exists(),
        "no waiting file is written on a bad checksum"
    );
    assert_eq!(fs::read(&exe).unwrap(), b"old launcher");
}

#[cfg(unix)]
#[test]
fn not_writable_install_folder_is_reported_in_one_line() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let install_dir = dir.path().join("readonly");
    fs::create_dir_all(&install_dir).unwrap();
    let exe = install_dir.join("opencode-launcher.exe");
    fs::write(&exe, b"old launcher").unwrap();

    let archive = dir.path().join("opencode-launcher-0.2.0-windows-x64.zip");
    make_zip(&archive, "opencode-launcher.exe", b"new launcher binary");

    fs::set_permissions(&install_dir, fs::Permissions::from_mode(0o555)).unwrap();
    let check = self_update::check_install_folder(&exe);
    let result = self_update::install_archive(&archive, None, &exe);
    // Restore write access so the temp folder can be removed.
    fs::set_permissions(&install_dir, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(check, Err(SelfUpdateError::FolderNotWritable));
    let err = result.unwrap_err();
    assert_eq!(err, SelfUpdateError::FolderNotWritable);
    let message = err.user_message();
    assert_eq!(message, NOT_WRITABLE);
    assert!(!message.contains('\n'), "the message is one line");
    assert!(!self_update::waiting_path(&exe).exists());
    assert_eq!(fs::read(&exe).unwrap(), b"old launcher");
}

#[test]
fn quiet_check_runs_at_most_once_a_day() {
    let now: DateTime<Utc> = DateTime::parse_from_rfc3339("2026-12-25T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let fresh = LauncherReleaseCache {
        checked_at: now - Duration::hours(23),
        raw: json!({ "tag_name": "v0.2.0" }),
    };
    let stale = LauncherReleaseCache {
        checked_at: now - Duration::hours(25),
        raw: json!({ "tag_name": "v0.2.0" }),
    };
    assert!(!self_update::should_check_at_start(Some(&fresh), now));
    assert!(self_update::should_check_at_start(Some(&stale), now));
    assert!(self_update::should_check_at_start(None, now));

    // Cache round-trip on disk.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cache/launcher-release.json");
    fresh.save(&path).unwrap();
    let loaded = LauncherReleaseCache::load(&path).unwrap();
    assert_eq!(loaded.checked_at, fresh.checked_at);
    assert_eq!(loaded.raw, fresh.raw);
}
