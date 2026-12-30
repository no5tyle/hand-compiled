use crc32fast::Hasher;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::default_data_dir;
use crate::steam_vdf::SteamShortcutRequest;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamGridArtwork {
    pub vertical_capsule: Option<String>, // {appid}p.<ext>
    pub wide_capsule: Option<String>,     // {appid}.<ext>
    pub hero: Option<String>,             // {appid}_hero.<ext>
    pub logo: Option<String>,             // {appid}_logo.<ext>
    pub icon: Option<String>,             // {appid}_icon.<ext>
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkFetchResult {
    pub game_name: String,
    pub steamgriddb_id: Option<u64>,
    pub local_cover_path: Option<String>,
    pub local_hero_path: Option<String>,
    pub local_logo_path: Option<String>,
    pub local_icon_path: Option<String>,
    pub steam_grid_files_written: Vec<String>,
}

pub fn artwork_cache_dir(manifest_id: &str) -> PathBuf {
    default_data_dir().join("artwork").join(manifest_id)
}

/// Computes the Steam `userdata/<user_id>/config/grid/` directory from a `shortcuts.vdf` path.
pub fn steam_grid_dir_from_vdf(shortcuts_vdf_path: &Path) -> Option<PathBuf> {
    shortcuts_vdf_path.parent().map(|cfg| cfg.join("grid"))
}

/// Writes local artwork files into Steam's `config/grid/` folder using Steam's exact
/// non-Steam shortcut AppID naming convention (`{appid}p`, `{appid}_hero`, `{appid}_logo`, `{appid}_icon`).
pub fn inject_grid_artwork_files(
    grid_dir: &Path,
    app_id: u32,
    artwork: &SteamGridArtwork,
) -> Result<Vec<String>, String> {
    fs::create_dir_all(grid_dir)
        .map_err(|e| format!("Failed to create Steam grid dir {}: {e}", grid_dir.display()))?;

    let mut written = Vec::new();
    let mappings: [(&Option<String>, String); 5] = [
        (&artwork.vertical_capsule, format!("{app_id}p")),
        (&artwork.wide_capsule, format!("{app_id}")),
        (&artwork.hero, format!("{app_id}_hero")),
        (&artwork.logo, format!("{app_id}_logo")),
        (&artwork.icon, format!("{app_id}_icon")),
    ];

    for (src_opt, stem) in mappings {
        let Some(src_str) = src_opt.as_deref() else {
            continue;
        };
        if src_str.trim().is_empty() || src_str.starts_with("http://") || src_str.starts_with("https://") {
            continue;
        }
        let expanded = shellexpand::tilde(src_str).into_owned();
        let src_path = Path::new(&expanded);
        if !src_path.is_file() {
            continue;
        }
        let ext = src_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_lowercase();
        let dest = grid_dir.join(format!("{stem}.{ext}"));
        let tmp = grid_dir.join(format!("{stem}.{ext}.tmp"));
        fs::copy(src_path, &tmp)
            .map_err(|e| format!("Failed to stage grid image {}: {e}", dest.display()))?;
        fs::rename(&tmp, &dest)
            .map_err(|e| format!("Failed to write grid image {}: {e}", dest.display()))?;
        written.push(dest.to_string_lossy().to_string());
    }

    Ok(written)
}

/// Searches SteamGridDB API v2 for a game title, downloads vertical capsule / hero / logo / icon
/// locally to Hand Compiled's artwork cache, and optionally injects them into Steam's `config/grid/`.
pub async fn fetch_steamgriddb_artwork(
    api_key: &str,
    manifest_id: &str,
    game_name: &str,
    steam_grid_target: Option<(PathBuf, u32)>,
) -> Result<ArtworkFetchResult, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(
            "SteamGridDB API key is not configured. Add a free API key in Settings -> Steam."
                .to_string(),
        );
    }

    let client = reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client init failed: {e}"))?;

    let encoded_name = urlencoding::encode(game_name);
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{encoded_name}"
    );
    let search_json: serde_json::Value = client
        .get(&search_url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|e| format!("SteamGridDB search failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("SteamGridDB rejected request (check API key): {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid SteamGridDB JSON: {e}"))?;

    let game_id = search_json
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|first| first.get("id"))
        .and_then(|id| id.as_u64())
        .ok_or_else(|| format!("No SteamGridDB match found for '{game_name}'"))?;

    let cache_dir = artwork_cache_dir(manifest_id);
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Failed to create artwork cache dir: {e}"))?;

    let vertical_url = fetch_first_asset_url(&client, key, &format!("grids/game/{game_id}?dimensions=600x900")).await;
    let hero_url = fetch_first_asset_url(&client, key, &format!("heroes/game/{game_id}")).await;
    let logo_url = fetch_first_asset_url(&client, key, &format!("logos/game/{game_id}")).await;
    let icon_url = fetch_first_asset_url(&client, key, &format!("icons/game/{game_id}")).await;

    let local_cover = download_asset(&client, vertical_url.as_deref(), &cache_dir, "cover").await;
    let local_hero = download_asset(&client, hero_url.as_deref(), &cache_dir, "hero").await;
    let local_logo = download_asset(&client, logo_url.as_deref(), &cache_dir, "logo").await;
    let local_icon = download_asset(&client, icon_url.as_deref(), &cache_dir, "icon").await;

    let steam_grid_files_written = if let Some((grid_dir, app_id)) = steam_grid_target {
        let artwork = SteamGridArtwork {
            vertical_capsule: local_cover.clone(),
            wide_capsule: local_cover.clone(),
            hero: local_hero.clone(),
            logo: local_logo.clone(),
            icon: local_icon.clone().or_else(|| local_cover.clone()),
        };
        inject_grid_artwork_files(&grid_dir, app_id, &artwork)?
    } else {
        Vec::new()
    };

    Ok(ArtworkFetchResult {
        game_name: game_name.to_string(),
        steamgriddb_id: Some(game_id),
        local_cover_path: local_cover,
        local_hero_path: local_hero,
        local_logo_path: local_logo,
        local_icon_path: local_icon,
        steam_grid_files_written,
    })
}

async fn fetch_first_asset_url(
    client: &reqwest::Client,
    api_key: &str,
    endpoint: &str,
) -> Option<String> {
    let url = format!("https://www.steamgriddb.com/api/v2/{endpoint}");
    let resp = client.get(&url).bearer_auth(api_key).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    json.get("data")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("url"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string())
}

fn slugify_artwork_id(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "game".to_string()
    } else {
        trimmed
    }
}

fn infer_image_extension(url: &str, content_type: Option<&str>) -> &'static str {
    if let Some(ct) = content_type {
        let ct_lower = ct.to_ascii_lowercase();
        if ct_lower.contains("image/png") {
            return "png";
        }
        if ct_lower.contains("image/jpeg") || ct_lower.contains("image/jpg") {
            return "jpg";
        }
        if ct_lower.contains("image/webp") {
            return "webp";
        }
        if ct_lower.contains("image/x-icon") || ct_lower.contains("image/vnd.microsoft.icon") {
            return "ico";
        }
    }
    let clean = url.split('?').next().unwrap_or(url);
    match Path::new(clean)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "png",
        Some("jpg") | Some("jpeg") => "jpg",
        Some("webp") => "webp",
        Some("ico") => "ico",
        _ => "png",
    }
}

fn url_short_hash(url: &str) -> String {
    let mut hasher = Hasher::new();
    hasher.update(url.as_bytes());
    format!("{:08x}", hasher.finalize())
}

async fn download_asset(
    client: &reqwest::Client,
    url: Option<&str>,
    dest_dir: &Path,
    stem: &str,
) -> Option<String> {
    let url = url?.trim();
    if url.is_empty() {
        return None;
    }

    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    if let Some(ref ct) = content_type {
        if ct.to_ascii_lowercase().contains("text/html") {
            return None;
        }
    }
    let ext = infer_image_extension(url, content_type.as_deref());
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() {
        return None;
    }

    fs::create_dir_all(dest_dir).ok()?;
    let dest = dest_dir.join(format!("{stem}.{ext}"));
    let tmp = dest_dir.join(format!("{stem}.{ext}.tmp"));
    fs::write(&tmp, &bytes).ok()?;
    fs::rename(&tmp, &dest).ok()?;
    Some(dest.to_string_lossy().to_string())
}

async fn resolve_artwork_source_to_local(
    client: &reqwest::Client,
    source: Option<&str>,
    cache_dir: &Path,
    stem: &str,
) -> Option<String> {
    let raw = source?.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        let hashed_stem = format!("{stem}-{}", url_short_hash(raw));
        for ext in ["png", "jpg", "webp", "ico"] {
            let cached = cache_dir.join(format!("{hashed_stem}.{ext}"));
            if cached.is_file()
                && cached
                    .metadata()
                    .map(|m| m.len() > 0)
                    .unwrap_or(false)
            {
                return Some(cached.to_string_lossy().to_string());
            }
        }
        return download_asset(client, Some(raw), cache_dir, &hashed_stem).await;
    }

    let expanded = shellexpand::tilde(raw).into_owned();
    if Path::new(&expanded).is_file() {
        Some(expanded)
    } else {
        None
    }
}

/// Resolves remote `http(s)://` artwork URLs on a `SteamShortcutRequest` into cached local files
/// so `inject_shortcut_into_vdf` can write them into Steam's `config/grid/` directory.
/// When a SteamGridDB API key is configured and artwork slots are missing, enriches missing slots
/// via SteamGridDB automatically (non-fatal on failure).
pub async fn resolve_shortcut_artwork(
    req: &SteamShortcutRequest,
    steamgriddb_api_key: Option<&str>,
) -> SteamShortcutRequest {
    let mut resolved = req.clone();
    let slug = slugify_artwork_id(&req.app_name);
    let cache_dir = artwork_cache_dir(&slug);

    let client = match reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(std::time::Duration::from_secs(12))
        .build()
    {
        Ok(c) => c,
        Err(_) => return resolved,
    };

    resolved.cover_art_path = resolve_artwork_source_to_local(
        &client,
        req.cover_art_path.as_deref(),
        &cache_dir,
        "cover",
    )
    .await;
    resolved.wide_art_path = resolve_artwork_source_to_local(
        &client,
        req.wide_art_path.as_deref(),
        &cache_dir,
        "wide",
    )
    .await;
    resolved.hero_art_path = resolve_artwork_source_to_local(
        &client,
        req.hero_art_path.as_deref(),
        &cache_dir,
        "hero",
    )
    .await;
    resolved.logo_art_path = resolve_artwork_source_to_local(
        &client,
        req.logo_art_path.as_deref(),
        &cache_dir,
        "logo",
    )
    .await;
    resolved.icon_path = resolve_artwork_source_to_local(
        &client,
        req.icon_path.as_deref(),
        &cache_dir,
        "icon",
    )
    .await;

    let missing_any = resolved.cover_art_path.is_none()
        || resolved.hero_art_path.is_none()
        || resolved.logo_art_path.is_none()
        || resolved.icon_path.is_none();

    if missing_any {
        if let Some(key) = steamgriddb_api_key.map(str::trim).filter(|k| !k.is_empty()) {
            if let Ok(sgdb) = fetch_steamgriddb_artwork(key, &slug, &req.app_name, None).await {
                if resolved.cover_art_path.is_none() {
                    resolved.cover_art_path = sgdb.local_cover_path;
                }
                if resolved.hero_art_path.is_none() {
                    resolved.hero_art_path = sgdb.local_hero_path;
                }
                if resolved.logo_art_path.is_none() {
                    resolved.logo_art_path = sgdb.local_logo_path;
                }
                if resolved.icon_path.is_none() {
                    resolved.icon_path = sgdb.local_icon_path;
                }
            }
        }
    }

    if resolved.icon_path.is_none() {
        resolved.icon_path = resolved.cover_art_path.clone();
    }

    resolved
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn injects_steam_grid_files_with_expected_appid_names() {
        let dir = tempdir().unwrap();
        let src_cover = dir.path().join("cover.png");
        let src_hero = dir.path().join("hero.jpg");
        let src_icon = dir.path().join("icon.png");
        fs::write(&src_cover, b"fake-png").unwrap();
        fs::write(&src_hero, b"fake-jpg").unwrap();
        fs::write(&src_icon, b"fake-ico").unwrap();

        let grid_dir = dir.path().join("steam_config/grid");
        let app_id: u32 = 2847192011;
        let written = inject_grid_artwork_files(
            &grid_dir,
            app_id,
            &SteamGridArtwork {
                vertical_capsule: Some(src_cover.to_string_lossy().to_string()),
                wide_capsule: None,
                hero: Some(src_hero.to_string_lossy().to_string()),
                logo: None,
                icon: Some(src_icon.to_string_lossy().to_string()),
            },
        )
        .unwrap();

        assert_eq!(written.len(), 3);
        assert!(grid_dir.join("2847192011p.png").exists());
        assert!(grid_dir.join("2847192011_hero.jpg").exists());
        assert!(grid_dir.join("2847192011_icon.png").exists());
    }

    #[test]
    fn slugifies_game_names_and_infers_image_extensions() {
        assert_eq!(slugify_artwork_id("Banjo: Recompiled"), "banjo-recompiled");
        assert_eq!(slugify_artwork_id("   "), "game");
        assert_eq!(
            infer_image_extension(
                "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Banjo-Kazooie%20%28USA%29.png",
                None
            ),
            "png"
        );
        assert_eq!(
            infer_image_extension("https://example.com/art?id=1", Some("image/jpeg")),
            "jpg"
        );
    }
}
