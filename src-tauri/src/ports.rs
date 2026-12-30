use chrono::Utc;
use regex::RegexBuilder;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::process::Command;
use uuid::Uuid;

use crate::catalog::{
    load_cached_or_fallback_dependencies, load_cached_or_fallback_ports, GamePortRecipe,
    PortInstallSpec, PortInstallStrategy,
};
use crate::config::{default_data_dir, LauncherConfig};
use crate::deps::build_auto_install_prelude;
use crate::distro::SystemEnvironment;
use crate::installer::extract_github_slug;
use crate::manifest::{
    is_elf_binary, load_library, save_library, upsert_manifest_in_vec, RecompManifest, RecompMode,
    StandaloneConfig, UpdateSpec, UpdateStrategy,
};
use crate::runner::{
    build_execution_plan, JobFinishedEvent, JobLogEvent, JobStartedEvent, EVENT_JOB_FINISHED,
    EVENT_JOB_LOG, EVENT_JOB_STARTED, EVENT_LIBRARY_UPDATED,
};

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

fn pick_preferred_release<'a>(
    releases: &'a [GithubRelease],
    pattern: &str,
) -> Result<&'a GithubRelease, String> {
    let candidates: Vec<&GithubRelease> = releases
        .iter()
        .filter(|r| !r.draft)
        .filter(|r| {
            let pairs: Vec<(String, String)> = r
                .assets
                .iter()
                .map(|a| (a.name.clone(), a.browser_download_url.clone()))
                .collect();
            select_matching_asset(&pairs, pattern).is_ok()
        })
        .collect();

    if let Some(stable) = candidates.iter().find(|r| !r.prerelease) {
        return Ok(*stable);
    }
    if let Some(versioned) = candidates
        .iter()
        .find(|r| !r.tag_name.eq_ignore_ascii_case("nightly"))
    {
        return Ok(*versioned);
    }
    candidates
        .first()
        .copied()
        .ok_or_else(|| format!("No GitHub release contained an asset matching '{pattern}'."))
}

fn parse_release_tags_from_html(html: &str, slug: &str) -> Vec<String> {
    let prefix = format!("/{slug}/releases/tag/");
    let mut tags = Vec::new();
    let mut rest = html;
    while let Some(idx) = rest.find(&prefix) {
        let after = &rest[idx + prefix.len()..];
        let end = after
            .find(|c: char| matches!(c, '"' | '\'' | '?' | '#' | '<' | '>' | ' '))
            .unwrap_or(after.len());
        let tag = &after[..end];
        if !tag.is_empty() && !tags.iter().any(|t: &String| t == tag) {
            tags.push(tag.to_string());
        }
        rest = &after[end..];
    }
    tags
}

fn parse_release_assets_from_html(html: &str, slug: &str, tag: &str) -> Vec<GithubAsset> {
    let prefix = format!("/{slug}/releases/download/{tag}/");
    let mut assets = Vec::new();
    let mut rest = html;
    while let Some(idx) = rest.find(&prefix) {
        let after = &rest[idx + prefix.len()..];
        let end = after
            .find(|c: char| matches!(c, '"' | '\'' | '?' | '#' | '<' | '>' | ' '))
            .unwrap_or(after.len());
        let name = &after[..end];
        if !name.is_empty() && !assets.iter().any(|a: &GithubAsset| a.name == name) {
            assets.push(GithubAsset {
                name: name.to_string(),
                browser_download_url: format!("https://github.com{prefix}{name}"),
                size: 0,
            });
        }
        rest = &after[end..];
    }
    assets
}

async fn fetch_preferred_release_via_html(
    client: &reqwest::Client,
    slug: &str,
    pattern: &str,
) -> Result<GithubRelease, String> {
    let html = client
        .get(format!("https://github.com/{slug}/releases"))
        .send()
        .await
        .map_err(|e| format!("GitHub HTML releases fallback failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub HTML releases fallback error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read GitHub releases HTML: {e}"))?;

    let tags = parse_release_tags_from_html(&html, slug);
    let mut releases = Vec::new();
    for tag in tags.into_iter().take(10) {
        let assets_resp = client
            .get(format!(
                "https://github.com/{slug}/releases/expanded_assets/{tag}"
            ))
            .send()
            .await;
        let Ok(resp) = assets_resp else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(assets_html) = resp.text().await else {
            continue;
        };
        let assets = parse_release_assets_from_html(&assets_html, slug, &tag);
        if !assets.is_empty() {
            releases.push(GithubRelease {
                tag_name: tag,
                draft: false,
                prerelease: false,
                assets,
            });
        }
    }

    let chosen_tag = pick_preferred_release(&releases, pattern)?.tag_name.clone();
    releases
        .into_iter()
        .find(|r| r.tag_name == chosen_tag)
        .ok_or_else(|| format!("No GitHub release contained an asset matching '{pattern}'."))
}

async fn fetch_preferred_release(
    client: &reqwest::Client,
    slug: &str,
    pattern: &str,
) -> Result<GithubRelease, String> {
    let latest_resp = client
        .get(format!("https://api.github.com/repos/{slug}/releases/latest"))
        .send()
        .await
        .map_err(|e| format!("GitHub API request failed: {e}"))?;

    if latest_resp.status().is_success() {
        let release: GithubRelease = latest_resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse GitHub release JSON: {e}"))?;
        let pairs: Vec<(String, String)> = release
            .assets
            .iter()
            .map(|a| (a.name.clone(), a.browser_download_url.clone()))
            .collect();
        if select_matching_asset(&pairs, pattern).is_ok() {
            return Ok(release);
        }
    } else if matches!(
        latest_resp.status(),
        reqwest::StatusCode::FORBIDDEN | reqwest::StatusCode::TOO_MANY_REQUESTS
    ) {
        return fetch_preferred_release_via_html(client, slug, pattern).await;
    } else if latest_resp.status() != reqwest::StatusCode::NOT_FOUND {
        return Err(format!("GitHub API error: {}", latest_resp.status()));
    }

    let list_resp = client
        .get(format!(
            "https://api.github.com/repos/{slug}/releases?per_page=10"
        ))
        .send()
        .await
        .map_err(|e| format!("GitHub API releases fallback failed: {e}"))?;

    if matches!(
        list_resp.status(),
        reqwest::StatusCode::FORBIDDEN | reqwest::StatusCode::TOO_MANY_REQUESTS
    ) {
        return fetch_preferred_release_via_html(client, slug, pattern).await;
    }

    let releases: Vec<GithubRelease> = list_resp
        .error_for_status()
        .map_err(|e| format!("GitHub API releases fallback error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub releases JSON: {e}"))?;

    let chosen_tag = pick_preferred_release(&releases, pattern)?.tag_name.clone();
    releases
        .into_iter()
        .find(|r| r.tag_name == chosen_tag)
        .ok_or_else(|| format!("No GitHub release contained an asset matching '{pattern}'."))
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn port_install_dir(recipe_id: &str) -> PathBuf {
    default_data_dir().join("recomps").join(recipe_id)
}

/// Selects the matching release asset from a GitHub Release using a case-insensitive regex.
fn locate_windows_exe(dir: &Path, hint: Option<&str>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    collect_files_recursive(dir, 5, &mut candidates);

    let exes: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|p| {
            let ext_ok = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            if !ext_ok {
                return false;
            }
            let lower = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_lowercase();
            !lower.contains("unins")
                && !lower.contains("vcredist")
                && !lower.contains("dxsetup")
                && !lower.contains("crashpad")
                && !lower.contains("setup")
        })
        .collect();

    if let Some(h) = hint {
        let h_low = h.to_lowercase();
        if let Some(exact) = exes.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_lowercase() == h_low)
        }) {
            return Some(exact.clone());
        }
        if let Some(partial) = exes.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_lowercase().contains(&h_low))
        }) {
            return Some(partial.clone());
        }
    }

    exes.into_iter().next()
}

fn build_proton_wrapper_script(install_dir: &Path, exe_path: &Path, extra_args: &[String]) -> String {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let exe_dir = exe_path.parent().unwrap_or(install_dir);
    let prefix_dir = install_dir.join(".proton-prefix");
    let args_part = extra_args
        .iter()
        .map(|a| quote(a))
        .collect::<Vec<_>>()
        .join(" ");
    let exec_tail = if args_part.is_empty() {
        format!("{} \"$@\"", quote(&exe_path.to_string_lossy()))
    } else {
        format!("{} {} \"$@\"", quote(&exe_path.to_string_lossy()), args_part)
    };

    format!(
        "#!/usr/bin/env bash\n\
set -euo pipefail\n\
EXE_DIR={exe_dir}\n\
PREFIX_DIR={prefix_dir}\n\
mkdir -p \"$PREFIX_DIR\"\n\
cd \"$EXE_DIR\"\n\
\n\
# Prefer umu-run when installed (handles Steam Runtime + GE-Proton cleanly)\n\
if command -v umu-run >/dev/null 2>&1; then\n\
  export WINEPREFIX=\"$PREFIX_DIR\"\n\
  exec umu-run {exec_tail}\n\
fi\n\
\n\
# Otherwise detect the newest GE-Proton or official Steam Proton installation\n\
STEAM_ROOT=\"\"\n\
for cand in \"$HOME/.steam/steam\" \"$HOME/.local/share/Steam\"; do\n\
  if [ -d \"$cand\" ]; then STEAM_ROOT=\"$cand\"; break; fi\n\
done\n\
\n\
PROTON_BIN=\"\"\n\
for compat_dir in \\\n\
  \"$HOME/.steam/steam/compatibilitytools.d\" \\\n\
  \"$HOME/.local/share/Steam/compatibilitytools.d\" \\\n\
  \"$STEAM_ROOT/steamapps/common\"; do\n\
  [ -d \"$compat_dir\" ] || continue\n\
  for p in $(ls -1d \"$compat_dir\"/*Proton* \"$compat_dir\"/GE-Proton* 2>/dev/null | sort -Vr); do\n\
    if [ -x \"$p/proton\" ]; then PROTON_BIN=\"$p/proton\"; break 2; fi\n\
  done\n\
done\n\
\n\
if [ -z \"$PROTON_BIN\" ]; then\n\
  echo \"ERROR: No Proton or umu-run installation found. Install Proton in Steam or GE-Proton via ProtonUp-Qt.\" >&2\n\
  exit 1\n\
fi\n\
\n\
export STEAM_COMPAT_DATA_PATH=\"$PREFIX_DIR\"\n\
export STEAM_COMPAT_CLIENT_INSTALL_PATH=\"${{STEAM_ROOT:-$HOME/.steam/steam}}\"\n\
exec \"$PROTON_BIN\" run {exec_tail}\n",
        exe_dir = quote(&exe_dir.to_string_lossy()),
        prefix_dir = quote(&prefix_dir.to_string_lossy()),
        exec_tail = exec_tail,
    )
}

pub fn select_matching_asset<'a>(
    assets: &'a [(String, String)],
    pattern: &str,
) -> Result<(&'a str, &'a str), String> {
    let re = RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .map_err(|e| format!("Invalid asset_pattern regex '{pattern}': {e}"))?;

    assets
        .iter()
        .find(|(name, _)| re.is_match(name))
        .map(|(name, url)| (name.as_str(), url.as_str()))
        .ok_or_else(|| {
            let available: Vec<&str> = assets.iter().map(|(n, _)| n.as_str()).collect();
            format!(
                "No Linux release asset matched pattern '{pattern}'. Available assets: {}",
                available.join(", ")
            )
        })
}

/// Recursively locate the installed playable binary inside `root_dir`:
/// 1. Exact/case-insensitive filename match for `binary_hint`
/// 2. Any `.appimage` file
/// 3. Any Linux ELF executable (`\x7fELF`)
pub fn locate_port_binary(root_dir: &Path, binary_hint: Option<&str>) -> Option<PathBuf> {
    let mut files = Vec::new();
    collect_files_recursive(root_dir, 4, &mut files);

    if let Some(hint) = binary_hint.filter(|h| !h.trim().is_empty()) {
        if let Some(found) = files.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case(hint))
                .unwrap_or(false)
        }) {
            return Some(found.clone());
        }
    }

    if let Some(appimage) = files.iter().find(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("appimage"))
            .unwrap_or(false)
    }) {
        return Some(appimage.clone());
    }

    files.into_iter().find(|p| {
        let is_so = p
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.contains(".so"))
            .unwrap_or(false);
        !is_so && is_elf_binary(p)
    })
}

fn find_flatpak_bundle(root_dir: &Path) -> Option<PathBuf> {
    let mut files = Vec::new();
    collect_files_recursive(root_dir, 4, &mut files);
    files.into_iter().find(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("flatpak"))
            .unwrap_or(false)
    })
}

fn collect_files_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            out.push(path);
        } else if path.is_dir() && depth > 0 {
            collect_files_recursive(&path, depth - 1, out);
        }
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o755);
        let _ = fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn emit_log(app: &AppHandle, job_id: &str, stream: &str, line: impl Into<String>) {
    let raw = line.into();
    let safe_line = if stream == "stdout" || stream == "stderr" {
        crate::storage::sanitize_log_line_for_pr(&raw, None)
    } else {
        raw
    };
    let _ = app.emit(
        EVENT_JOB_LOG,
        JobLogEvent {
            job_id: job_id.to_string(),
            stream: stream.to_string(),
            line: safe_line,
            timestamp: Utc::now().to_rfc3339(),
        },
    );
}

fn default_update_from_install(install: &PortInstallSpec, repo_url: &str) -> UpdateSpec {
    let strategy = match install.strategy {
        PortInstallStrategy::GithubRelease | PortInstallStrategy::WindowsProton => {
            UpdateStrategy::GithubRelease
        }
        PortInstallStrategy::GithubReleaseFlatpak => UpdateStrategy::GithubReleaseFlatpak,
        PortInstallStrategy::BuildRecipe => UpdateStrategy::BuildRecipe,
    };
    let preserve_files = match strategy {
        UpdateStrategy::GithubReleaseFlatpak => vec!["recomplauncher.json".to_string()],
        _ => vec![
            ".proton-prefix/".to_string(),
            "saves/".to_string(),
            "*.ini".to_string(),
            "*.cfg".to_string(),
            "*.toml".to_string(),
            "*.json".to_string(),
            "mods/".to_string(),
            "textures/".to_string(),
        ],
    };
    UpdateSpec {
        strategy,
        repo_url: Some(repo_url.to_string()),
        asset_pattern: install.asset_pattern.clone(),
        binary_hint: install.binary_hint.clone(),
        flatpak_app_id: install.flatpak_app_id.clone(),
        build_steps: install.build_steps.clone(),
        command: None,
        args_template: vec![],
        working_dir: None,
        replace_in_place: true,
        preserve_files,
    }
}

fn write_port_manifest(
    recipe: &GamePortRecipe,
    install_dir: &Path,
    version: &str,
    binary_path: String,
    launch_args: Vec<String>,
) -> Result<RecompManifest, String> {
    let rel_or_abs_bin = Path::new(&binary_path)
        .strip_prefix(install_dir)
        .map(|rel| format!("./{}", rel.to_string_lossy()))
        .unwrap_or(binary_path);

    let mut manifest = RecompManifest {
        schema_version: 1,
        id: recipe.id.clone(),
        name: recipe.name.clone(),
        game_title: Some(recipe.game_title.clone()),
        platform: recipe.platform.clone(),
        version: version.trim_start_matches('v').to_string(),
        description: recipe.description.clone(),
        author: recipe.author.clone(),
        repo_url: Some(recipe.repo_url.clone()),
        cover_art: recipe.cover_art.clone(),
        hero_art: None,
        logo_art: None,
        icon: None,
        mode: RecompMode::Standalone,
        requires_mmap_min_addr_zero: recipe.requires_mmap_min_addr_zero,
        tags: recipe.tags.clone(),
        artwork_source: None,
        update: recipe
            .update
            .clone()
            .or_else(|| Some(default_update_from_install(&recipe.install, &recipe.repo_url))),
        dependencies: recipe.dependencies.clone(),
        standalone: Some(StandaloneConfig {
            binary_path: rel_or_abs_bin,
            working_dir: Some(".".to_string()),
            launch_args,
            env: HashMap::new(),
            build_command: None,
            build_args: vec![],
        }),
        recompiler: None,
        manifest_path: None,
    };

    let manifest_file = install_dir.join("recomplauncher.json");
    let json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed to serialize port manifest: {e}"))?;
    fs::write(&manifest_file, json)
        .map_err(|e| format!("Failed to write {}: {e}", manifest_file.display()))?;

    manifest.manifest_path = Some(manifest_file.to_string_lossy().to_string());
    manifest.resolve_relative_paths(install_dir);
    Ok(manifest)
}

async fn extract_archive(archive: &Path, dest_dir: &Path) -> Result<(), String> {
    let name_lower = archive
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    if name_lower.ends_with(".zip") {
        // Try `unzip`, fall back to `bsdtar` (always present on Arch/CachyOS/SteamOS)
        let mut unzip_cmd = Command::new("unzip");
        crate::distro::sanitize_tokio_command(&mut unzip_cmd);
        let unzip_res = unzip_cmd
            .args([
                "-o",
                archive.to_string_lossy().as_ref(),
                "-d",
                dest_dir.to_string_lossy().as_ref(),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .await;

        match unzip_res {
            Ok(out) if out.status.success() => return Ok(()),
            _ => {
                let mut bsdtar_cmd = Command::new("bsdtar");
                crate::distro::sanitize_tokio_command(&mut bsdtar_cmd);
                let bsdtar = bsdtar_cmd
                    .args([
                        "-xf",
                        archive.to_string_lossy().as_ref(),
                        "-C",
                        dest_dir.to_string_lossy().as_ref(),
                    ])
                    .output()
                    .await
                    .map_err(|e| format!("Failed to extract zip (neither unzip nor bsdtar worked): {e}"))?;
                if !bsdtar.status.success() {
                    return Err(format!(
                        "Archive extraction failed: {}",
                        String::from_utf8_lossy(&bsdtar.stderr)
                    ));
                }
                return Ok(());
            }
        }
    }

    if name_lower.ends_with(".tar.gz")
        || name_lower.ends_with(".tgz")
        || name_lower.ends_with(".tar.xz")
        || name_lower.ends_with(".tar.zst")
    {
        let mut tar_cmd = Command::new("tar");
        crate::distro::sanitize_tokio_command(&mut tar_cmd);
        let out = tar_cmd
            .args([
                "-xf",
                archive.to_string_lossy().as_ref(),
                "-C",
                dest_dir.to_string_lossy().as_ref(),
            ])
            .output()
            .await
            .map_err(|e| format!("Failed to run tar: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "tar extraction failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        return Ok(());
    }

    // Raw executable / AppImage
    make_executable(archive);
    Ok(())
}

/// Installs a playable game port recipe asynchronously (GitHub Release, Flatpak release,
/// or multi-step build recipe), copies optional user ROM/assets, writes `recomplauncher.json`,
/// and adds the game directly to the Library.
fn transfer_asset_file(src: &Path, dest: &Path, move_file: bool) -> Result<(), std::io::Error> {
    if let (Ok(sc), Ok(dc)) = (fs::canonicalize(src), fs::canonicalize(dest)) {
        if sc == dc {
            return Ok(());
        }
    }
    if move_file {
        match fs::rename(src, dest) {
            Ok(()) => return Ok(()),
            Err(_) => {
                // Cross-device fallback (e.g. SD card -> internal SSD)
                fs::copy(src, dest)?;
                fs::remove_file(src)?;
                return Ok(());
            }
        }
    }
    fs::copy(src, dest)?;
    Ok(())
}

fn should_skip_port_asset_copy(platform: &str, path: &Path, self_unpacks: bool) -> bool {
    if self_unpacks {
        return true;
    }
    platform.eq_ignore_ascii_case("Switch")
        && crate::nsp::is_nsp_path(&path.to_string_lossy())
}

/// Resolves optional headless prepare CLI arguments for ports that expose
/// `recomplauncher.json`-style flags (e.g. Savage Wind `--prepare --game {game}` or
/// TotK Recomp `--launcher-prepare --base={file:base_game} ...`).
/// Returns `None` if a required placeholder (`{game}` or `{file:<id>}`) has no value,
/// allowing the port to fall back cleanly to its interactive first-run wizard.
fn resolve_prepare_args(
    template: &[String],
    game_dir: Option<&str>,
    user_files: &HashMap<String, String>,
) -> Option<Vec<String>> {
    if template.is_empty() {
        return None;
    }
    let mut resolved = Vec::with_capacity(template.len());
    for raw in template {
        if raw.starts_with("{opt:") && raw.ends_with('}') {
            let inner = &raw[5..raw.len() - 1];
            let mut parts = inner.splitn(2, ':');
            let key = parts.next().unwrap_or("");
            let prefix = parts.next().unwrap_or("");
            if let Some(val) = user_files
                .get(key)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                let expanded = shellexpand::tilde(val).into_owned();
                resolved.push(format!("{prefix}{expanded}"));
            }
            continue;
        }

        let mut arg = raw.clone();
        if arg.contains("{game}") {
            let dir = game_dir.map(str::trim).filter(|s| !s.is_empty())?;
            arg = arg.replace("{game}", dir);
        }

        while let Some(start) = arg.find("{file:") {
            let after = &arg[start + 6..];
            let end_rel = after.find('}')?;
            let key = &after[..end_rel];
            let val = user_files
                .get(key)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())?;
            let expanded = shellexpand::tilde(val).into_owned();
            arg.replace_range(start..start + 6 + end_rel + 1, &expanded);
        }

        resolved.push(arg);
    }
    Some(resolved)
}

fn colocate_assets_beside_exe(
    install_dir: &Path,
    exe_dir: &Path,
    copied_rel_paths: &[PathBuf],
) -> Vec<PathBuf> {
    let mut moved = Vec::new();
    let same_dir = match (fs::canonicalize(install_dir), fs::canonicalize(exe_dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => install_dir == exe_dir,
    };
    if same_dir {
        return moved;
    }
    for rel in copied_rel_paths {
        let src = install_dir.join(rel);
        let dest = exe_dir.join(rel);
        if !src.is_file() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            if fs::create_dir_all(parent).is_err() {
                continue;
            }
        }
        if transfer_asset_file(&src, &dest, true).is_ok() {
            moved.push(dest);
        }
    }
    moved
}

pub async fn install_game_port(
    app: AppHandle,
    recipe: GamePortRecipe,
    user_asset_path: Option<String>,
    user_files: HashMap<String, String>,
    move_files: bool,
    env_info: SystemEnvironment,
    cfg: LauncherConfig,
) -> Result<String, String> {
    let job_id = Uuid::new_v4().to_string();
    let title = format!("Install Port: {}", recipe.name);
    let preview = format!("{} ({:?})", recipe.repo_url, recipe.install.strategy);

    let _ = app.emit(
        EVENT_JOB_STARTED,
        JobStartedEvent {
            job_id: job_id.clone(),
            manifest_id: recipe.id.clone(),
            title,
            command_preview: preview,
            via_distrobox: recipe.install.strategy == PortInstallStrategy::BuildRecipe
                && (env_info.is_immutable || cfg.force_distrobox),
            container: if recipe.install.strategy == PortInstallStrategy::BuildRecipe
                && (env_info.is_immutable || cfg.force_distrobox)
            {
                Some(cfg.distrobox_container.clone())
            } else {
                None
            },
            started_at: Utc::now().to_rfc3339(),
        },
    );

    let jid = job_id.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        let outcome = run_port_install_pipeline(
            &app,
            &jid,
            &recipe,
            user_asset_path.as_deref(),
            &user_files,
            move_files,
            &env_info,
            &cfg,
        )
        .await;

        match outcome {
            Ok((registered, binary_path)) => {
                let mut library = load_library(&cfg.library_dirs);
                upsert_manifest_in_vec(&mut library, registered.clone());
                let _ = save_library(&library);
                let _ = app.emit(EVENT_LIBRARY_UPDATED, &library);

                emit_log(
                    &app,
                    &jid,
                    "system",
                    format!(
                        "Installed '{}' and registered in Library (ready to launch or add to Steam).",
                        registered.name
                    ),
                );
                let _ = app.emit(
                    EVENT_JOB_FINISHED,
                    JobFinishedEvent {
                        job_id: jid,
                        manifest_id: recipe.id,
                        exit_code: Some(0),
                        success: true,
                        cancelled: false,
                        duration_ms: started.elapsed().as_millis() as u64,
                        output_binary: Some(binary_path),
                        registered_manifest: Some(registered),
                    },
                );
            }
            Err(err_msg) => {
                emit_log(&app, &jid, "stderr", err_msg);
                let _ = app.emit(
                    EVENT_JOB_FINISHED,
                    JobFinishedEvent {
                        job_id: jid,
                        manifest_id: recipe.id,
                        exit_code: Some(1),
                        success: false,
                        cancelled: false,
                        duration_ms: started.elapsed().as_millis() as u64,
                        output_binary: None,
                        registered_manifest: None,
                    },
                );
            }
        }
    });

    Ok(job_id)
}

async fn run_port_install_pipeline(
    app: &AppHandle,
    job_id: &str,
    recipe: &GamePortRecipe,
    user_asset_path: Option<&str>,
    user_files: &HashMap<String, String>,
    move_files: bool,
    env_info: &SystemEnvironment,
    cfg: &LauncherConfig,
) -> Result<(RecompManifest, String), String> {
    let install_dir = port_install_dir(&recipe.id);
    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Failed to create {}: {e}", install_dir.display()))?;

    let mut copied_rel_paths: Vec<PathBuf> = Vec::new();
    let verb = if move_files { "Moving" } else { "Copying" };

    // Copy or move any provided required_files with file kind (except key files) into install_dir for prebuilt releases
    if recipe.install.strategy != PortInstallStrategy::BuildRecipe {
        let mut copied_any = false;
        for rf in &recipe.required_files {
            if let Some(raw_path) = user_files.get(&rf.id).filter(|s| !s.trim().is_empty()) {
                let expanded = shellexpand::tilde(raw_path).into_owned();
                let src = Path::new(&expanded);
                if src.is_file() {
                    if should_skip_port_asset_copy(&recipe.platform, src, recipe.install.self_unpacks)
                    {
                        emit_log(
                            app,
                            job_id,
                            "stdout",
                            format!(
                                "Skipping raw file copy for {} (handled directly from source to save disk space).",
                                rf.label
                            ),
                        );
                        continue;
                    }
                    let dest_name = rf
                        .target_filename
                        .clone()
                        .or_else(|| {
                            src.file_name()
                                .and_then(|n| n.to_str())
                                .map(|s| s.to_string())
                        })
                        .unwrap_or_else(|| rf.id.clone());
                    let dest = install_dir.join(&dest_name);
                    if let Some(parent) = dest.parent() {
                        fs::create_dir_all(parent).map_err(|e| {
                            format!("Failed to create asset dir {}: {e}", parent.display())
                        })?;
                    }
                    emit_log(
                        app,
                        job_id,
                        "stdout",
                        format!("{verb} {} -> {}", rf.label, dest.display()),
                    );
                    transfer_asset_file(src, &dest, move_files)
                        .map_err(|e| format!("Failed to transfer '{}': {e}", rf.label))?;
                    copied_rel_paths.push(PathBuf::from(&dest_name));
                    copied_any = true;
                }
            }
        }

        // Backwards-compatible fallback for single user_asset_path
        if !copied_any {
            if let Some(asset_raw) = user_asset_path.filter(|s| !s.trim().is_empty()) {
                let expanded = shellexpand::tilde(asset_raw).into_owned();
                let src = Path::new(&expanded);
                if src.is_file() {
                    if should_skip_port_asset_copy(&recipe.platform, src, recipe.install.self_unpacks)
                    {
                        emit_log(
                            app,
                            job_id,
                            "stdout",
                            "Skipping raw file copy (handled directly from source to save disk space).",
                        );
                    } else {
                        let dest_name = recipe
                            .asset_prompt
                            .as_ref()
                            .and_then(|p| p.target_filename.clone())
                            .or_else(|| {
                                src.file_name()
                                    .and_then(|n| n.to_str())
                                    .map(|s| s.to_string())
                            })
                            .unwrap_or_else(|| "game_rom".to_string());
                        let dest = install_dir.join(&dest_name);
                        if let Some(parent) = dest.parent() {
                            fs::create_dir_all(parent).map_err(|e| {
                                format!("Failed to create asset dir {}: {e}", parent.display())
                            })?;
                        }
                        emit_log(
                            app,
                            job_id,
                            "stdout",
                            format!("{verb} user asset '{}' -> {}", src.display(), dest.display()),
                        );
                        transfer_asset_file(src, &dest, move_files)
                            .map_err(|e| format!("Failed to transfer user asset: {e}"))?;
                        copied_rel_paths.push(PathBuf::from(&dest_name));
                    }
                }
            }
        }
    }

    match recipe.install.strategy {
        PortInstallStrategy::GithubRelease
        | PortInstallStrategy::GithubReleaseFlatpak
        | PortInstallStrategy::WindowsProton => {
            let slug = extract_github_slug(&recipe.repo_url)
                .ok_or_else(|| format!("Unsupported repo_url '{}'", recipe.repo_url))?;
            let pattern = recipe
                .install
                .asset_pattern
                .as_deref()
                .ok_or_else(|| "Missing asset_pattern in port recipe".to_string())?;

            emit_log(
                app,
                job_id,
                "stdout",
                format!("Querying latest GitHub Release for {slug}..."),
            );

            let client = reqwest::Client::builder()
                .user_agent("Hand-Compiled/0.1")
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))?;

            let release = fetch_preferred_release(&client, &slug, pattern).await?;

            let asset_pairs: Vec<(String, String)> = release
                .assets
                .iter()
                .map(|a| (a.name.clone(), a.browser_download_url.clone()))
                .collect();

            let (asset_name, download_url) = select_matching_asset(&asset_pairs, pattern)?;
            let asset_size = release
                .assets
                .iter()
                .find(|a| a.name == asset_name)
                .map(|a| a.size)
                .unwrap_or(0);

            emit_log(
                app,
                job_id,
                "stdout",
                format!(
                    "Downloading {} ({:.1} MB) [release {}]...",
                    asset_name,
                    asset_size as f64 / (1024.0 * 1024.0),
                    release.tag_name
                ),
            );

            let bytes = client
                .get(download_url)
                .send()
                .await
                .map_err(|e| format!("Download failed: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Download HTTP error: {e}"))?
                .bytes()
                .await
                .map_err(|e| format!("Failed reading download stream: {e}"))?;

            let downloaded_path = install_dir.join(asset_name);
            fs::write(&downloaded_path, &bytes)
                .map_err(|e| format!("Failed to write {}: {e}", downloaded_path.display()))?;

            emit_log(app, job_id, "stdout", format!("Extracting {asset_name}..."));
            extract_archive(&downloaded_path, &install_dir).await?;

            if recipe.install.strategy == PortInstallStrategy::GithubReleaseFlatpak {
                let app_id = recipe
                    .install
                    .flatpak_app_id
                    .as_deref()
                    .ok_or_else(|| "Missing flatpak_app_id in recipe".to_string())?;
                let bundle = find_flatpak_bundle(&install_dir)
                    .ok_or_else(|| "No .flatpak bundle found inside release archive".to_string())?;
                emit_log(
                    app,
                    job_id,
                    "stdout",
                    format!("Installing user Flatpak bundle {}...", bundle.display()),
                );
                let mut flatpak_cmd = Command::new("flatpak");
                crate::distro::sanitize_tokio_command(&mut flatpak_cmd);
                let out = flatpak_cmd
                    .args([
                        "install",
                        "--user",
                        "-y",
                        "--reinstall",
                        bundle.to_string_lossy().as_ref(),
                    ])
                    .output()
                    .await
                    .map_err(|e| format!("Failed to run flatpak install: {e}"))?;
                if !out.status.success() {
                    return Err(format!(
                        "flatpak install failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    ));
                }
                let mut launch_args = vec!["run".to_string(), app_id.to_string()];
                launch_args.extend(recipe.install.launch_args.clone());
                let manifest = write_port_manifest(
                    recipe,
                    &install_dir,
                    &release.tag_name,
                    "flatpak".to_string(),
                    launch_args,
                )?;
                Ok((manifest, format!("flatpak run {app_id}")))
            } else if recipe.install.strategy == PortInstallStrategy::WindowsProton {
                let exe = locate_windows_exe(&install_dir, recipe.install.binary_hint.as_deref())
                    .ok_or_else(|| {
                        format!(
                            "Could not locate a Windows .exe inside {}",
                            install_dir.display()
                        )
                    })?;
                if let Some(exe_dir) = exe.parent() {
                    for moved_path in
                        colocate_assets_beside_exe(&install_dir, exe_dir, &copied_rel_paths)
                    {
                        emit_log(
                            app,
                            job_id,
                            "stdout",
                            format!("Placed asset beside executable: {}", moved_path.display()),
                        );
                    }
                }
                let wrapper_path = install_dir.join("launch-proton.sh");
                let wrapper_script =
                    build_proton_wrapper_script(&install_dir, &exe, &recipe.install.launch_args);
                fs::write(&wrapper_path, wrapper_script)
                    .map_err(|e| format!("Failed to write Proton wrapper: {e}"))?;
                make_executable(&wrapper_path);
                let wrapper_str = wrapper_path.to_string_lossy().to_string();
                emit_log(
                    app,
                    job_id,
                    "stdout",
                    format!(
                        "Configured Proton wrapper: {wrapper_str} -> {}",
                        exe.display()
                    ),
                );
                let manifest = write_port_manifest(
                    recipe,
                    &install_dir,
                    &release.tag_name,
                    wrapper_str.clone(),
                    Vec::new(),
                )?;
                Ok((manifest, wrapper_str))
            } else {
                let bin = locate_port_binary(&install_dir, recipe.install.binary_hint.as_deref())
                    .ok_or_else(|| {
                        format!(
                            "Could not locate a Linux executable inside {}",
                            install_dir.display()
                        )
                    })?;
                if let Some(bin_dir) = bin.parent() {
                    for moved_path in
                        colocate_assets_beside_exe(&install_dir, bin_dir, &copied_rel_paths)
                    {
                        emit_log(
                            app,
                            job_id,
                            "stdout",
                            format!("Placed asset beside executable: {}", moved_path.display()),
                        );
                    }
                }
                make_executable(&bin);
                let bin_str = bin.to_string_lossy().to_string();
                emit_log(app, job_id, "stdout", format!("Detected executable: {bin_str}"));

                // If a Switch github_release port (e.g. Savage Wind) was given a .nsp instead of
                // an extracted exefs/ + romfs/ folder, extract it via hactool automatically.
                let nsp_dump_key =
                    if !recipe.install.self_unpacks && recipe.platform.eq_ignore_ascii_case("Switch")
                    {
                        recipe
                            .required_files
                            .iter()
                            .find(|rf| {
                                rf.kind == "directory"
                                    && rf.default_dir == "$ROMS/switch"
                                    && user_files
                                        .get(&rf.id)
                                        .is_some_and(|p| crate::nsp::is_nsp_path(p))
                            })
                            .map(|rf| rf.id.clone())
                    } else {
                        None
                    };

                let mut prepared_game_dir: Option<String> = None;

                if let Some(ref dump_id) = nsp_dump_key {
                    let base_nsp = user_files.get(dump_id).cloned().unwrap_or_default();
                    let update_nsp = user_files
                        .get("update_nsp")
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty());
                    let prod_keys = user_files
                        .get("prod_keys")
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .or_else(|| crate::nsp::detect_switch_prod_keys(&cfg.user_data_root))
                        .ok_or_else(|| {
                            "Switch .nsp extraction requires prod.keys. Place prod.keys in ~/HandCompiled/keys/prod.keys or select it in the form."
                                .to_string()
                        })?;

                    let extracted_dir = default_data_dir().join("extracted").join(&recipe.id);
                    let mut extract_lines = vec!["set -e".to_string()];
                    let dep_registry = load_cached_or_fallback_dependencies();
                    let mut hactool_deps = crate::deps::EntryDependencies::default();
                    hactool_deps.tools.push("hactool".to_string());
                    let dep_prelude = build_auto_install_prelude(&hactool_deps, &dep_registry);
                    if !dep_prelude.is_empty() {
                        extract_lines.push(dep_prelude);
                    }
                    extract_lines.push(crate::nsp::build_switch_extracted_dir_script(
                        &base_nsp,
                        update_nsp,
                        &prod_keys,
                        &extracted_dir,
                    ));

                    let plan = build_execution_plan(
                        "sh",
                        &["-c".to_string(), extract_lines.join("\n")],
                        None,
                        HashMap::new(),
                        true,
                        env_info,
                        cfg,
                    );
                    emit_log(
                        app,
                        job_id,
                        "system",
                        format!(
                            "Extracting Switch .NSP for {} -> {}",
                            recipe.name,
                            extracted_dir.display()
                        ),
                    );
                    if plan.via_distrobox {
                        if let Some(ref container) = plan.container {
                            crate::runner::ensure_distrobox_container_ready(app, job_id, container)
                                .await?;
                        }
                    }

                    let mut cmd = Command::new(&plan.program);
                    crate::distro::sanitize_tokio_command(&mut cmd);
                    let mut child = cmd
                        .args(&plan.args)
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                        .map_err(|e| format!("Failed to start NSP extraction: {e}"))?;

                    let stdout_handle = child.stdout.take().map(|out| {
                        let app_clone = app.clone();
                        let jid = job_id.to_string();
                        tokio::spawn(async move {
                            use tokio::io::{AsyncBufReadExt, BufReader};
                            let mut lines = BufReader::new(out).lines();
                            while let Ok(Some(line)) = lines.next_line().await {
                                emit_log(&app_clone, &jid, "stdout", line);
                            }
                        })
                    });
                    let stderr_handle = child.stderr.take().map(|err| {
                        let app_clone = app.clone();
                        let jid = job_id.to_string();
                        tokio::spawn(async move {
                            use tokio::io::{AsyncBufReadExt, BufReader};
                            let mut lines = BufReader::new(err).lines();
                            while let Ok(Some(line)) = lines.next_line().await {
                                emit_log(&app_clone, &jid, "stderr", line);
                            }
                        })
                    });
                    let status = child
                        .wait()
                        .await
                        .map_err(|e| format!("Failed waiting for NSP extraction: {e}"))?;
                    if let Some(h) = stdout_handle {
                        let _ = h.await;
                    }
                    if let Some(h) = stderr_handle {
                        let _ = h.await;
                    }
                    if !status.success() {
                        return Err(format!(
                            "NSP extraction failed with exit code {:?}",
                            status.code()
                        ));
                    }
                    prepared_game_dir = Some(extracted_dir.to_string_lossy().to_string());
                }

                // If user supplied an already-extracted Switch folder (containing exefs/main), use it for prepare_args
                if prepared_game_dir.is_none() && !recipe.install.self_unpacks {
                    for rf in &recipe.required_files {
                        if rf.kind == "directory" {
                            if let Some(raw_dir) = user_files
                                .get(&rf.id)
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                            {
                                let expanded = shellexpand::tilde(raw_dir).into_owned();
                                let p = Path::new(&expanded);
                                if p.is_dir() {
                                    prepared_game_dir = Some(expanded);
                                    break;
                                }
                            }
                        }
                    }
                }

                // Run optional headless prepare step (e.g. Savage Wind `--prepare --game ...`
                // or TotK Recomp `--launcher-prepare --base=... --update=... --keys=...`)
                // so the port skips its first-run setup screen and launches straight into the game.
                let mut prepare_succeeded = false;
                if let Some(prep_args) = resolve_prepare_args(
                    &recipe.install.prepare_args,
                    prepared_game_dir.as_deref(),
                    user_files,
                ) {
                    emit_log(
                        app,
                        job_id,
                        "system",
                        format!(
                            "Running {} headless setup so it opens straight into the game (this may take a while on first run)...",
                            recipe.name
                        ),
                    );
                    let mut prep_cmd = Command::new(&bin);
                    crate::distro::sanitize_tokio_command(&mut prep_cmd);
                    let mut child = prep_cmd
                        .current_dir(&install_dir)
                        .args(&prep_args)
                        .stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                        .map_err(|e| format!("Failed to start {} prepare step: {e}", recipe.name))?;

                    let stdout_handle = child.stdout.take().map(|out| {
                        let app_clone = app.clone();
                        let jid = job_id.to_string();
                        tokio::spawn(async move {
                            use tokio::io::{AsyncBufReadExt, BufReader};
                            let mut lines = BufReader::new(out).lines();
                            while let Ok(Some(line)) = lines.next_line().await {
                                emit_log(&app_clone, &jid, "stdout", line);
                            }
                        })
                    });
                    let stderr_handle = child.stderr.take().map(|err| {
                        let app_clone = app.clone();
                        let jid = job_id.to_string();
                        tokio::spawn(async move {
                            use tokio::io::{AsyncBufReadExt, BufReader};
                            let mut lines = BufReader::new(err).lines();
                            while let Ok(Some(line)) = lines.next_line().await {
                                emit_log(&app_clone, &jid, "stderr", line);
                            }
                        })
                    });
                    let status = child
                        .wait()
                        .await
                        .map_err(|e| format!("Failed waiting for {} prepare step: {e}", recipe.name))?;
                    if let Some(h) = stdout_handle {
                        let _ = h.await;
                    }
                    if let Some(h) = stderr_handle {
                        let _ = h.await;
                    }
                    if !status.success() {
                        return Err(format!(
                            "{} prepare step failed with exit code {:?}",
                            recipe.name,
                            status.code()
                        ));
                    }
                    prepare_succeeded = true;
                    // If we extracted a temporary NSP staging folder just to feed --prepare,
                    // remove it now that the port copied/compiled its own game files.
                    let staging_dir = default_data_dir().join("extracted").join(&recipe.id);
                    if nsp_dump_key.is_some() && staging_dir.exists() {
                        if fs::remove_dir_all(&staging_dir).is_ok() {
                            emit_log(
                                app,
                                job_id,
                                "stdout",
                                format!("Cleaned up temporary extraction staging at {}.", staging_dir.display()),
                            );
                        }
                    }
                    emit_log(
                        app,
                        job_id,
                        "system",
                        format!(
                            "{} is set up and ready — launching will skip the setup screen.",
                            recipe.name
                        ),
                    );
                } else if !recipe.install.prepare_args.is_empty() {
                    emit_log(
                        app,
                        job_id,
                        "stdout",
                        format!(
                            "Skipping automatic setup for {} (optional game files were not all supplied) — launch it to finish setup in-app.",
                            recipe.name
                        ),
                    );
                }

                // Only pass direct-play launch_args (e.g. --game / --play) when prepare succeeded
                // or the port has no prepare_args requirement; otherwise let the AppImage open its setup UI.
                let final_launch_args = if recipe.install.prepare_args.is_empty() || prepare_succeeded
                {
                    recipe.install.launch_args.clone()
                } else {
                    Vec::new()
                };

                let manifest = write_port_manifest(
                    recipe,
                    &install_dir,
                    &release.tag_name,
                    bin_str.clone(),
                    final_launch_args,
                )?;
                Ok((manifest, bin_str))
            }
        }
        PortInstallStrategy::BuildRecipe => {
            let build_dir = default_data_dir().join("builds").join(&recipe.id);
            fs::create_dir_all(&build_dir)
                .map_err(|e| format!("Failed to create build dir: {e}"))?;

            let mut script_lines = vec![
                "set -e".to_string(),
                crate::deps::build_parallelism_prelude(),
            ];
            let dep_registry = load_cached_or_fallback_dependencies();
            let dep_prelude = build_auto_install_prelude(&recipe.dependencies, &dep_registry);
            if !dep_prelude.is_empty() {
                script_lines.push(dep_prelude);
            }

            // If a Switch build_recipe port was given a .nsp instead of an extracted dump folder,
            // automatically extract {base-romfs,update-exefs,update-romfs} via hactool first.
            let mut effective_files = user_files.clone();
            let nsp_dump_key = recipe
                .required_files
                .iter()
                .find(|rf| {
                    rf.kind == "directory"
                        && rf.default_dir == "$ROMS/switch"
                        && effective_files
                            .get(&rf.id)
                            .is_some_and(|p| crate::nsp::is_nsp_path(p))
                })
                .map(|rf| rf.id.clone());

            let mut smm2_nsp_setup_snippet: Option<String> = None;

            if let Some(ref dump_id) = nsp_dump_key {
                let base_nsp = effective_files
                    .get(dump_id)
                    .cloned()
                    .unwrap_or_default();
                let update_nsp = effective_files
                    .get("update_nsp")
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty());
                let prod_keys = effective_files
                    .get("prod_keys")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| crate::nsp::detect_switch_prod_keys(&cfg.user_data_root))
                    .ok_or_else(|| {
                        "Switch .nsp extraction requires prod.keys. Place prod.keys in ~/HandCompiled/keys/prod.keys or select it in the form."
                            .to_string()
                    })?;

                if recipe.id == "smm2recomp" {
                    // Use smm2recomp's own setup.py --source so every v3.0.3 build ID and SHA-256
                    // hash is verified and RomFS matches upstream exactly (3801 files, no crash).
                    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
                    let base_exp = shellexpand::tilde(base_nsp.trim()).into_owned();
                    let keys_exp = shellexpand::tilde(prod_keys.trim()).into_owned();
                    let mut source_args = format!("--source {}", q(&base_exp));
                    if let Some(upd) = update_nsp {
                        let upd_exp = shellexpand::tilde(upd).into_owned();
                        source_args.push_str(&format!(" --source {}", q(&upd_exp)));
                    }
                    let snippet = format!(
                        "make -C recomp venv\n\
HACTOOL=\"$(command -v hactool 2>/dev/null || true)\"\n\
if [ -z \"$HACTOOL\" ] && [ -x \"$HOME/.local/share/hand-compiled/tools/bin/hactool\" ]; then HACTOOL=\"$HOME/.local/share/hand-compiled/tools/bin/hactool\"; fi\n\
if [ -z \"$HACTOOL\" ] && [ -x \"$HOME/.local/bin/hactool\" ]; then HACTOOL=\"$HOME/.local/bin/hactool\"; fi\n\
if [ -z \"$HACTOOL\" ] && [ -x \"/usr/local/bin/hactool\" ]; then HACTOOL=\"/usr/local/bin/hactool\"; fi\n\
if [ -z \"$HACTOOL\" ]; then echo 'ERROR: hactool not found.' >&2; exit 1; fi\n\
echo '[Hand Compiled] Running smm2recomp setup.py (verifies v3.0.3 hashes & extracts RomFS)...'\n\
recomp/tools/venv/bin/python recomp/games/smm2/setup.py {source_args} --keys {keys_q} --hactool \"$HACTOOL\" --out recomp/private/smm2/extracted",
                        source_args = source_args,
                        keys_q = q(&keys_exp),
                    );
                    smm2_nsp_setup_snippet = Some(snippet);
                } else {
                    let extracted_dir = default_data_dir().join("extracted").join(&recipe.id);
                    let extract_snippet = crate::nsp::build_port_nsp_extract_script(
                        &base_nsp,
                        update_nsp,
                        &prod_keys,
                        &extracted_dir,
                    );
                    script_lines.push(extract_snippet);
                    effective_files.insert(
                        dump_id.clone(),
                        extracted_dir.to_string_lossy().to_string(),
                    );
                }
            }

            script_lines.extend(vec![
                format!(
                    "if [ -d '{}'/'.git' ]; then git -C '{}' pull --ff-only; else rm -rf '{}' && git clone --depth 1 --recurse-submodules '{}' '{}'; fi",
                    build_dir.display(),
                    build_dir.display(),
                    build_dir.display(),
                    recipe.repo_url,
                    build_dir.display()
                ),
                format!("cd '{}'", build_dir.display()),
            ]);

            if let Some(snippet) = smm2_nsp_setup_snippet.as_ref() {
                script_lines.push(snippet.clone());
            }

            let primary_asset = if nsp_dump_key.is_some() {
                nsp_dump_key
                    .as_ref()
                    .and_then(|k| effective_files.get(k).cloned())
                    .unwrap_or_default()
            } else {
                user_asset_path
                    .filter(|s| !s.trim().is_empty())
                    .map(|p| shellexpand::tilde(p).into_owned())
                    .or_else(|| {
                        recipe
                            .required_files
                            .first()
                            .and_then(|rf| effective_files.get(&rf.id))
                            .map(|p| shellexpand::tilde(p).into_owned())
                    })
                    .unwrap_or_default()
            };

            for step in &recipe.install.build_steps {
                if smm2_nsp_setup_snippet.is_some() {
                    if step.trim() == "make -C recomp venv" {
                        continue;
                    }
                    if step.contains("make -C recomp smm2 ") {
                        script_lines.push(
                            "SHADERC_ARG=$( [ -f /usr/lib64/libshaderc_shared.so ] || [ -f /usr/lib/libshaderc_shared.so ] && echo 'SHADERC=-lshaderc_shared' || echo 'SHADERC=-lshaderc' ); make -C recomp GAME=smm2 gen && make -C recomp GAME=smm2 -j\"${HC_BUILD_JOBS:-4}\" all \"$SHADERC_ARG\""
                                .to_string(),
                        );
                        continue;
                    }
                }
                let mut rendered = step
                    .replace("{output_dir}", &install_dir.to_string_lossy())
                    .replace("{asset_path}", &primary_asset);
                for rf in &recipe.required_files {
                    let val = effective_files
                        .get(&rf.id)
                        .map(|p| shellexpand::tilde(p).into_owned())
                        .unwrap_or_default();
                    rendered = rendered.replace(&format!("{{file:{}}}", rf.id), &val);
                }
                script_lines.push(rendered);
            }

            let plan = build_execution_plan(
                "sh",
                &["-c".to_string(), script_lines.join("\n")],
                None,
                HashMap::new(),
                true,
                env_info,
                cfg,
            );
            emit_log(app, job_id, "system", format!("$ {}", plan.preview));

            if plan.via_distrobox {
                if let Some(ref container) = plan.container {
                    crate::runner::ensure_distrobox_container_ready(app, job_id, container).await?;
                }
            }

            let mut build_cmd = Command::new(&plan.program);
            crate::distro::sanitize_tokio_command(&mut build_cmd);
            let mut child = build_cmd
                .args(&plan.args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Failed to run build recipe: {e}"))?;

            let stdout_handle = child.stdout.take().map(|out| {
                let app_clone = app.clone();
                let jid = job_id.to_string();
                tokio::spawn(async move {
                    use tokio::io::{AsyncBufReadExt, BufReader};
                    let mut lines = BufReader::new(out).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        emit_log(&app_clone, &jid, "stdout", line);
                    }
                })
            });

            let stderr_handle = child.stderr.take().map(|err| {
                let app_clone = app.clone();
                let jid = job_id.to_string();
                tokio::spawn(async move {
                    use tokio::io::{AsyncBufReadExt, BufReader};
                    let mut lines = BufReader::new(err).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        emit_log(&app_clone, &jid, "stderr", line);
                    }
                })
            });

            let status = child
                .wait()
                .await
                .map_err(|e| format!("Failed waiting for build recipe: {e}"))?;

            if let Some(h) = stdout_handle {
                let _ = h.await;
            }
            if let Some(h) = stderr_handle {
                let _ = h.await;
            }

            if !status.success() {
                return Err(format!(
                    "Build recipe failed with exit code {:?}",
                    status.code()
                ));
            }

            let bin = locate_port_binary(&install_dir, recipe.install.binary_hint.as_deref())
                .or_else(|| locate_port_binary(&build_dir, recipe.install.binary_hint.as_deref()))
                .ok_or_else(|| "Build succeeded but no compiled Linux binary was found.".to_string())?;
            make_executable(&bin);
            let bin_str = bin.to_string_lossy().to_string();
            let manifest = write_port_manifest(
                recipe,
                &install_dir,
                "source",
                bin_str.clone(),
                recipe.install.launch_args.clone(),
            )?;
            Ok((manifest, bin_str))
        }
    }
}

/// Returns `true` if a relative path matches any `preserve_files` entry
/// (supports directory prefixes ending in `/`, simple `*.ext` globs, or exact filenames).
pub fn should_preserve_file(rel_path: &Path, preserve_patterns: &[String]) -> bool {
    let rel_str = rel_path.to_string_lossy().replace('\\', "/");
    let file_name = rel_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    for pat_raw in preserve_patterns {
        let pat = pat_raw.trim().replace('\\', "/");
        if pat.is_empty() {
            continue;
        }
        if let Some(dir_prefix) = pat.strip_suffix('/') {
            if rel_str == dir_prefix
                || rel_str.starts_with(&format!("{dir_prefix}/"))
                || rel_str.contains(&format!("/{dir_prefix}/"))
            {
                return true;
            }
        } else if let Some(ext_suffix) = pat.strip_prefix('*') {
            if file_name.ends_with(ext_suffix) || rel_str.ends_with(ext_suffix) {
                return true;
            }
        } else if rel_str == pat || file_name == pat {
            return true;
        }
    }

    false
}

/// Atomically replaces `target_bin` with `new_bin` via a sibling `.update.tmp` file,
/// preserving executable permissions and the exact target path (so Steam shortcuts stay valid).
pub fn replace_binary_in_place(new_bin: &Path, target_bin: &Path) -> Result<(), String> {
    let parent = target_bin
        .parent()
        .ok_or_else(|| format!("Invalid target binary path: {}", target_bin.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Failed to ensure directory {}: {e}", parent.display()))?;
    let stem = target_bin
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("binary");
    let tmp = parent.join(format!(".{stem}.update.tmp"));
    fs::copy(new_bin, &tmp)
        .map_err(|e| format!("Failed to stage updated binary {}: {e}", tmp.display()))?;
    make_executable(&tmp);
    fs::rename(&tmp, target_bin).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed to replace binary {} in place: {e}", target_bin.display())
    })?;
    Ok(())
}

fn copy_updated_companions(
    staging_dir: &Path,
    install_dir: &Path,
    new_bin: &Path,
    target_bin: &Path,
    preserve_patterns: &[String],
) -> Result<usize, String> {
    let src_root = new_bin.parent().unwrap_or(staging_dir);
    let dst_root = target_bin.parent().unwrap_or(install_dir);
    let mut updated_count = 0usize;
    let mut files = Vec::new();
    collect_files_recursive(src_root, 5, &mut files);

    for src_file in files {
        if src_file == new_bin {
            continue;
        }
        let Ok(rel) = src_file.strip_prefix(src_root) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let dst_file = dst_root.join(rel);
        if dst_file.exists() && should_preserve_file(rel, preserve_patterns) {
            continue;
        }
        if let Some(parent) = dst_file.parent() {
            fs::create_dir_all(parent).ok();
        }
        if fs::copy(&src_file, &dst_file).is_ok() {
            updated_count += 1;
        }
    }

    Ok(updated_count)
}

fn resolve_update_spec_for_manifest(manifest: &RecompManifest) -> Result<UpdateSpec, String> {
    if let Some(ref spec) = manifest.update {
        return Ok(spec.clone());
    }
    let ports = load_cached_or_fallback_ports();
    if let Some(recipe) = ports.iter().find(|p| p.id == manifest.id) {
        if let Some(ref spec) = recipe.update {
            return Ok(spec.clone());
        }
        return Ok(default_update_from_install(&recipe.install, &recipe.repo_url));
    }
    Err(format!(
        "No update logic is defined for '{}'. Add an 'update' block to its recomplauncher.json or sync the catalog.",
        manifest.name
    ))
}

/// Updates an installed standalone recomp in place using its declared `UpdateSpec`
/// (from `recomplauncher.json` or the matching catalog entry).
pub async fn update_installed_recomp(
    app: AppHandle,
    manifest: RecompManifest,
    env_info: SystemEnvironment,
    cfg: LauncherConfig,
) -> Result<String, String> {
    let spec = resolve_update_spec_for_manifest(&manifest)?;
    let job_id = Uuid::new_v4().to_string();
    let title = format!("Update: {}", manifest.name);
    let preview = format!(
        "{:?} -> {}",
        spec.strategy,
        manifest
            .standalone
            .as_ref()
            .map(|s| s.binary_path.as_str())
            .unwrap_or("in-place")
    );
    let via_distrobox = matches!(
        spec.strategy,
        UpdateStrategy::BuildRecipe | UpdateStrategy::RecompilerCommand
    ) && (env_info.is_immutable || cfg.force_distrobox);

    let _ = app.emit(
        EVENT_JOB_STARTED,
        JobStartedEvent {
            job_id: job_id.clone(),
            manifest_id: manifest.id.clone(),
            title,
            command_preview: preview,
            via_distrobox,
            container: via_distrobox.then(|| cfg.distrobox_container.clone()),
            started_at: Utc::now().to_rfc3339(),
        },
    );

    let jid = job_id.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        let outcome =
            run_recomp_update_pipeline(&app, &jid, &manifest, &spec, &env_info, &cfg).await;

        match outcome {
            Ok((updated_manifest, target_bin)) => {
                let mut library = load_library(&cfg.library_dirs);
                upsert_manifest_in_vec(&mut library, updated_manifest.clone());
                let _ = save_library(&library);
                if let Some(ref mp) = updated_manifest.manifest_path {
                    if let Ok(json) = serde_json::to_string_pretty(&updated_manifest) {
                        let _ = fs::write(mp, json);
                    }
                }
                let _ = app.emit(EVENT_LIBRARY_UPDATED, &library);

                emit_log(
                    &app,
                    &jid,
                    "system",
                    format!(
                        "Updated '{}' in place -> {} (v{}).",
                        updated_manifest.name, target_bin, updated_manifest.version
                    ),
                );
                let _ = app.emit(
                    EVENT_JOB_FINISHED,
                    JobFinishedEvent {
                        job_id: jid,
                        manifest_id: manifest.id,
                        exit_code: Some(0),
                        success: true,
                        cancelled: false,
                        duration_ms: started.elapsed().as_millis() as u64,
                        output_binary: Some(target_bin),
                        registered_manifest: Some(updated_manifest),
                    },
                );
            }
            Err(err_msg) => {
                emit_log(&app, &jid, "stderr", err_msg);
                let _ = app.emit(
                    EVENT_JOB_FINISHED,
                    JobFinishedEvent {
                        job_id: jid,
                        manifest_id: manifest.id,
                        exit_code: Some(1),
                        success: false,
                        cancelled: false,
                        duration_ms: started.elapsed().as_millis() as u64,
                        output_binary: None,
                        registered_manifest: None,
                    },
                );
            }
        }
    });

    Ok(job_id)
}

async fn run_recomp_update_pipeline(
    app: &AppHandle,
    job_id: &str,
    manifest: &RecompManifest,
    spec: &UpdateSpec,
    env_info: &SystemEnvironment,
    cfg: &LauncherConfig,
) -> Result<(RecompManifest, String), String> {
    let standalone = manifest
        .standalone
        .as_ref()
        .ok_or_else(|| "Entry is not a standalone installed recomp.".to_string())?;
    let target_bin_str = shellexpand::tilde(&standalone.binary_path).into_owned();
    let target_bin = PathBuf::from(&target_bin_str);
    let install_dir = manifest
        .manifest_path
        .as_deref()
        .and_then(|p| Path::new(p).parent().map(|d| d.to_path_buf()))
        .or_else(|| {
            standalone
                .working_dir
                .as_deref()
                .map(|w| PathBuf::from(shellexpand::tilde(w).into_owned()))
        })
        .or_else(|| target_bin.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| port_install_dir(&manifest.id));

    let staging_dir = default_data_dir()
        .join("update-staging")
        .join(format!("{}-{job_id}", manifest.id));
    let _ = fs::remove_dir_all(&staging_dir);
    fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Failed to create staging dir {}: {e}", staging_dir.display()))?;

    let result: Result<(RecompManifest, String), String> = match spec.strategy {
        UpdateStrategy::GithubRelease | UpdateStrategy::GithubReleaseFlatpak => {
            let repo_url = spec
                .repo_url
                .as_deref()
                .or(manifest.repo_url.as_deref())
                .ok_or_else(|| "Missing repo_url for update check.".to_string())?;
            let slug = extract_github_slug(repo_url)
                .ok_or_else(|| format!("Unsupported repo_url '{repo_url}'"))?;
            let pattern = spec
                .asset_pattern
                .as_deref()
                .ok_or_else(|| "Missing asset_pattern in update spec.".to_string())?;

            emit_log(
                app,
                job_id,
                "stdout",
                format!("Checking latest GitHub Release for {slug}..."),
            );

            let client = reqwest::Client::builder()
                .user_agent("Hand-Compiled/0.1")
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))?;

            let api_url = format!("https://api.github.com/repos/{slug}/releases/latest");
            let release: GithubRelease = client
                .get(&api_url)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| format!("Failed to reach GitHub Releases API: {e}"))?
                .error_for_status()
                .map_err(|e| format!("GitHub API error for {slug}: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

            let pairs: Vec<(String, String)> = release
                .assets
                .iter()
                .map(|a| (a.name.clone(), a.browser_download_url.clone()))
                .collect();
            let (asset_name, download_url) = select_matching_asset(&pairs, pattern)?;
            emit_log(
                app,
                job_id,
                "stdout",
                format!("Downloading {} ({})...", asset_name, release.tag_name),
            );

            let bytes = client
                .get(download_url)
                .send()
                .await
                .map_err(|e| format!("Failed to download {asset_name}: {e}"))?
                .error_for_status()
                .map_err(|e| format!("Download HTTP error: {e}"))?
                .bytes()
                .await
                .map_err(|e| format!("Failed reading download stream: {e}"))?;

            let archive_path = staging_dir.join(asset_name);
            fs::write(&archive_path, &bytes)
                .map_err(|e| format!("Failed to write {}: {e}", archive_path.display()))?;

            emit_log(app, job_id, "stdout", format!("Extracting {asset_name} into staging..."));
            extract_archive(&archive_path, &staging_dir).await?;

            if spec.strategy == UpdateStrategy::GithubReleaseFlatpak {
                let app_id = spec
                    .flatpak_app_id
                    .as_deref()
                    .ok_or_else(|| "Missing flatpak_app_id in update spec.".to_string())?;
                let bundle = find_flatpak_bundle(&staging_dir)
                    .ok_or_else(|| "No .flatpak bundle found inside release archive.".to_string())?;
                emit_log(
                    app,
                    job_id,
                    "stdout",
                    format!("Updating user Flatpak bundle {app_id}..."),
                );
                let mut flatpak_cmd = Command::new("flatpak");
                crate::distro::sanitize_tokio_command(&mut flatpak_cmd);
                let out = flatpak_cmd
                    .args([
                        "install",
                        "--user",
                        "-y",
                        "--reinstall",
                        bundle.to_string_lossy().as_ref(),
                    ])
                    .output()
                    .await
                    .map_err(|e| format!("Failed to run flatpak install: {e}"))?;
                if !out.status.success() {
                    return Err(format!(
                        "flatpak update failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    ));
                }
                let mut updated = manifest.clone();
                updated.version = release.tag_name.trim_start_matches('v').to_string();
                Ok((updated, format!("flatpak run {app_id}")))
            } else {
                let hint = spec.binary_hint.as_deref().or_else(|| {
                    target_bin.file_name().and_then(|n| n.to_str())
                });
                let new_bin = locate_port_binary(&staging_dir, hint).ok_or_else(|| {
                    format!("Could not locate updated executable inside {asset_name}.")
                })?;

                emit_log(
                    app,
                    job_id,
                    "stdout",
                    format!("Replacing {} in place...", target_bin.display()),
                );
                replace_binary_in_place(&new_bin, &target_bin)?;
                let companions = copy_updated_companions(
                    &staging_dir,
                    &install_dir,
                    &new_bin,
                    &target_bin,
                    &spec.preserve_files,
                )?;
                if companions > 0 {
                    emit_log(
                        app,
                        job_id,
                        "stdout",
                        format!("Synced {companions} updated companion file(s) (preserved user saves/configs)."),
                    );
                }

                let mut updated = manifest.clone();
                updated.version = release.tag_name.trim_start_matches('v').to_string();
                Ok((updated, target_bin_str.clone()))
            }
        }
        UpdateStrategy::BuildRecipe => {
            let repo_url = spec
                .repo_url
                .as_deref()
                .or(manifest.repo_url.as_deref())
                .ok_or_else(|| "Missing repo_url for build_recipe update.".to_string())?;
            let build_dir = default_data_dir().join("builds").join(&manifest.id);
            fs::create_dir_all(&build_dir)
                .map_err(|e| format!("Failed to create build dir: {e}"))?;

            let mut script_lines = vec!["set -e".to_string()];
            let dep_registry = load_cached_or_fallback_dependencies();
            let dep_prelude = build_auto_install_prelude(&manifest.dependencies, &dep_registry);
            if !dep_prelude.is_empty() {
                script_lines.push(dep_prelude);
            }
            script_lines.push(format!(
                "if [ -d '{}'/'.git' ]; then git -C '{}' pull --ff-only; else git clone --depth 1 --recurse-submodules '{}' '{}'; fi",
                build_dir.display(),
                build_dir.display(),
                repo_url,
                build_dir.display()
            ));
            script_lines.push(format!("cd '{}'", build_dir.display()));
            for step in &spec.build_steps {
                let rendered = step
                    .replace("{output_dir}", &staging_dir.to_string_lossy())
                    .replace("{binary_path}", &target_bin_str);
                script_lines.push(rendered);
            }

            let plan = build_execution_plan(
                "sh",
                &["-c".to_string(), script_lines.join("\n")],
                None,
                HashMap::new(),
                true,
                env_info,
                cfg,
            );
            emit_log(app, job_id, "system", format!("$ {}", plan.preview));
            if plan.via_distrobox {
                if let Some(ref container) = plan.container {
                    crate::runner::ensure_distrobox_container_ready(app, job_id, container).await?;
                }
            }

            let mut cmd = Command::new(&plan.program);
            crate::distro::sanitize_tokio_command(&mut cmd);
            let out = cmd
                .args(&plan.args)
                .stdin(Stdio::null())
                .output()
                .await
                .map_err(|e| format!("Failed to run update build recipe: {e}"))?;

            for line in String::from_utf8_lossy(&out.stdout).lines() {
                emit_log(app, job_id, "stdout", line);
            }
            for line in String::from_utf8_lossy(&out.stderr).lines() {
                emit_log(app, job_id, "stderr", line);
            }
            if !out.status.success() {
                return Err(format!(
                    "Update build failed with exit code {:?}",
                    out.status.code()
                ));
            }

            let hint = spec.binary_hint.as_deref().or_else(|| {
                target_bin.file_name().and_then(|n| n.to_str())
            });
            let new_bin = locate_port_binary(&staging_dir, hint)
                .or_else(|| locate_port_binary(&build_dir, hint))
                .ok_or_else(|| "Update build succeeded but no Linux executable was found.".to_string())?;
            replace_binary_in_place(&new_bin, &target_bin)?;
            let _ = copy_updated_companions(
                &staging_dir,
                &install_dir,
                &new_bin,
                &target_bin,
                &spec.preserve_files,
            )?;

            let mut updated = manifest.clone();
            updated.version = "updated".to_string();
            Ok((updated, target_bin_str.clone()))
        }
        UpdateStrategy::RecompilerCommand => {
            let cmd_prog = spec
                .command
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Missing command in recompiler_command update spec.".to_string())?;
            let work_dir = spec
                .working_dir
                .as_deref()
                .map(|w| shellexpand::tilde(w).into_owned());

            let mut script_lines = vec!["set -e".to_string()];
            if let Some(ref wd) = work_dir {
                script_lines.push(format!(
                    "if [ -d '{wd}/.git' ]; then git -C '{wd}' pull --ff-only || true; fi"
                ));
                script_lines.push(format!("cd '{wd}'"));
            }

            let mut cmd_parts = vec![crate::nsp::shell_single_quote(cmd_prog)];
            for arg in &spec.args_template {
                let replaced = arg
                    .replace("{binary_path}", &target_bin_str)
                    .replace("{output_dir}", &staging_dir.to_string_lossy())
                    .replace("{install_dir}", &install_dir.to_string_lossy())
                    .replace("{working_dir}", work_dir.as_deref().unwrap_or(""));
                if replaced.contains('{') && replaced.contains('}') {
                    continue;
                }
                cmd_parts.push(crate::nsp::shell_single_quote(&replaced));
            }
            script_lines.push(cmd_parts.join(" "));

            let plan = build_execution_plan(
                "sh",
                &["-c".to_string(), script_lines.join("\n")],
                work_dir.as_deref(),
                HashMap::new(),
                true,
                env_info,
                cfg,
            );
            emit_log(app, job_id, "system", format!("$ {}", plan.preview));
            if plan.via_distrobox {
                if let Some(ref container) = plan.container {
                    crate::runner::ensure_distrobox_container_ready(app, job_id, container).await?;
                }
            }

            let mut cmd = Command::new(&plan.program);
            crate::distro::sanitize_tokio_command(&mut cmd);
            let out = cmd
                .args(&plan.args)
                .stdin(Stdio::null())
                .output()
                .await
                .map_err(|e| format!("Failed to run recompiler update command: {e}"))?;

            for line in String::from_utf8_lossy(&out.stdout).lines() {
                emit_log(app, job_id, "stdout", line);
            }
            for line in String::from_utf8_lossy(&out.stderr).lines() {
                emit_log(app, job_id, "stderr", line);
            }
            if !out.status.success() {
                return Err(format!(
                    "Recompiler update failed with exit code {:?}",
                    out.status.code()
                ));
            }

            let hint = spec.binary_hint.as_deref().or_else(|| {
                target_bin.file_name().and_then(|n| n.to_str())
            });
            if let Some(new_bin) = locate_port_binary(&staging_dir, hint) {
                replace_binary_in_place(&new_bin, &target_bin)?;
                let _ = copy_updated_companions(
                    &staging_dir,
                    &install_dir,
                    &new_bin,
                    &target_bin,
                    &spec.preserve_files,
                )?;
            }

            Ok((manifest.clone(), target_bin_str.clone()))
        }
    };

    let _ = fs::remove_dir_all(&staging_dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn matches_real_upstream_linux_release_assets() {
        let zelda_assets = vec![
            ("Zelda64Recompiled-v1.2.2-Linux-ARM64.zip".to_string(), "https://example/arm".to_string()),
            ("Zelda64Recompiled-v1.2.2-Linux-X64.zip".to_string(), "https://example/x64".to_string()),
            ("Zelda64Recompiled-v1.2.2-Windows.zip".to_string(), "https://example/win".to_string()),
        ];
        let (name, url) = select_matching_asset(&zelda_assets, r"Linux-X64\.zip$").unwrap();
        assert_eq!(name, "Zelda64Recompiled-v1.2.2-Linux-X64.zip");
        assert_eq!(url, "https://example/x64");

        let soh_assets = vec![
            ("SoH-Dewey-Delta-Win64.zip".to_string(), "https://example/win".to_string()),
            ("SoH-Dewey-Delta.appimage".to_string(), "https://example/app".to_string()),
        ];
        let (name2, _) = select_matching_asset(&soh_assets, r"\.appimage$").unwrap();
        assert_eq!(name2, "SoH-Dewey-Delta.appimage");
    }

    #[test]
    fn locates_nested_binary_and_writes_port_manifest() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("release_dir");
        fs::create_dir_all(&nested).unwrap();
        let bin = nested.join("Zelda64Recompiled");
        fs::write(&bin, b"\x7fELF\x02\x01\x01\x00test").unwrap();

        let found = locate_port_binary(dir.path(), Some("Zelda64Recompiled")).unwrap();
        assert_eq!(found, bin);

        let recipe = crate::catalog::bundled_fallback_ports()
            .into_iter()
            .find(|p| p.id == "zelda64-recompiled")
            .unwrap();
        let manifest = write_port_manifest(
            &recipe,
            dir.path(),
            "v1.2.2",
            found.to_string_lossy().to_string(),
            vec![],
        )
        .unwrap();
        assert_eq!(manifest.version, "1.2.2");
        assert!(dir.path().join("recomplauncher.json").exists());
    }

    #[test]
    fn prefers_versioned_prerelease_over_nightly_and_skips_drafts() {
        let mk = |tag: &str, draft: bool, prerelease: bool, asset: &str| GithubRelease {
            tag_name: tag.to_string(),
            draft,
            prerelease,
            assets: vec![GithubAsset {
                name: asset.to_string(),
                browser_download_url: format!("https://example.com/{asset}"),
                size: 100,
            }],
        };

        let releases = vec![
            mk("v0.8.0-draft", true, true, "Savage_Wind-0.8.0-x86_64.AppImage"),
            mk("nightly", false, true, "Savage_Wind-nightly-x86_64.AppImage"),
            mk("v0.7.3-beta.1", false, true, "Savage_Wind-0.7.3-beta.1-x86_64.AppImage"),
        ];

        let picked = pick_preferred_release(&releases, r"x86_64\.AppImage$").unwrap();
        assert_eq!(picked.tag_name, "v0.7.3-beta.1");
    }

    #[test]
    fn locates_windows_exe_and_generates_proton_wrapper() {
        let dir = tempdir().unwrap();
        let nested = dir.path().join("TJE3-Recomp");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("unins000.exe"), b"MZ").unwrap();
        let exe = nested.join("TJE3.exe");
        fs::write(&exe, b"MZ").unwrap();

        let found = locate_windows_exe(dir.path(), Some("TJE3.exe")).unwrap();
        assert_eq!(found, exe);

        let script = build_proton_wrapper_script(dir.path(), &found, &["--fullscreen".into()]);
        assert!(script.contains("umu-run"));
        assert!(script.contains("STEAM_COMPAT_DATA_PATH"));
        assert!(script.contains("TJE3.exe"));
        assert!(script.contains("--fullscreen"));
    }

    #[test]
    fn transfers_assets_by_copy_or_move_and_colocates_beside_exe() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("tje3.iso");
        let install_dir = dir.path().join("install");
        let exe_dir = install_dir.join("TJE3-Recomp");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::write(&src, b"iso-data").unwrap();

        let copied = install_dir.join("tje3.iso");
        transfer_asset_file(&src, &copied, false).unwrap();
        assert!(src.exists());
        assert!(copied.exists());

        let moved_paths =
            colocate_assets_beside_exe(&install_dir, &exe_dir, &[PathBuf::from("tje3.iso")]);
        assert_eq!(moved_paths.len(), 1);
        assert!(!copied.exists());
        assert!(exe_dir.join("tje3.iso").exists());

        let dest2 = install_dir.join("tje3-moved.iso");
        transfer_asset_file(&src, &dest2, true).unwrap();
        assert!(!src.exists());
        assert!(dest2.exists());
    }

    #[test]
    fn skips_copying_raw_switch_nsp_files_into_install_dir() {
        assert!(should_skip_port_asset_copy(
            "Switch",
            Path::new("/roms/switch/BotW [v0].nsp"),
            false
        ));
        assert!(should_skip_port_asset_copy(
            "switch",
            Path::new("/roms/switch/GAME.NSP"),
            false
        ));
        assert!(should_skip_port_asset_copy(
            "Switch",
            Path::new("/roms/switch/totk.xci"),
            true
        ));
        assert!(!should_skip_port_asset_copy(
            "Switch",
            Path::new("/roms/switch/botw.nup"),
            false
        ));
        assert!(!should_skip_port_asset_copy(
            "Xbox",
            Path::new("/roms/xbox/halo.iso"),
            false
        ));
    }

    #[test]
    fn resolves_headless_prepare_args_for_savage_wind_and_totk() {
        let mut files = HashMap::new();
        // Savage Wind: {game}
        let sw_tpl = vec![
            "--prepare".to_string(),
            "--game".to_string(),
            "{game}".to_string(),
        ];
        assert_eq!(resolve_prepare_args(&sw_tpl, None, &files), None);
        assert_eq!(
            resolve_prepare_args(&sw_tpl, Some("/data/extracted/savagewind"), &files),
            Some(vec![
                "--prepare".to_string(),
                "--game".to_string(),
                "/data/extracted/savagewind".to_string()
            ])
        );

        // TotK Recomp: {file:...} + optional {opt:firmware_dir:--firmware=}
        let totk_tpl = vec![
            "--launcher-prepare".to_string(),
            "--base={file:base_game}".to_string(),
            "--update={file:update_file}".to_string(),
            "--keys={file:prod_keys}".to_string(),
            "{opt:firmware_dir:--firmware=}".to_string(),
        ];
        assert_eq!(resolve_prepare_args(&totk_tpl, None, &files), None);

        files.insert("base_game".to_string(), "/roms/totk.nsp".to_string());
        files.insert("update_file".to_string(), "/roms/totk-143.nsp".to_string());
        files.insert("prod_keys".to_string(), "/keys/prod.keys".to_string());
        assert_eq!(
            resolve_prepare_args(&totk_tpl, None, &files),
            Some(vec![
                "--launcher-prepare".to_string(),
                "--base=/roms/totk.nsp".to_string(),
                "--update=/roms/totk-143.nsp".to_string(),
                "--keys=/keys/prod.keys".to_string(),
            ])
        );

        files.insert("firmware_dir".to_string(), "/fw/registered".to_string());
        assert_eq!(
            resolve_prepare_args(&totk_tpl, None, &files),
            Some(vec![
                "--launcher-prepare".to_string(),
                "--base=/roms/totk.nsp".to_string(),
                "--update=/roms/totk-143.nsp".to_string(),
                "--keys=/keys/prod.keys".to_string(),
                "--firmware=/fw/registered".to_string(),
            ])
        );
    }

    #[test]
    fn parses_github_html_release_tags_and_assets() {
        let releases_html = r#"
            <a href="/Revivedx/SavageWindRecomp/releases/tag/nightly">nightly</a>
            <a href="/Revivedx/SavageWindRecomp/releases/tag/v0.7.3-beta.1">v0.7.3-beta.1</a>
            <a href="/Revivedx/SavageWindRecomp/releases/tag/v0.7.3-beta.1">dup</a>
            <a href="/Revivedx/SavageWindRecomp/releases/tag/v0.7.2-beta.1">v0.7.2-beta.1</a>
        "#;
        let tags = parse_release_tags_from_html(releases_html, "Revivedx/SavageWindRecomp");
        assert_eq!(tags, vec!["nightly", "v0.7.3-beta.1", "v0.7.2-beta.1"]);

        let assets_html = r#"
            <a href="/Revivedx/SavageWindRecomp/releases/download/v0.7.3-beta.1/Savage_Wind-0.7.3-beta.1-aarch64.AppImage">arm</a>
            <a href="/Revivedx/SavageWindRecomp/releases/download/v0.7.3-beta.1/Savage_Wind-0.7.3-beta.1-x86_64.AppImage">x64</a>
            <a href="/Revivedx/SavageWindRecomp/releases/download/v0.7.3-beta.1/Savage_Wind-0.7.3-beta.1-x86_64.AppImage.sig">sig</a>
        "#;
        let assets = parse_release_assets_from_html(
            assets_html,
            "Revivedx/SavageWindRecomp",
            "v0.7.3-beta.1",
        );
        let pairs: Vec<(String, String)> = assets
            .iter()
            .map(|a| (a.name.clone(), a.browser_download_url.clone()))
            .collect();
        let (name, url) = select_matching_asset(&pairs, r"x86_64\.AppImage$").unwrap();
        assert_eq!(name, "Savage_Wind-0.7.3-beta.1-x86_64.AppImage");
        assert_eq!(
            url,
            "https://github.com/Revivedx/SavageWindRecomp/releases/download/v0.7.3-beta.1/Savage_Wind-0.7.3-beta.1-x86_64.AppImage"
        );
    }

    #[test]
    fn preserves_user_files_and_replaces_binary_in_place() {
        let preserve = vec![
            "saves/".to_string(),
            "*.ini".to_string(),
            "recomplauncher.json".to_string(),
        ];
        assert!(should_preserve_file(Path::new("saves/slot1.bin"), &preserve));
        assert!(should_preserve_file(Path::new("settings.ini"), &preserve));
        assert!(should_preserve_file(Path::new("recomplauncher.json"), &preserve));
        assert!(!should_preserve_file(Path::new("BanjoRecompiled"), &preserve));
        assert!(!should_preserve_file(Path::new("assets/shaders.bin"), &preserve));

        let dir = tempdir().unwrap();
        let target = dir.path().join("BanjoRecompiled");
        let new_bin = dir.path().join("staging/BanjoRecompiled");
        fs::create_dir_all(new_bin.parent().unwrap()).unwrap();
        fs::write(&target, b"old-elf").unwrap();
        fs::write(&new_bin, b"new-elf-v2").unwrap();

        replace_binary_in_place(&new_bin, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-elf-v2");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0);
        }
    }
}
