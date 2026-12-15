use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::util;
use crate::version::Version;

/// The three apps that the launcher manages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppId {
    Stream,
    Grove,
    OpenEmber,
}

pub const ALL_APPS: [AppId; 3] = [AppId::Stream, AppId::Grove, AppId::OpenEmber];

impl AppId {
    pub fn repo(self) -> &'static str {
        match self {
            AppId::Stream => "Stream",
            AppId::Grove => "grove",
            AppId::OpenEmber => "openember",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AppId::Stream => "Stream",
            AppId::Grove => "Grove",
            AppId::OpenEmber => "OpenEmber",
        }
    }

    /// Folder name under `Apps/` and key in `launcher.json`.
    pub fn key(self) -> &'static str {
        self.name()
    }

    pub fn number(self) -> &'static str {
        match self {
            AppId::Stream => "01",
            AppId::Grove => "02",
            AppId::OpenEmber => "03",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            AppId::Stream => "Procedural 3D",
            AppId::Grove => "Procedural Flora",
            AppId::OpenEmber => "GPU Simulation",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            AppId::Stream => "Procedural 3D SOP workspace.",
            AppId::Grove => "Procedural tree and plant generator.",
            AppId::OpenEmber => "Real-time smoke and fire simulator.",
        }
    }

    /// Small caption shown on the drafting plate in a grid card.
    pub fn plate_note(self) -> &'static str {
        match self {
            AppId::Stream => "SOP · Network",
            AppId::Grove => "Mesh · Node graph",
            AppId::OpenEmber => "GPU · Solver",
        }
    }

    pub fn accent_rgb(self) -> (u8, u8, u8) {
        match self {
            AppId::Stream => (0x4F, 0x7C, 0xFF),
            AppId::Grove => (0x1E, 0x9E, 0x6A),
            AppId::OpenEmber => (0xFA, 0x50, 0x0F),
        }
    }

    /// File name we expect inside the download. Used as the primary hint
    /// when an archive contains more than one executable.
    pub fn exe_hint(self) -> &'static str {
        match self {
            AppId::Stream => "Stream.exe",
            AppId::Grove => "grove.exe",
            AppId::OpenEmber => "openember.exe",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        ALL_APPS.into_iter().find(|app| app.key() == key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageKind {
    /// A zip archive. Extract it and find the executable inside.
    Zip,
    /// A single executable file.
    SingleExe,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetChoice {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub kind: PackageKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumKind {
    /// A `SHA256SUMS.txt` style list: `<hash>  <file>` per line.
    SumsList,
    /// A `.sha256` file: a single hash, optionally followed by a file name.
    SingleHash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecksumChoice {
    pub name: String,
    pub url: String,
    pub kind: ChecksumKind,
}

/// A GitHub release after parsing and Windows x64 asset selection.
///
/// `download` is set when a usable asset exists. Otherwise
/// `selection_error` explains what was missing in plain language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub repo: String,
    pub tag: String,
    pub version: Version,
    pub html_url: String,
    pub published_at: Option<String>,
    pub assets: usize,
    pub download: Option<AssetChoice>,
    pub checksum: Option<ChecksumChoice>,
    pub selection_error: Option<String>,
}

impl Release {
    pub fn is_selectable(&self) -> bool {
        self.download.is_some()
    }
}

/// Parse a raw `releases/latest` answer. Only the fields the launcher needs
/// are kept, and the Windows x64 asset is chosen by name pattern.
pub fn parse_release(app: AppId, raw: &Value) -> Result<Release, String> {
    let tag = raw
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Release has no tag.".to_string())?;
    let version =
        Version::parse_loose(tag).map_err(|_| format!("Release tag '{tag}' is not a version."))?;

    let html_url = raw
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/opencodepers")
        .to_string();
    let published_at = raw
        .get("published_at")
        .and_then(Value::as_str)
        .map(str::to_string);

    let mut assets = Vec::new();
    if let Some(items) = raw.get("assets").and_then(Value::as_array) {
        for item in items {
            let Some(name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = item.get("browser_download_url").and_then(Value::as_str) else {
                continue;
            };
            assets.push(ReleaseAsset {
                name: name.to_string(),
                url: url.to_string(),
                size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
            });
        }
    }

    let (download, checksum, selection_error) = match choose_asset(app, &version, &assets) {
        Ok((download, checksum)) => (Some(download), checksum, None),
        Err(message) => (None, None, Some(message)),
    };

    Ok(Release {
        repo: app.repo().to_string(),
        tag: tag.to_string(),
        version,
        html_url,
        published_at,
        assets: assets.len(),
        download,
        checksum,
        selection_error,
    })
}

/// Pick the Windows x64 download for an app by asset name pattern.
///
/// Stream:     `Stream-<ver>-windows-x64.zip` + optional `SHA256SUMS.txt`
/// Grove:      `grove.exe` (single file)
/// OpenEmber:  `openember-v<ver>-windows-x86_64.zip` + optional `<zip>.sha256`
pub fn choose_asset(
    app: AppId,
    release_version: &Version,
    assets: &[ReleaseAsset],
) -> Result<(AssetChoice, Option<ChecksumChoice>), String> {
    let chosen: &ReleaseAsset = match app {
        AppId::Stream => pick_zip(
            assets,
            release_version,
            "Stream-",
            "-windows-x64.zip",
            "No Stream Windows x64 .zip in this release.",
        )?,
        AppId::Grove => assets
            .iter()
            .find(|asset| asset.name.eq_ignore_ascii_case("grove.exe"))
            .ok_or_else(|| "No grove.exe in this release.".to_string())?,
        AppId::OpenEmber => pick_zip(
            assets,
            release_version,
            "openember-v",
            "-windows-x86_64.zip",
            "No OpenEmber Windows x64 .zip in this release.",
        )?,
    };

    let kind = match app {
        AppId::Grove => PackageKind::SingleExe,
        AppId::Stream | AppId::OpenEmber => PackageKind::Zip,
    };
    let download = AssetChoice {
        name: chosen.name.clone(),
        url: chosen.url.clone(),
        size: chosen.size,
        kind,
    };

    let checksum = match app {
        AppId::Stream => find_asset(assets, "SHA256SUMS.txt").map(|asset| ChecksumChoice {
            name: asset.name.clone(),
            url: asset.url.clone(),
            kind: ChecksumKind::SumsList,
        }),
        AppId::OpenEmber => {
            let wanted = format!("{}.sha256", chosen.name);
            find_asset(assets, &wanted).map(|asset| ChecksumChoice {
                name: asset.name.clone(),
                url: asset.url.clone(),
                kind: ChecksumKind::SingleHash,
            })
        }
        AppId::Grove => find_asset(assets, "grove.exe.sha256").map(|asset| ChecksumChoice {
            name: asset.name.clone(),
            url: asset.url.clone(),
            kind: ChecksumKind::SingleHash,
        }),
    };

    Ok((download, checksum))
}

fn find_asset<'a>(assets: &'a [ReleaseAsset], name: &str) -> Option<&'a ReleaseAsset> {
    assets.iter().find(|asset| asset.name == name)
}

fn pick_zip<'a>(
    assets: &'a [ReleaseAsset],
    release_version: &Version,
    prefix: &str,
    suffix: &str,
    missing_message: &str,
) -> Result<&'a ReleaseAsset, String> {
    let mut matches: Vec<(&ReleaseAsset, &str)> = assets
        .iter()
        .filter_map(|asset| {
            zip_version_segment(&asset.name, prefix, suffix).map(|segment| (asset, segment))
        })
        .collect();

    if matches.is_empty() {
        return Err(missing_message.to_string());
    }

    // If a release contains several matching zips, prefer the one whose
    // embedded version matches the release tag. Otherwise keep asset order.
    if let Some(pos) = matches.iter().position(|(_, segment)| {
        Version::parse_loose(segment)
            .map(|version| version == *release_version)
            .unwrap_or(false)
    }) {
        return Ok(matches.swap_remove(pos).0);
    }

    Ok(matches.swap_remove(0).0)
}

/// Extract the `<ver>` part of a Windows zip asset name.
/// Version strings are not compared literally, so future releases work.
fn zip_version_segment<'a>(name: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let segment = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let bytes = segment.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_digit() {
        return None;
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
    {
        return None;
    }
    Some(segment)
}

/// Parse a `SHA256SUMS.txt` style list. Returns `file name -> lower-case hash`.
pub fn parse_sha256sums(text: &str) -> BTreeMap<String, String> {
    let mut sums = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hash, rest)) = split_hash_and_name(line) else {
            continue;
        };
        let name = rest.strip_prefix('*').unwrap_or(rest).trim();
        let name = name.strip_prefix("./").unwrap_or(name);
        if name.is_empty() {
            continue;
        }
        // Keep the full relative name and the plain file name so lookups by
        // archive name work even if a sums file prefixes a folder. Hashes are
        // normalised to lower-case hex.
        let hash = hash.to_ascii_lowercase();
        sums.insert(name.to_string(), hash.clone());
        if let Some(base) = Path::new(name).file_name().and_then(|part| part.to_str()) {
            sums.entry(base.to_string()).or_insert(hash);
        }
    }
    sums
}

/// Parse a single-hash `.sha256` file. Accepts a bare hash or `<hash>  <file>`.
pub fn parse_sha256_file(text: &str) -> Result<String, String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let token = line.split_whitespace().next().unwrap_or("");
        if is_sha256(token) {
            return Ok(token.to_ascii_lowercase());
        }
        return Err("Checksum file does not contain a valid SHA-256 hash.".to_string());
    }
    Err("Checksum file is empty.".to_string())
}

/// Resolve the expected SHA-256 for a downloaded asset.
pub fn checksum_for_asset(
    kind: ChecksumKind,
    text: &str,
    asset_name: &str,
) -> Result<String, String> {
    match kind {
        ChecksumKind::SingleHash => parse_sha256_file(text),
        ChecksumKind::SumsList => {
            let sums = parse_sha256sums(text);
            if let Some(hash) = sums.get(asset_name) {
                return Ok(hash.clone());
            }
            if let Some(base) = Path::new(asset_name).file_name().and_then(|p| p.to_str()) {
                if let Some(hash) = sums.get(base) {
                    return Ok(hash.clone());
                }
            }
            Err(format!("No checksum entry for {asset_name}."))
        }
    }
}

fn split_hash_and_name(line: &str) -> Option<(&str, &str)> {
    let split_at = line.find(char::is_whitespace)?;
    let (hash, rest) = line.split_at(split_at);
    if !is_sha256(hash) {
        return None;
    }
    Some((hash, rest.trim_start()))
}

pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One cached `releases/latest` answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedRelease {
    /// When this answer was fetched from GitHub.
    pub checked_at: DateTime<Utc>,
    /// The last raw GitHub answer, kept so the window works offline.
    pub raw: Value,
}

/// On-disk cache in the launcher data folder (`cache/catalog.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CatalogCache {
    /// Time of the last complete, successful check of all three repos.
    #[serde(default)]
    pub last_checked: Option<DateTime<Utc>>,
    #[serde(default)]
    pub releases: BTreeMap<String, CachedRelease>,
}

impl CatalogCache {
    pub fn load(path: &Path) -> Self {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => return Self::default(),
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        util::write_json_atomic(path, self)
    }

    pub fn get(&self, app: AppId) -> Option<&CachedRelease> {
        self.releases.get(app.key())
    }

    pub fn set(&mut self, app: AppId, raw: Value, checked_at: DateTime<Utc>) {
        self.releases
            .insert(app.key().to_string(), CachedRelease { checked_at, raw });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(name: &str) -> Value {
        let text = match name {
            "stream" => include_str!("../tests/fixtures/stream_latest_release.json"),
            "grove" => include_str!("../tests/fixtures/grove_latest_release.json"),
            "openember" => include_str!("../tests/fixtures/openember_latest_release.json"),
            other => panic!("unknown fixture {other}"),
        };
        serde_json::from_str(text).expect("fixture is JSON")
    }

    #[test]
    fn stream_picks_windows_zip_and_sums() {
        let release = parse_release(AppId::Stream, &fixture("stream")).unwrap();
        assert_eq!(release.version, Version::parse_loose("v0.2.0").unwrap());
        assert_eq!(release.tag, "v0.2.0");
        assert!(release.selection_error.is_none());

        let download = release.download.unwrap();
        assert_eq!(download.name, "Stream-0.2.0-windows-x64.zip");
        assert_eq!(download.kind, PackageKind::Zip);
        assert!(download
            .url
            .ends_with("/releases/download/v0.2.0/Stream-0.2.0-windows-x64.zip"));
        assert!(download.size > 1_000_000);

        let checksum = release.checksum.unwrap();
        assert_eq!(checksum.name, "SHA256SUMS.txt");
        assert_eq!(checksum.kind, ChecksumKind::SumsList);
    }

    #[test]
    fn grove_picks_single_exe_without_checksum() {
        let release = parse_release(AppId::Grove, &fixture("grove")).unwrap();
        assert_eq!(release.version, Version::parse_loose("0.2.0").unwrap());
        let download = release.download.unwrap();
        assert_eq!(download.name, "grove.exe");
        assert_eq!(download.kind, PackageKind::SingleExe);
        assert!(download
            .url
            .ends_with("/releases/download/v0.2.0/grove.exe"));
        assert!(release.checksum.is_none());
    }

    #[test]
    fn openember_picks_windows_zip_and_its_sha256() {
        let release = parse_release(AppId::OpenEmber, &fixture("openember")).unwrap();
        assert_eq!(release.version, Version::parse_loose("v0.21.0").unwrap());
        let download = release.download.unwrap();
        assert_eq!(download.name, "openember-v0.21.0-windows-x86_64.zip");
        assert_eq!(download.kind, PackageKind::Zip);
        let checksum = release.checksum.unwrap();
        assert_eq!(checksum.name, "openember-v0.21.0-windows-x86_64.zip.sha256");
        assert_eq!(checksum.kind, ChecksumKind::SingleHash);
    }

    #[test]
    fn future_versions_and_other_platforms_are_ignored() {
        let raw = json!({
            "tag_name": "v2.4.1",
            "html_url": "https://example.invalid/release",
            "assets": [
                { "name": "Stream-2.4.1-linux-x64.zip", "browser_download_url": "https://example.invalid/linux", "size": 1 },
                { "name": "stream-2.4.1-source.zip", "browser_download_url": "https://example.invalid/src", "size": 1 },
                { "name": "Stream-2.4.1-windows-x64.tar.gz", "browser_download_url": "https://example.invalid/tar", "size": 1 },
                { "name": "Stream-2.4.1-windows-x64.zip", "browser_download_url": "https://example.invalid/win", "size": 7 },
                { "name": "SHA256SUMS.txt", "browser_download_url": "https://example.invalid/sums", "size": 9 }
            ]
        });
        let release = parse_release(AppId::Stream, &raw).unwrap();
        assert_eq!(release.version.plain(), "2.4.1");
        let download = release.download.unwrap();
        assert_eq!(download.name, "Stream-2.4.1-windows-x64.zip");
        assert_eq!(download.url, "https://example.invalid/win");
        assert_eq!(
            release.checksum.unwrap().url,
            "https://example.invalid/sums"
        );
    }

    #[test]
    fn future_openember_without_v_in_tag_still_works() {
        let raw = json!({
            "tag_name": "3.0.0",
            "assets": [
                { "name": "openember-v3.0.0-windows-x86_64.zip", "browser_download_url": "https://example.invalid/win", "size": 10 },
                { "name": "openember-v3.0.0-windows-x86_64.zip.sha256", "browser_download_url": "https://example.invalid/sha", "size": 2 }
            ]
        });
        let release = parse_release(AppId::OpenEmber, &raw).unwrap();
        assert_eq!(release.version.plain(), "3.0.0");
        assert_eq!(
            release.download.unwrap().name,
            "openember-v3.0.0-windows-x86_64.zip"
        );
    }

    #[test]
    fn missing_or_wrong_platform_assets_are_not_guessed() {
        let raw = json!({
            "tag_name": "v0.9.0",
            "assets": [
                { "name": "grove-linux-x86_64", "browser_download_url": "https://example.invalid/linux", "size": 5 }
            ]
        });
        let release = parse_release(AppId::Grove, &raw).unwrap();
        assert!(release.download.is_none());
        assert!(release.checksum.is_none());
        assert!(release.selection_error.unwrap().contains("grove.exe"));

        let stream = parse_release(AppId::Stream, &fixture("grove")).unwrap();
        assert!(stream.download.is_none());
        assert!(stream
            .selection_error
            .unwrap()
            .contains("No Stream Windows x64 .zip"));

        let openember = parse_release(AppId::OpenEmber, &fixture("stream")).unwrap();
        assert!(openember.download.is_none());
        assert!(openember
            .selection_error
            .unwrap()
            .contains("No OpenEmber Windows x64 .zip"));
    }

    #[test]
    fn non_windows_zip_names_are_rejected() {
        assert!(
            zip_version_segment("Stream-windows-x64.zip", "Stream-", "-windows-x64.zip").is_none()
        );
        assert!(zip_version_segment(
            "Stream-0.2.0-windows-x64.zip.bak",
            "Stream-",
            "-windows-x64.zip"
        )
        .is_none());
        assert_eq!(
            zip_version_segment(
                "Stream-0.2.0-windows-x64.zip",
                "Stream-",
                "-windows-x64.zip"
            ),
            Some("0.2.0")
        );
        assert_eq!(
            zip_version_segment(
                "openember-v0.21.0-windows-x86_64.zip",
                "openember-v",
                "-windows-x86_64.zip"
            ),
            Some("0.21.0")
        );
    }

    #[test]
    fn checksum_sums_list_parsing() {
        let sums = "\
47859200d9aaf498ae63188d4b00b7340237086bc2f5f7683c04998fb48dbd58  Stream-0.2.0-linux-x64.tar.gz\r\n\
DBF45138DBA4C0A9EAA8F94E8EE73F88B9CE03AEB63EAA807F37AFFE91BAC715  Stream-0.2.0-windows-x64.zip\r\n\
# comment line\r\n\
not-a-hash  ignored.bin\r\n\
a76016783e7fafb04a33b035b8d9130588f7f7400ba91cacb880a41f16e925e1 *./Stream-0.2.0-linux-x64.zip\r\n";
        let map = parse_sha256sums(sums);
        assert_eq!(
            map.get("Stream-0.2.0-windows-x64.zip").map(String::as_str),
            Some("dbf45138dba4c0a9eaa8f94e8ee73f88b9ce03aeb63eaa807f37affe91bac715")
        );
        assert_eq!(
            map.get("Stream-0.2.0-linux-x64.zip").map(String::as_str),
            Some("a76016783e7fafb04a33b035b8d9130588f7f7400ba91cacb880a41f16e925e1")
        );
        assert!(!map.contains_key("ignored.bin"));
        assert_eq!(map.len(), 3);

        let hash = checksum_for_asset(ChecksumKind::SumsList, sums, "Stream-0.2.0-windows-x64.zip")
            .unwrap();
        assert_eq!(
            hash,
            "dbf45138dba4c0a9eaa8f94e8ee73f88b9ce03aeb63eaa807f37affe91bac715"
        );
    }

    #[test]
    fn checksum_single_hash_and_missing_entry() {
        let sha = "a84db90959a42f8f4d128e64a62d56c74c6d2c0013c1630e4a3f0bc13b4e5c69  openember-v0.21.0-windows-x86_64.zip\r\n";
        assert_eq!(
            parse_sha256_file(sha).unwrap(),
            "a84db90959a42f8f4d128e64a62d56c74c6d2c0013c1630e4a3f0bc13b4e5c69"
        );
        assert_eq!(
            parse_sha256_file("a84db90959a42f8f4d128e64a62d56c74c6d2c0013c1630e4a3f0bc13b4e5c69")
                .unwrap(),
            "a84db90959a42f8f4d128e64a62d56c74c6d2c0013c1630e4a3f0bc13b4e5c69"
        );
        assert!(parse_sha256_file("").is_err());
        assert!(parse_sha256_file("not a hash").is_err());
        assert!(checksum_for_asset(
            ChecksumKind::SingleHash,
            "zzzz",
            "openember-v0.21.0-windows-x86_64.zip"
        )
        .is_err());
        let err = checksum_for_asset(
            ChecksumKind::SumsList,
            "dbf45138dba4c0a9eaa8f94e8ee73f88b9ce03aeb63eaa807f37affe91bac715  other.zip\r\n",
            "Stream-0.2.0-windows-x64.zip",
        )
        .unwrap_err();
        assert!(err.contains("No checksum entry"));
    }

    #[test]
    fn cache_round_trip_keeps_raw_answers_and_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache/catalog.json");
        let mut cache = CatalogCache::default();
        let at = DateTime::parse_from_rfc3339("2026-12-15T21:20:00Z")
            .unwrap()
            .with_timezone(&Utc);
        cache.last_checked = Some(at);
        cache.set(AppId::Grove, fixture("grove"), at);
        cache.save(&path).unwrap();

        let loaded = CatalogCache::load(&path);
        assert_eq!(loaded.last_checked, Some(at));
        let cached = loaded.get(AppId::Grove).unwrap();
        assert_eq!(cached.checked_at, at);
        let release = parse_release(AppId::Grove, &cached.raw).unwrap();
        assert_eq!(release.version.plain(), "0.2.0");
        assert!(loaded.get(AppId::Stream).is_none());
    }
}
