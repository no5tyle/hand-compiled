use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const DEFAULT_RELEASES_API_URL: &str =
    "https://api.github.com/repos/no5tyle/hand-compiled/releases/latest";
pub const EVENT_UPDATE_PROGRESS: &str = "updater:progress";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksums_url: Option<String>,
    pub can_self_update: bool,
    pub appimage_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    /// "downloading" | "verifying" | "installing" | "ready" | "error"
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInstallResult {
    pub installed_version: String,
    pub appimage_path: String,
    pub sha256: String,
    pub checksum_verified: bool,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseResponse {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubReleaseAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Returns the compile-time release tag injected by CI (`HAND_COMPILED_RELEASE_TAG`),
/// falling back to `v<CARGO_PKG_VERSION>`.
pub fn current_app_version() -> String {
    if let Some(tag) = option_env!("HAND_COMPILED_RELEASE_TAG") {
        let trimmed = tag.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

/// Parses a `vMAJOR.MINOR.PATCH[-prerelease]` version string into `(major, minor, patch, is_prerelease)`.
pub fn parse_semver(tag: &str) -> Option<(u64, u64, u64, bool)> {
    let cleaned = tag.trim().trim_start_matches(['v', 'V']);
    if cleaned.is_empty() {
        return None;
    }
    let (core, is_prerelease) = match cleaned.split_once('-') {
        Some((c, _)) => (c, true),
        None => (cleaned, false),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u64>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u64>().ok()).unwrap_or(0);
    Some((major, minor, patch, is_prerelease))
}

/// Returns `true` when `latest` is strictly newer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some((c_maj, c_min, c_pat, c_pre)), Some((l_maj, l_min, l_pat, l_pre))) => {
            match (l_maj, l_min, l_pat).cmp(&(c_maj, c_min, c_pat)) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                // Stable release supersedes a prerelease with the same numeric version
                std::cmp::Ordering::Equal => c_pre && !l_pre,
            }
        }
        _ => current.trim() != latest.trim(),
    }
}

fn normalize_asset_filename(name: &str) -> String {
    name.trim()
        .trim_start_matches("./")
        .trim_start_matches('*')
        .to_ascii_lowercase()
        .replace(' ', ".")
}

/// Parses a `SHA256SUMS.txt` file and returns the lowercase hex SHA-256 for `asset_name`.
/// Handles GitHub Releases replacing spaces with dots in uploaded asset names.
pub fn parse_sha256sums(text: &str, asset_name: &str) -> Option<String> {
    let want = normalize_asset_filename(asset_name);
    let mut single_hash: Option<String> = None;
    let mut entry_count = 0usize;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut split = trimmed.splitn(2, char::is_whitespace);
        let hash = split.next()?.trim().to_ascii_lowercase();
        let file = split.next().unwrap_or("").trim();
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        entry_count += 1;
        single_hash = Some(hash.clone());
        if !file.is_empty() && normalize_asset_filename(file) == want {
            return Some(hash);
        }
    }

    // If SHA256SUMS.txt contains exactly one valid AppImage entry, accept it as fallback
    if entry_count == 1 {
        return single_hash;
    }
    None
}

/// Detects whether the current process is running from a writable Linux `.AppImage` file.
pub fn detect_appimage_target() -> (bool, Option<String>) {
    let Ok(raw) = std::env::var("APPIMAGE") else {
        return (false, None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (false, None);
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return (false, Some(trimmed.to_string()));
    }
    let writable = path
        .parent()
        .map(|parent| {
            let probe = parent.join(format!(".hc-write-probe-{}", std::process::id()));
            match fs::write(&probe, b"") {
                Ok(_) => {
                    let _ = fs::remove_file(&probe);
                    true
                }
                Err(_) => false,
            }
        })
        .unwrap_or(false);
    (writable, Some(trimmed.to_string()))
}

fn select_release_assets(
    assets: &[GithubReleaseAsset],
) -> (Option<GithubReleaseAsset>, Option<GithubReleaseAsset>) {
    let appimage = assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".appimage") && (lower.contains("amd64") || lower.contains("x86_64"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
        })
        .cloned();

    let checksums = assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .cloned();

    (appimage, checksums)
}

/// Checks GitHub Releases (`releases/latest`) for a newer version of Hand Compiled.
pub async fn check_for_app_update() -> Result<UpdateCheckResult, String> {
    let current = current_app_version();
    let client = reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let release: GithubReleaseResponse = client
        .get(DEFAULT_RELEASES_API_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to reach GitHub Releases: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub Releases API returned an error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub Release JSON: {e}"))?;

    let (appimage_asset, checksums_asset) = select_release_assets(&release.assets);
    let (writable_appimage, appimage_path) = detect_appimage_target();
    let update_available = is_newer_version(&current, &release.tag_name);

    Ok(UpdateCheckResult {
        current_version: current,
        latest_version: release.tag_name.clone(),
        update_available,
        release_name: release
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Hand Compiled {}", release.tag_name)),
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        published_at: release.published_at,
        asset_name: appimage_asset.as_ref().map(|a| a.name.clone()),
        asset_url: appimage_asset.as_ref().map(|a| a.browser_download_url.clone()),
        asset_size: appimage_asset.as_ref().map(|a| a.size),
        checksums_url: checksums_asset.map(|a| a.browser_download_url),
        can_self_update: writable_appimage && appimage_asset.is_some(),
        appimage_path,
    })
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    message: impl Into<String>,
) {
    let percent = total_bytes.and_then(|total| {
        if total == 0 {
            None
        } else {
            Some(((downloaded_bytes.saturating_mul(100)) / total).min(100) as u8)
        }
    });
    let _ = app.emit(
        EVENT_UPDATE_PROGRESS,
        UpdateProgressEvent {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent,
            message: message.into(),
        },
    );
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::metadata(path)
        .map_err(|e| format!("Failed to read permissions for {}: {e}", path.display()))?;
    let mut perms = meta.permissions();
    perms.set_mode(perms.mode() | 0o755);
    fs::set_permissions(path, perms)
        .map_err(|e| format!("Failed to mark {} executable: {e}", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn replace_file_atomically(staged_tmp: &Path, target: &Path) -> Result<(), String> {
    make_executable(staged_tmp)?;
    fs::rename(staged_tmp, target).map_err(|e| {
        format!(
            "Failed to replace {} with updated AppImage: {e}",
            target.display()
        )
    })
}

/// Downloads the latest `.AppImage`, verifies its SHA-256 against `SHA256SUMS.txt` when
/// available, and atomically replaces the running `$APPIMAGE` binary on disk.
pub async fn download_and_install_update(
    app: &AppHandle,
    info: &UpdateCheckResult,
) -> Result<UpdateInstallResult, String> {
    let (writable, detected_path) = detect_appimage_target();
    let target_str = detected_path.ok_or_else(|| {
        "Self-update is only available when running Hand Compiled from an AppImage.".to_string()
    })?;
    if !writable {
        return Err(format!(
            "Cannot write to AppImage directory for '{target_str}'. Move the AppImage to a writable folder such as ~/Applications."
        ));
    }

    let asset_url = info
        .asset_url
        .as_deref()
        .filter(|s| s.starts_with("https://"))
        .ok_or_else(|| "Latest release does not contain a downloadable Linux AppImage.".to_string())?;
    let asset_name = info
        .asset_name
        .as_deref()
        .unwrap_or("Hand-Compiled.AppImage");

    let target_path = PathBuf::from(&target_str);
    let parent_dir = target_path
        .parent()
        .ok_or_else(|| "Invalid AppImage target path.".to_string())?;
    let file_stem = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Hand-Compiled.AppImage");
    let staged_tmp = parent_dir.join(format!(".{file_stem}.update.tmp"));

    let client = reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Failed to initialize download client: {e}"))?;

    emit_progress(
        app,
        "downloading",
        0,
        info.asset_size,
        format!("Downloading {}...", info.latest_version),
    );

    let mut resp = client
        .get(asset_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download AppImage: {e}"))?
        .error_for_status()
        .map_err(|e| format!("AppImage download returned error: {e}"))?;

    let total_bytes = resp.content_length().or(info.asset_size);

    let mut out_file = File::create(&staged_tmp)
        .map_err(|e| format!("Failed to create staging file {}: {e}", staged_tmp.display()))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| {
            let _ = fs::remove_file(&staged_tmp);
            format!("Network error while downloading update: {e}")
        })?
    {
        out_file.write_all(&chunk).map_err(|e| {
            let _ = fs::remove_file(&staged_tmp);
            format!("Disk write error while staging update: {e}")
        })?;
        hasher.update(&chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);

        if last_emit.elapsed() >= Duration::from_millis(120) {
            emit_progress(
                app,
                "downloading",
                downloaded,
                total_bytes,
                format!("Downloading {}...", info.latest_version),
            );
            last_emit = Instant::now();
        }
    }

    out_file.flush().map_err(|e| {
        let _ = fs::remove_file(&staged_tmp);
        format!("Failed to flush staged AppImage: {e}")
    })?;
    drop(out_file);

    let actual_sha256 = format!("{:x}", hasher.finalize());

    let mut checksum_verified = false;
    if let Some(checksums_url) = info
        .checksums_url
        .as_deref()
        .filter(|u| u.starts_with("https://"))
    {
        emit_progress(
            app,
            "verifying",
            downloaded,
            total_bytes,
            "Verifying SHA-256 checksum...",
        );
        let sums_text = client
            .get(checksums_url)
            .send()
            .await
            .map_err(|e| {
                let _ = fs::remove_file(&staged_tmp);
                format!("Failed to download SHA256SUMS.txt: {e}")
            })?
            .error_for_status()
            .map_err(|e| {
                let _ = fs::remove_file(&staged_tmp);
                format!("SHA256SUMS.txt returned error: {e}")
            })?
            .text()
            .await
            .map_err(|e| {
                let _ = fs::remove_file(&staged_tmp);
                format!("Failed to read SHA256SUMS.txt: {e}")
            })?;

        if let Some(expected_sha256) = parse_sha256sums(&sums_text, asset_name) {
            if expected_sha256 != actual_sha256 {
                let _ = fs::remove_file(&staged_tmp);
                return Err(format!(
                    "SHA-256 verification failed (expected {expected_sha256}, got {actual_sha256}). Update aborted."
                ));
            }
            checksum_verified = true;
        }
    }

    emit_progress(
        app,
        "installing",
        downloaded,
        total_bytes,
        "Replacing AppImage atomically...",
    );

    if let Err(e) = replace_file_atomically(&staged_tmp, &target_path) {
        let _ = fs::remove_file(&staged_tmp);
        return Err(e);
    }

    emit_progress(
        app,
        "ready",
        downloaded,
        total_bytes,
        format!("Updated to {}. Restart to launch the new version.", info.latest_version),
    );

    Ok(UpdateInstallResult {
        installed_version: info.latest_version.clone(),
        appimage_path: target_str,
        sha256: actual_sha256,
        checksum_verified,
    })
}

/// Spawns the updated AppImage (or current executable) detached and exits the current instance.
pub fn relaunch_current_app(app: &AppHandle) -> Result<(), String> {
    let target = std::env::var("APPIMAGE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "Could not locate executable to relaunch.".to_string())?;

    std::process::Command::new(&target)
        .spawn()
        .map_err(|e| format!("Failed to relaunch {}: {e}", target.display()))?;

    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn compares_semver_tags_accurately() {
        assert!(is_newer_version("v0.1.0", "v0.1.19"));
        assert!(is_newer_version("v0.1.19", "v0.1.20"));
        assert!(is_newer_version("v0.1.99", "v0.2.0"));
        assert!(is_newer_version("v0.1.0-dev.5", "v0.1.0"));
        assert!(!is_newer_version("v0.1.19", "v0.1.19"));
        assert!(!is_newer_version("v0.2.0", "v0.1.99"));
        assert!(!is_newer_version("v0.1.0", "v0.1.0-dev.5"));
    }

    #[test]
    fn parses_sha256sums_with_github_dot_normalization() {
        let sums = "3a3fc5b5148e8c8e4be7f2cf1cb27363cfb30b5fd841a21f9b8bebffddcaa130  Hand Compiled_0.1.0_amd64.AppImage\n";
        assert_eq!(
            parse_sha256sums(sums, "Hand.Compiled_0.1.0_amd64.AppImage").as_deref(),
            Some("3a3fc5b5148e8c8e4be7f2cf1cb27363cfb30b5fd841a21f9b8bebffddcaa130")
        );
        assert_eq!(
            parse_sha256sums(sums, "Hand Compiled_0.1.0_amd64.AppImage").as_deref(),
            Some("3a3fc5b5148e8c8e4be7f2cf1cb27363cfb30b5fd841a21f9b8bebffddcaa130")
        );
    }

    #[test]
    fn selects_linux_appimage_and_checksum_assets() {
        let assets = vec![
            GithubReleaseAsset {
                name: "SHA256SUMS.txt".to_string(),
                browser_download_url: "https://example/SHA256SUMS.txt".to_string(),
                size: 101,
            },
            GithubReleaseAsset {
                name: "Hand.Compiled_0.1.0_amd64.AppImage".to_string(),
                browser_download_url: "https://example/app.AppImage".to_string(),
                size: 84_000_000,
            },
        ];
        let (app, sums) = select_release_assets(&assets);
        assert_eq!(app.unwrap().name, "Hand.Compiled_0.1.0_amd64.AppImage");
        assert_eq!(sums.unwrap().name, "SHA256SUMS.txt");
    }

    #[test]
    fn replaces_target_appimage_atomically_with_exec_permissions() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("HandCompiled.AppImage");
        let staged = dir.path().join(".HandCompiled.AppImage.update.tmp");
        fs::write(&target, b"old-binary").unwrap();
        fs::write(&staged, b"new-binary-v2").unwrap();

        replace_file_atomically(&staged, &target).unwrap();
        assert!(!staged.exists());
        assert_eq!(fs::read(&target).unwrap(), b"new-binary-v2");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0);
        }
    }
}
