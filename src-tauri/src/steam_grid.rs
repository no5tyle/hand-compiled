use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::default_data_dir;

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
            wide_capsule: None,
            hero: local_hero.clone(),
            logo: local_logo.clone(),
            icon: local_icon.clone(),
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

async fn download_asset(
    client: &reqwest::Client,
    url: Option<&str>,
    dest_dir: &Path,
    stem: &str,
) -> Option<String> {
    let url = url?;
    let ext = url
        .split('?')
        .next()
        .and_then(|clean| Path::new(clean).extension())
        .and_then(|e| e.to_str())
        .filter(|e| matches!(*e, "png" | "jpg" | "jpeg" | "webp" | "ico"))
        .unwrap_or("png");

    let bytes = client.get(url).send().await.ok()?.bytes().await.ok()?;
    let dest = dest_dir.join(format!("{stem}.{ext}"));
    fs::write(&dest, &bytes).ok()?;
    Some(dest.to_string_lossy().to_string())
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
}
