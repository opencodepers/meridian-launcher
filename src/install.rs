use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::catalog::{self, AppId, AssetChoice, ChecksumChoice, PackageKind, Release};
use crate::net;
use crate::util;
use crate::version::Version;

/// Folder created inside `%LOCALAPPDATA%` (or beside the exe on fallback).
pub const DATA_FOLDER_NAME: &str = "opencode";

/// One installed app, as written to `launcher.json`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstallRecord {
    /// Normal version string without a leading `v`, such as `0.2.0`.
    pub version: String,
    /// Absolute path of the app folder under `Apps/<App>`.
    pub path: PathBuf,
    /// Executable path relative to `path`, using `/` separators.
    pub exe: String,
    /// RFC 3339 install time.
    #[serde(default)]
    pub installed_at: String,
}

impl InstallRecord {
    pub fn new(version: &Version, path: PathBuf, exe: String) -> Self {
        Self {
            version: version.plain(),
            path,
            exe: normalise_relative(&exe),
            installed_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        }
    }

    pub fn version(&self) -> Option<Version> {
        Version::parse_loose(&self.version).ok()
    }

    pub fn exe_path(&self) -> PathBuf {
        join_relative(&self.path, &self.exe)
    }

    pub fn exe_name(&self) -> Option<String> {
        self.exe_path()
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
    }

    pub fn is_present(&self) -> bool {
        self.exe_path().is_file()
    }
}

/// Join a manifest-relative path, skipping `..` so a manifest can never point
/// outside its app folder.
pub fn join_relative(base: &Path, relative: &str) -> PathBuf {
    let mut path = base.to_path_buf();
    for part in relative.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            continue;
        }
        path.push(part);
    }
    path
}

fn normalise_relative(relative: &str) -> String {
    relative
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .collect::<Vec<_>>()
        .join("/")
}

fn default_schema() -> u32 {
    1
}

/// Contents of `launcher.json`: install paths and versions.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub installs: BTreeMap<String, InstallRecord>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            schema_version: default_schema(),
            installs: BTreeMap::new(),
        }
    }
}

impl Manifest {
    /// Missing file is an empty manifest; a corrupt file is an error.
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|err| format!("launcher.json could not be read: {err}")),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(format!("launcher.json could not be read: {err}")),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        util::write_json_atomic(path, self)
    }

    pub fn get(&self, app: AppId) -> Option<&InstallRecord> {
        self.installs.get(app.key())
    }

    pub fn set(&mut self, app: AppId, record: InstallRecord) {
        self.installs.insert(app.key().to_string(), record);
    }

    pub fn remove(&mut self, app: AppId) -> Option<InstallRecord> {
        self.installs.remove(app.key())
    }
}

/// Per-user paths for the launcher.
///
/// Windows: `%LOCALAPPDATA%\opencode\` with `Apps\<app>`, `launcher.json`
/// and `cache\`. If that is not writable, `<folder beside the exe>\opencode\`
/// is used instead. On non-Windows dev machines the XDG data folder is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    pub base: PathBuf,
    pub apps_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub cache_path: PathBuf,
    pub settings_path: PathBuf,
}

impl AppPaths {
    pub fn at(base: impl Into<PathBuf>) -> Self {
        let base = base.into();
        let apps_dir = base.join("Apps");
        let cache_dir = base.join("cache");
        Self {
            downloads_dir: cache_dir.join("downloads"),
            manifest_path: base.join("launcher.json"),
            cache_path: cache_dir.join("catalog.json"),
            settings_path: base.join(crate::settings::SETTINGS_FILE_NAME),
            apps_dir,
            cache_dir,
            base,
        }
    }

    /// Find a writable data folder: the primary location first, then beside
    /// the current executable.
    pub fn discover() -> Result<Self, String> {
        let base = choose_writable_base(primary_base_dir(), fallback_base_dir())?;
        Ok(Self::at(base))
    }

    pub fn app_dir(&self, app: AppId) -> PathBuf {
        self.apps_dir.join(app.key())
    }
}

/// Primary data folder: `%LOCALAPPDATA%\opencode` on Windows, or the XDG
/// data folder on Linux/macOS. `OPENCODE_LAUNCHER_DATA_DIR` overrides it.
pub fn primary_base_dir() -> Option<PathBuf> {
    if let Some(override_dir) = env::var_os("OPENCODE_LAUNCHER_DATA_DIR") {
        if !override_dir.is_empty() {
            return Some(PathBuf::from(override_dir));
        }
    }
    if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(|value| PathBuf::from(value).join(DATA_FOLDER_NAME))
    } else if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        Some(PathBuf::from(xdg).join(DATA_FOLDER_NAME))
    } else {
        env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(|value| {
                PathBuf::from(value)
                    .join(".local/share")
                    .join(DATA_FOLDER_NAME)
            })
    }
}

/// Fallback: a folder beside the launcher executable.
pub fn fallback_base_dir() -> Option<PathBuf> {
    env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .map(|parent| parent.join(DATA_FOLDER_NAME))
}

/// Try the primary folder, then the fallback. Both are checked by actually
/// creating a probe file, not just by looking at permissions.
fn choose_writable_base(
    primary: Option<PathBuf>,
    fallback: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let mut tried = Vec::new();
    if let Some(primary) = primary {
        if ensure_writable(&primary) {
            return Ok(primary);
        }
        tried.push(primary);
    }
    if let Some(fallback) = fallback {
        if !tried.contains(&fallback) && ensure_writable(&fallback) {
            return Ok(fallback);
        }
    }
    Err("No writable data folder. Move the launcher to a folder you can write to.".to_string())
}

/// Create the folder and write a probe file. Returns false on any failure.
pub fn ensure_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-test-{}", unique_suffix()));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(mut file) => {
            let ok = file.write_all(b"ok").is_ok();
            drop(file);
            let _ = fs::remove_file(&probe);
            ok
        }
        Err(_) => false,
    }
}

/// True only for a direct child of `apps_dir` whose name is one of our apps.
pub fn app_dir_is_safe(apps_dir: &Path, app_dir: &Path) -> bool {
    let direct_child = app_dir.parent() == Some(apps_dir);
    let known_name = app_dir
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(AppId::from_key)
        .is_some();
    direct_child && known_name
}

/// Remove only `<apps_dir>/<App>`. Never touches a sibling, the apps folder
/// itself, or a linked folder. Returns true when a folder was deleted.
pub fn remove_app_folder(apps_dir: &Path, app: AppId) -> Result<bool, String> {
    let target = apps_dir.join(app.key());
    if !app_dir_is_safe(apps_dir, &target) {
        return Err("Refused to remove a folder outside the apps folder.".to_string());
    }
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err("Refused to remove a linked folder.".to_string());
            }
            let result = if meta.is_dir() {
                fs::remove_dir_all(&target)
            } else {
                fs::remove_file(&target)
            };
            result
                .map(|_| true)
                .map_err(|err| format!("Could not remove {}: {err}", app.name()))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("Could not remove {}: {err}", app.name())),
    }
}

/// Check whether a process with this executable name is running.
#[cfg(windows)]
pub fn is_process_running(exe_name: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let filter = format!("IMAGENAME eq {exe_name}");
    let output = std::process::Command::new("tasklist")
        .args(["/FI", filter.as_str(), "/NH", "/FO", "CSV"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
            let needle = format!("\"{}\"", exe_name.to_ascii_lowercase());
            text.lines()
                .any(|line| line.trim_start().starts_with(&needle))
        }
        _ => false,
    }
}

/// On Linux/macOS dev machines, inspect `/proc` so the running-app guard can
/// still be exercised. macOS has no `/proc`, so this returns false there.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn is_process_running(exe_name: &str) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(exe) = fs::read_link(entry.path().join("exe")) {
            if exe
                .file_name()
                .and_then(|part| part.to_str())
                .map(|part| part.eq_ignore_ascii_case(exe_name))
                .unwrap_or(false)
            {
                return true;
            }
        }
    }
    false
}

#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
pub fn is_process_running(_exe_name: &str) -> bool {
    false
}

/// Start an installed app.
pub fn launch_record(app: AppId, record: &InstallRecord) -> Result<(), String> {
    let exe = record.exe_path();
    if !exe.is_file() {
        return Err(format!(
            "{} is missing its installed program. Install it again.",
            app.name()
        ));
    }
    let mut command = std::process::Command::new(&exe);
    if let Some(parent) = exe.parent() {
        command.current_dir(parent);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not open {}: {err}", app.name()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStage {
    Downloading,
    Verifying,
    Installing,
}

impl JobStage {
    pub fn label(self) -> &'static str {
        match self {
            JobStage::Downloading => "Downloading",
            JobStage::Verifying => "Verifying checksum",
            JobStage::Installing => "Installing",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobProgress {
    pub stage: JobStage,
    pub downloaded: u64,
    pub total: u64,
}

impl JobProgress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.downloaded as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }

    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).round() as u32
    }

    /// One-line status for a downloading card or table row.
    pub fn status_line(&self) -> String {
        match self.stage {
            JobStage::Downloading => format!("Downloading {}%", self.percent()),
            JobStage::Verifying => "Verifying checksum".to_string(),
            JobStage::Installing => "Installing files".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    Cancelled,
    /// An app with this name is running. The message is "Close Stream first".
    Running(AppId),
    /// The SHA-256 did not match. The downloaded file was deleted.
    ChecksumMismatch,
    Message(String),
}

impl InstallError {
    pub fn user_message(&self) -> String {
        match self {
            InstallError::Cancelled => "Download cancelled.".to_string(),
            InstallError::Running(app) => format!("Close {} first", app.name()),
            InstallError::ChecksumMismatch => "Checksum failed. Download deleted.".to_string(),
            InstallError::Message(message) => util::one_line(message),
        }
    }
}

/// Download, verify, extract and install one release.
///
/// The download goes to `<downloads_dir>/<asset>.part` and is always removed
/// when this function returns, including after a checksum failure or cancel.
/// The app folder is replaced only after staging succeeded; the old folder is
/// kept as a backup until the new one is in place.
pub fn install_release<F>(
    app: AppId,
    release: &Release,
    apps_dir: &Path,
    downloads_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<InstallRecord, InstallError>
where
    F: FnMut(JobProgress),
{
    let Some(download) = release.download.as_ref() else {
        return Err(InstallError::Message(
            release
                .selection_error
                .clone()
                .unwrap_or_else(|| "No Windows x64 download in this release.".to_string()),
        ));
    };

    if cancel.load(Ordering::Relaxed) {
        return Err(InstallError::Cancelled);
    }
    if is_process_running(app.exe_hint()) {
        return Err(InstallError::Running(app));
    }

    fs::create_dir_all(downloads_dir).map_err(|err| {
        InstallError::Message(format!("Could not create the downloads folder: {err}"))
    })?;

    let part = downloads_dir.join(format!("{}.part", safe_asset_file_name(&download.name)));
    let _ = fs::remove_file(&part);

    let result = install_release_inner(
        app,
        &release.version,
        download,
        release.checksum.as_ref(),
        apps_dir,
        &part,
        cancel,
        &mut on_progress,
    );

    // The archive is no longer needed after success, and must not stay after
    // a checksum mismatch, cancel or any other failure.
    let _ = fs::remove_file(&part);
    result
}

#[allow(clippy::too_many_arguments)]
fn install_release_inner(
    app: AppId,
    version: &Version,
    download: &AssetChoice,
    checksum: Option<&ChecksumChoice>,
    apps_dir: &Path,
    part: &Path,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(JobProgress),
) -> Result<InstallRecord, InstallError> {
    let agent = net::agent();

    // Get the checksum before the big download when the release has one.
    let expected_hash = if let Some(choice) = checksum {
        let text = net::fetch_text(&agent, &choice.url)
            .map_err(|err| InstallError::Message(format!("Checksum download failed: {err}")))?;
        let hash = catalog::checksum_for_asset(choice.kind, &text, &download.name)
            .map_err(InstallError::Message)?;
        Some(hash)
    } else {
        None
    };

    let (downloaded, total, actual_hash) = download_to_file(
        &agent,
        &download.url,
        download.size,
        part,
        cancel,
        on_progress,
    )?;

    if cancel.load(Ordering::Relaxed) {
        return Err(InstallError::Cancelled);
    }

    on_progress(JobProgress {
        stage: JobStage::Verifying,
        downloaded,
        total,
    });

    if let Some(expected) = expected_hash {
        if actual_hash != expected {
            return Err(InstallError::ChecksumMismatch);
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err(InstallError::Cancelled);
    }
    if is_process_running(app.exe_hint()) {
        return Err(InstallError::Running(app));
    }

    on_progress(JobProgress {
        stage: JobStage::Installing,
        downloaded,
        total,
    });

    fs::create_dir_all(apps_dir)
        .map_err(|err| InstallError::Message(format!("Could not create the apps folder: {err}")))?;

    let suffix = unique_suffix();
    let staging = apps_dir.join(format!(".staging-{}-{suffix}", app.key()));
    fs::create_dir(&staging).map_err(|err| {
        InstallError::Message(format!("Could not create a staging folder: {err}"))
    })?;
    let _cleanup = StagingGuard {
        path: staging.clone(),
    };

    let (prepared_root, exe_rel) = match download.kind {
        PackageKind::Zip => stage_zip(part, &staging, app)?,
        PackageKind::SingleExe => stage_single_exe(part, &staging, app)?,
    };

    // Check again after staging: the user may have opened the old app while
    // the download or extraction was running.
    if is_process_running(app.exe_hint()) {
        return Err(InstallError::Running(app));
    }

    let target = apps_dir.join(app.key());
    if !app_dir_is_safe(apps_dir, &target) {
        return Err(InstallError::Message(
            "Refused to install outside the apps folder.".to_string(),
        ));
    }

    let backup = apps_dir.join(format!(".backup-{}-{suffix}", app.key()));
    let had_old = target.exists();
    if had_old {
        if let Err(err) = fs::rename(&target, &backup) {
            return Err(replace_failed(app, &err));
        }
    }

    if let Err(err) = fs::rename(&prepared_root, &target) {
        if had_old && !target.exists() {
            let _ = fs::rename(&backup, &target);
        }
        return Err(replace_failed(app, &err));
    }

    if had_old {
        let _ = fs::remove_dir_all(&backup);
    }

    Ok(InstallRecord::new(version, target, exe_rel))
}

fn replace_failed(app: AppId, _err: &std::io::Error) -> InstallError {
    InstallError::Message(format!(
        "Could not replace {}. Close {} and try again.",
        app.name(),
        app.name()
    ))
}

fn download_to_file(
    agent: &ureq::Agent,
    url: &str,
    fallback_size: u64,
    part: &Path,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(JobProgress),
) -> Result<(u64, u64, String), InstallError> {
    let response = agent.get(url).call().map_err(|err| {
        InstallError::Message(format!(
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
        .map_err(|err| InstallError::Message(format!("Could not save the download: {err}")))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;

    on_progress(JobProgress {
        stage: JobStage::Downloading,
        downloaded: 0,
        total,
    });

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(InstallError::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|err| InstallError::Message(format!("Download failed: {err}")))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|err| InstallError::Message(format!("Could not save the download: {err}")))?;
        hasher.update(&buffer[..read]);
        downloaded += read as u64;
        if downloaded - last_reported >= 64 * 1024 || (total > 0 && downloaded >= total) {
            last_reported = downloaded;
            on_progress(JobProgress {
                stage: JobStage::Downloading,
                downloaded,
                total,
            });
        }
    }

    file.flush()
        .map_err(|err| InstallError::Message(format!("Could not save the download: {err}")))?;
    let final_total = total.max(downloaded);
    on_progress(JobProgress {
        stage: JobStage::Downloading,
        downloaded,
        total: final_total,
    });

    Ok((downloaded, final_total, format!("{:x}", hasher.finalize())))
}

/// Extract a zip archive into `staging` and find the executable inside.
/// Returns the folder that should become the app folder and the exe path
/// relative to it. A single top-level folder is flattened.
pub(crate) fn stage_zip(
    archive_path: &Path,
    staging: &Path,
    app: AppId,
) -> Result<(PathBuf, String), InstallError> {
    let file = File::open(archive_path)
        .map_err(|err| InstallError::Message(format!("Could not open the download: {err}")))?;
    let mut archive = ZipArchive::new(file).map_err(|_| {
        InstallError::Message("The download is not a valid zip archive.".to_string())
    })?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| InstallError::Message("The zip archive could not be read.".to_string()))?;
        let Some(relative) = entry.enclosed_name() else {
            return Err(InstallError::Message(
                "The zip archive contains an unsafe path.".to_string(),
            ));
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        let output = staging.join(&relative);
        if entry.is_dir() {
            fs::create_dir_all(&output).map_err(|err| {
                InstallError::Message(format!("Could not extract the archive: {err}"))
            })?;
        } else {
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    InstallError::Message(format!("Could not extract the archive: {err}"))
                })?;
            }
            let mut out = File::create(&output).map_err(|err| {
                InstallError::Message(format!("Could not extract the archive: {err}"))
            })?;
            std::io::copy(&mut entry, &mut out).map_err(|err| {
                InstallError::Message(format!("Could not extract the archive: {err}"))
            })?;
        }
    }

    let root = single_top_level_folder(staging)?;
    let exe_rel = find_exe(&root, app.exe_hint()).ok_or_else(|| {
        InstallError::Message("No .exe was found inside the zip archive.".to_string())
    })?;
    Ok((root, exe_rel))
}

fn stage_single_exe(
    part: &Path,
    staging: &Path,
    app: AppId,
) -> Result<(PathBuf, String), InstallError> {
    let exe_name = app.exe_hint();
    let destination = staging.join(exe_name);
    fs::copy(part, &destination)
        .map_err(|err| InstallError::Message(format!("Could not stage {}: {err}", app.name())))?;
    Ok((staging.to_path_buf(), exe_name.to_string()))
}

fn single_top_level_folder(staging: &Path) -> Result<PathBuf, InstallError> {
    let entries: Vec<PathBuf> = fs::read_dir(staging)
        .map_err(|err| InstallError::Message(format!("Could not read the staging folder: {err}")))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    if entries.len() == 1 && entries[0].is_dir() {
        Ok(entries[0].clone())
    } else {
        Ok(staging.to_path_buf())
    }
}

/// Find the best executable under `root`, preferring the app's known exe name.
fn find_exe(root: &Path, exe_hint: &str) -> Option<String> {
    let mut exes = Vec::new();
    collect_exes(root, &mut exes);
    let chosen = exes
        .iter()
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.eq_ignore_ascii_case(exe_hint))
                .unwrap_or(false)
        })
        .or_else(|| exes.first())?
        .clone();

    let relative = chosen.strip_prefix(root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn collect_exes(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_exes(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
}

fn safe_asset_file_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .and_then(|part| part.to_str())
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .unwrap_or("download.bin")
        .to_string()
}

fn unique_suffix() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

/// What sits in the downloads folder, or what a clear removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearReport {
    pub files: usize,
    pub bytes: u64,
}

fn folder_summary(dir: &Path) -> ClearReport {
    let mut report = ClearReport::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return report;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            let sub = folder_summary(&path);
            report.files += sub.files;
            report.bytes += sub.bytes;
        } else {
            report.files += 1;
            report.bytes += meta.len();
        }
    }
    report
}

/// Count the files and bytes that Clear downloads would delete. Missing
/// folder counts as empty.
pub fn downloads_summary(dir: &Path) -> ClearReport {
    if dir.is_dir() {
        folder_summary(dir)
    } else {
        ClearReport::default()
    }
}

/// Delete everything inside the downloads folder and keep the folder itself.
/// Nothing outside `dir` is touched. Symlinks are removed, never followed.
pub fn clear_downloads(dir: &Path) -> Result<ClearReport, String> {
    if !dir.exists() {
        return Ok(ClearReport::default());
    }
    if !dir.is_dir() {
        return Err(format!(
            "The downloads path is not a folder: {}",
            dir.display()
        ));
    }
    let report = folder_summary(dir);
    let entries =
        fs::read_dir(dir).map_err(|err| format!("Could not read {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("Could not read {}: {err}", dir.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|err| format!("Could not read {}: {err}", path.display()))?;
        if meta.is_dir() {
            fs::remove_dir_all(&path)
                .map_err(|err| format!("Could not delete {}: {err}", path.display()))?;
        } else {
            fs::remove_file(&path)
                .map_err(|err| format!("Could not delete {}: {err}", path.display()))?;
        }
    }
    Ok(report)
}

struct StagingGuard {
    path: PathBuf,
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn chooses_primary_when_writable() {
        let dir = tempfile::tempdir().unwrap();
        let primary = dir.path().join("primary");
        let fallback = dir.path().join("fallback");
        let base = choose_writable_base(Some(primary.clone()), Some(fallback.clone())).unwrap();
        assert_eq!(base, primary);
        assert!(!fallback.exists());
        assert!(ensure_writable(&primary));
    }

    #[test]
    fn falls_back_when_primary_is_not_writable() {
        let dir = tempfile::tempdir().unwrap();
        // A path occupied by a regular file cannot become a folder.
        let primary = dir.path().join("not-a-folder");
        fs::write(&primary, b"x").unwrap();
        let fallback = dir.path().join("beside-exe").join(DATA_FOLDER_NAME);
        let base = choose_writable_base(Some(primary), Some(fallback.clone())).unwrap();
        assert_eq!(base, fallback);

        let paths = AppPaths::at(base);
        assert_eq!(paths.apps_dir.join("Stream"), paths.app_dir(AppId::Stream));
        assert_eq!(
            paths.manifest_path,
            dir.path().join("beside-exe/opencode/launcher.json")
        );
        assert_eq!(
            paths.cache_path,
            dir.path().join("beside-exe/opencode/cache/catalog.json")
        );
    }

    #[test]
    fn no_writable_folder_is_a_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let occupied = dir.path().join("file");
        fs::write(&occupied, b"x").unwrap();
        let err = choose_writable_base(Some(occupied.clone()), Some(occupied)).unwrap_err();
        assert!(err.contains("No writable data folder"));
    }

    #[test]
    fn manifest_round_trip_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode/launcher.json");
        let missing = Manifest::load(&path).unwrap();
        assert!(missing.installs.is_empty());

        let mut manifest = Manifest::default();
        let record = InstallRecord::new(
            &Version::parse_loose("v0.2.0").unwrap(),
            dir.path().join("Apps/Stream"),
            "Stream.exe".to_string(),
        );
        manifest.set(AppId::Stream, record.clone());
        manifest.save(&path).unwrap();

        let loaded = Manifest::load(&path).unwrap();
        assert_eq!(loaded.schema_version, 1);
        assert_eq!(loaded.get(AppId::Stream), Some(&record));
        assert_eq!(record.version, "0.2.0");
        assert_eq!(record.exe_path(), dir.path().join("Apps/Stream/Stream.exe"));
        assert_eq!(record.exe_name().as_deref(), Some("Stream.exe"));
        assert!(loaded.get(AppId::Grove).is_none());

        fs::write(&path, b"{ broken").unwrap();
        assert!(Manifest::load(&path).is_err());
    }

    #[test]
    fn relative_paths_cannot_escape_the_app_folder() {
        let base = Path::new("/tmp/apps/Stream");
        assert_eq!(join_relative(base, "../../evil.exe"), base.join("evil.exe"));
        assert_eq!(
            join_relative(base, "bin\\Stream.exe"),
            base.join("bin").join("Stream.exe")
        );
        assert_eq!(normalise_relative("a\\b/./c.exe"), "a/b/c.exe");
    }

    #[test]
    fn remove_only_deletes_that_app_folder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("opencode");
        let apps = base.join("Apps");
        fs::create_dir_all(apps.join("Stream")).unwrap();
        fs::create_dir_all(apps.join("Grove")).unwrap();
        fs::write(apps.join("Stream/Stream.exe"), b"stream").unwrap();
        fs::write(apps.join("Grove/grove.exe"), b"grove").unwrap();
        fs::write(base.join("launcher.json"), b"{}").unwrap();

        assert!(app_dir_is_safe(&apps, &apps.join("Stream")));
        assert!(!app_dir_is_safe(&apps, &base.join("launcher.json")));
        assert!(!app_dir_is_safe(&apps, &apps.join("Other")));
        assert!(!app_dir_is_safe(&apps, &apps.join("..").join("Grove")));

        assert!(remove_app_folder(&apps, AppId::Stream).unwrap());
        assert!(!apps.join("Stream").exists());
        assert!(apps.join("Grove/grove.exe").is_file());
        assert!(base.join("launcher.json").is_file());
        assert!(!remove_app_folder(&apps, AppId::Stream).unwrap());
        assert!(!remove_app_folder(&apps, AppId::OpenEmber).unwrap());
    }

    fn write_test_zip(path: &Path, files: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut writer = ZipWriter::new(file);
        for (name, bytes) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn zip_staging_flattens_one_top_folder_and_finds_exe() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("Stream-9.9.0-windows-x64.zip");
        write_test_zip(
            &archive,
            &[
                ("Stream-9.9.0-windows-x64/README.md", b"readme"),
                (
                    "Stream-9.9.0-windows-x64/Stream.exe",
                    b"MZ fake stream binary",
                ),
                ("Stream-9.9.0-windows-x64/assets/icon.png", b"png"),
            ],
        );
        let staging = dir.path().join("staging");
        fs::create_dir(&staging).unwrap();
        let (root, exe_rel) = stage_zip(&archive, &staging, AppId::Stream).unwrap();
        assert_eq!(root, staging.join("Stream-9.9.0-windows-x64"));
        assert_eq!(exe_rel, "Stream.exe");
        assert!(root.join("Stream.exe").is_file());
        assert!(root.join("assets/icon.png").is_file());
    }

    #[test]
    fn zip_staging_prefers_known_exe_and_keeps_nested_path() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("openember-v9.9.0-windows-x86_64.zip");
        write_test_zip(
            &archive,
            &[
                ("README.txt", b"top-level readme"),
                ("openember-9.9.0/helper.exe", b"helper"),
                ("openember-9.9.0/bin/openember.exe", b"ember"),
                ("openember-9.9.0/README.md", b"readme"),
            ],
        );
        let staging = dir.path().join("staging");
        fs::create_dir(&staging).unwrap();
        // Two top-level entries: no flattening, so the exe keeps its subfolder.
        let (root, exe_rel) = stage_zip(&archive, &staging, AppId::OpenEmber).unwrap();
        assert_eq!(root, staging);
        assert_eq!(exe_rel, "openember-9.9.0/bin/openember.exe");
    }

    #[test]
    fn zip_without_exe_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("Stream-1.0.0-windows-x64.zip");
        write_test_zip(&archive, &[("Stream-1.0.0/README.md", b"no exe")]);
        let staging = dir.path().join("staging");
        fs::create_dir(&staging).unwrap();
        let err = stage_zip(&archive, &staging, AppId::Stream).unwrap_err();
        assert!(err.user_message().contains("No .exe"));
    }

    #[test]
    fn clear_downloads_touches_only_the_downloads_folder() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("opencode");
        let paths = AppPaths::at(&base);
        fs::create_dir_all(&paths.downloads_dir).unwrap();
        fs::write(paths.downloads_dir.join("Stream-1.0.0.zip.part"), b"12345").unwrap();
        fs::create_dir_all(paths.downloads_dir.join("nested")).unwrap();
        fs::write(paths.downloads_dir.join("nested/old.zip"), b"abc").unwrap();
        fs::write(paths.base.join("keep.txt"), b"keep").unwrap();
        fs::create_dir_all(&paths.cache_dir).unwrap();
        fs::write(paths.cache_path.clone(), b"{}").unwrap();

        let summary = downloads_summary(&paths.downloads_dir);
        assert_eq!(summary, ClearReport { files: 2, bytes: 8 });
        // Summary alone deletes nothing.
        assert!(paths.downloads_dir.join("Stream-1.0.0.zip.part").is_file());

        let report = clear_downloads(&paths.downloads_dir).unwrap();
        assert_eq!(report, ClearReport { files: 2, bytes: 8 });
        assert!(paths.downloads_dir.is_dir(), "the folder itself stays");
        assert_eq!(fs::read_dir(&paths.downloads_dir).unwrap().count(), 0);
        assert!(paths.base.join("keep.txt").is_file());
        assert!(paths.cache_path.is_file());
        assert_eq!(
            clear_downloads(&paths.downloads_dir).unwrap(),
            ClearReport::default()
        );
        assert_eq!(
            downloads_summary(&paths.downloads_dir),
            ClearReport::default()
        );

        // Missing folder is empty, not an error.
        assert_eq!(
            clear_downloads(&paths.base.join("cache/missing")).unwrap(),
            ClearReport::default()
        );
    }

    #[test]
    fn progress_labels_and_percent() {
        let downloading = JobProgress {
            stage: JobStage::Downloading,
            downloaded: 4_200_000,
            total: 10_000_000,
        };
        assert_eq!(downloading.percent(), 42);
        assert_eq!(downloading.status_line(), "Downloading 42%");
        assert!((downloading.fraction() - 0.42).abs() < 0.0001);

        let verifying = JobProgress {
            stage: JobStage::Verifying,
            downloaded: 10,
            total: 10,
        };
        assert_eq!(verifying.status_line(), "Verifying checksum");
        assert_eq!(
            InstallError::Running(AppId::Stream).user_message(),
            "Close Stream first"
        );
        assert_eq!(
            InstallError::ChecksumMismatch.user_message(),
            "Checksum failed. Download deleted."
        );
    }
}
