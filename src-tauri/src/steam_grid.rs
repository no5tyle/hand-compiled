use crc32fast::Hasher;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::config::default_data_dir;
use crate::manifest::ArtworkSource;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkSearchResult {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub cover_url: String,
    #[serde(default)]
    pub wide_url: Option<String>,
    #[serde(default)]
    pub hero_url: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub source_label: String,
}

pub fn artwork_index_cache_dir() -> PathBuf {
    default_data_dir().join("artwork-index")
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

const INDEX_CACHE_TTL_SECS: u64 = 7 * 24 * 60 * 60;

async fn fetch_cached_text_index(
    client: &reqwest::Client,
    url: &str,
    cache_prefix: &str,
) -> Result<String, String> {
    let cache_dir = artwork_index_cache_dir();
    let cache_file = cache_dir.join(format!("{cache_prefix}-{}.cache", url_short_hash(url)));

    if let Ok(meta) = fs::metadata(&cache_file) {
        if meta.len() > 0 {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = SystemTime::now().duration_since(modified) {
                    if age < Duration::from_secs(INDEX_CACHE_TTL_SECS) {
                        if let Ok(cached) = fs::read_to_string(&cache_file) {
                            return Ok(cached);
                        }
                    }
                }
            }
        }
    }

    let text = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch artwork index from {url}: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Artwork index request failed for {url}: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read artwork index body: {e}"))?;

    if fs::create_dir_all(&cache_dir).is_ok() {
        let tmp = cache_dir.join(format!("{cache_prefix}-{}.tmp", url_short_hash(url)));
        if fs::write(&tmp, &text).is_ok() {
            let _ = fs::rename(&tmp, &cache_file);
        }
    }

    Ok(text)
}

fn score_title_match(title: &str, raw_extra: &str, query: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let tokens: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return None;
    }

    let title_lower = title.to_ascii_lowercase();
    let haystack = if raw_extra.is_empty() {
        title_lower.clone()
    } else {
        format!("{title_lower} {}", raw_extra.to_ascii_lowercase())
    };

    if !tokens.iter().all(|tok| haystack.contains(tok)) {
        return None;
    }

    let mut score: i32 = 100;
    if title_lower == q {
        score += 500;
    } else if title_lower.starts_with(&q) {
        score += 250;
    } else if title_lower.contains(&q) {
        score += 120;
    }

    let extra_lower = raw_extra.to_ascii_lowercase();
    if extra_lower.contains("usa")
        || extra_lower.contains("world")
        || extra_lower.ends_with("· us")
        || extra_lower == "us"
    {
        score += 35;
    } else if extra_lower.contains("europe")
        || extra_lower.ends_with("· en")
        || extra_lower == "en"
    {
        score += 20;
    }
    if extra_lower.contains("beta")
        || extra_lower.contains("proto")
        || extra_lower.contains("demo")
        || extra_lower.contains("sample")
    {
        score -= 40;
    }

    // Slightly prefer shorter, cleaner titles when tied
    score -= (title.len() as i32).min(80) / 4;
    Some(score)
}

fn split_libretro_display_name(decoded_stem: &str) -> (String, Option<String>) {
    if let Some(idx) = decoded_stem.find(" (") {
        let title = decoded_stem[..idx].trim().to_string();
        let tags = decoded_stem[idx..]
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .replace(") (", " · ");
        if !title.is_empty() {
            return (title, (!tags.is_empty()).then_some(tags));
        }
    }
    (decoded_stem.trim().to_string(), None)
}

fn parse_libretro_html_index(
    html: &str,
    base_url: &str,
    source_label: &str,
    query: &str,
    limit: usize,
) -> Vec<ArtworkSearchResult> {
    let re = Regex::new(r#"href="([^"]+\.png)""#).expect("valid libretro href regex");
    let normalized_base = if base_url.ends_with('/') {
        base_url.to_string()
    } else {
        format!("{base_url}/")
    };

    let mut scored: Vec<(i32, ArtworkSearchResult)> = Vec::new();
    for cap in re.captures_iter(html) {
        let href = &cap[1];
        if href.starts_with('/') || href.starts_with("http") || href.contains("..") {
            continue;
        }
        let decoded = urlencoding::decode(href)
            .map(|cow| cow.into_owned())
            .unwrap_or_else(|_| href.to_string());
        let stem = decoded
            .strip_suffix(".png")
            .or_else(|| decoded.strip_suffix(".PNG"))
            .unwrap_or(&decoded);
        let (title, subtitle) = split_libretro_display_name(stem);
        let Some(score) = score_title_match(&title, subtitle.as_deref().unwrap_or(""), query) else {
            continue;
        };
        scored.push((
            score,
            ArtworkSearchResult {
                id: stem.to_string(),
                title,
                subtitle,
                cover_url: format!("{normalized_base}{href}"),
                wide_url: None,
                hero_url: None,
                logo_url: None,
                icon_url: None,
                source_label: source_label.to_string(),
            },
        ));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored.into_iter().take(limit).map(|(_, item)| item).collect()
}

fn infer_gametdb_region(code: &str) -> &'static str {
    let upper = code.trim().to_ascii_uppercase();
    // PS3 / PlayStation disc & PSN prefixes
    if upper.starts_with("BLUS")
        || upper.starts_with("BCUS")
        || upper.starts_with("NPUB")
        || upper.starts_with("NPUA")
    {
        return "US";
    }
    if upper.starts_with("BLES")
        || upper.starts_with("BCES")
        || upper.starts_with("NPEB")
        || upper.starts_with("NPEA")
        || upper.starts_with("BLAS")
        || upper.starts_with("BCAS")
    {
        return "EN";
    }
    if upper.starts_with("BLJM")
        || upper.starts_with("BLJS")
        || upper.starts_with("BCJS")
        || upper.starts_with("NPJB")
        || upper.starts_with("NPJA")
    {
        return "JA";
    }
    // Switch / Wii / GameCube 4-6 char product codes
    match upper.chars().last() {
        Some('E') | Some('A') => "US",
        Some('P') | Some('B') => "EN",
        Some('J') => "JA",
        _ => "US",
    }
}

fn parse_gametdb_index(
    text: &str,
    image_template: &str,
    source_label: &str,
    query: &str,
    limit: usize,
) -> Vec<ArtworkSearchResult> {
    let mut scored: Vec<(i32, ArtworkSearchResult)> = Vec::new();
    let mut seen = HashSet::new();

    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        let Some((raw_id, raw_title)) = trimmed.split_once('=') else {
            continue;
        };
        let id = raw_id.trim();
        let title = raw_title.trim();
        if id.eq_ignore_ascii_case("TITLES") || id.is_empty() || title.is_empty() {
            continue;
        }
        let region = infer_gametdb_region(id);
        let subtitle = format!("{id} · {region}");
        let Some(score) = score_title_match(title, &subtitle, query) else {
            continue;
        };
        let dedupe_key = format!("{}|{}", title.to_ascii_lowercase(), region);
        if !seen.insert(dedupe_key) {
            continue;
        }
        let cover_url = image_template
            .replace("{region}", region)
            .replace("{id}", id);
        scored.push((
            score,
            ArtworkSearchResult {
                id: id.to_string(),
                title: title.to_string(),
                subtitle: Some(subtitle),
                cover_url,
                wide_url: None,
                hero_url: None,
                logo_url: None,
                icon_url: None,
                source_label: source_label.to_string(),
            },
        ));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored.into_iter().take(limit).map(|(_, item)| item).collect()
}

fn parse_x360db_index(
    json_text: &str,
    image_template: &str,
    source_label: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<ArtworkSearchResult>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("Invalid x360db JSON: {e}"))?;
    let arr = parsed
        .as_array()
        .ok_or_else(|| "Unexpected x360db index format (expected JSON array)".to_string())?;

    let mut scored: Vec<(i32, ArtworkSearchResult)> = Vec::new();
    let mut seen = HashSet::new();

    for entry in arr {
        let Some(id) = entry.get("id").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        let Some(title) = entry.get("title").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        if id.is_empty() || title.is_empty() {
            continue;
        }
        let year = entry
            .get("release_date")
            .and_then(|v| v.as_str())
            .and_then(|s| s.get(0..4))
            .unwrap_or("");
        let subtitle = if year.is_empty() {
            id.to_string()
        } else {
            format!("{id} · {year}")
        };
        let Some(score) = score_title_match(title, &subtitle, query) else {
            continue;
        };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let cover_url = image_template.replace("{id}", id);
        let base_art = cover_url.strip_suffix("/boxart.jpg");
        scored.push((
            score,
            ArtworkSearchResult {
                id: id.to_string(),
                title: title.to_string(),
                subtitle: Some(subtitle),
                wide_url: base_art.map(|b| format!("{b}/banner.png")),
                hero_url: base_art.map(|b| format!("{b}/background.jpg")),
                logo_url: None,
                icon_url: base_art.map(|b| format!("{b}/icon.png")),
                cover_url,
                source_label: source_label.to_string(),
            },
        ));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    Ok(scored.into_iter().take(limit).map(|(_, item)| item).collect())
}

fn parse_ps_store_response(
    json: &serde_json::Value,
    source_label: &str,
    limit: usize,
) -> Vec<ArtworkSearchResult> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();

    let Some(links) = json.get("links").and_then(|v| v.as_array()) else {
        return results;
    };

    for item in links {
        let Some(raw_name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let clean_name = raw_name
            .replace(['™', '®', '©'], "")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if clean_name.is_empty() {
            continue;
        }
        let Some(cover_url) = item
            .get("images")
            .and_then(|v| v.as_array())
            .and_then(|imgs| imgs.first())
            .and_then(|img| img.get("url"))
            .and_then(|u| u.as_str())
            .filter(|u| u.starts_with("https://"))
        else {
            continue;
        };
        if !seen.insert(clean_name.to_ascii_lowercase()) {
            continue;
        }
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(&clean_name)
            .to_string();
        let subtitle = item
            .get("playable_platform")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .filter(|s| !s.is_empty());

        results.push(ArtworkSearchResult {
            id,
            title: clean_name,
            subtitle,
            cover_url: cover_url.to_string(),
            wide_url: None,
            hero_url: None,
            logo_url: None,
            icon_url: None,
            source_label: source_label.to_string(),
        });
        if results.len() >= limit {
            break;
        }
    }

    results
}

/// Searches a recompiler's configured `ArtworkSource` for matching game titles and artwork URLs.
pub async fn search_artwork_source(
    source: &ArtworkSource,
    query: &str,
    limit: usize,
    steamgriddb_api_key: Option<&str>,
) -> Result<Vec<ArtworkSearchResult>, String> {
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return Err("Enter at least 2 characters to search for game artwork.".to_string());
    }
    let max_results = limit.clamp(1, 30);

    let client = reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client init failed: {e}"))?;

    match source.provider.as_str() {
        "libretro_thumbnails" => {
            let index_url = source
                .index_url
                .as_deref()
                .ok_or_else(|| "libretro_thumbnails source missing index_url".to_string())?;
            let base_url = source.base_url.as_deref().unwrap_or(index_url);
            let html = fetch_cached_text_index(&client, index_url, "libretro").await?;
            Ok(parse_libretro_html_index(
                &html,
                base_url,
                &source.label,
                trimmed,
                max_results,
            ))
        }
        "gametdb" => {
            let index_url = source
                .index_url
                .as_deref()
                .ok_or_else(|| "gametdb source missing index_url".to_string())?;
            let template = source
                .image_template
                .as_deref()
                .ok_or_else(|| "gametdb source missing image_template".to_string())?;
            let text = fetch_cached_text_index(&client, index_url, "gametdb").await?;
            Ok(parse_gametdb_index(
                &text,
                template,
                &source.label,
                trimmed,
                max_results,
            ))
        }
        "x360db" => {
            let index_url = source
                .index_url
                .as_deref()
                .ok_or_else(|| "x360db source missing index_url".to_string())?;
            let template = source
                .image_template
                .as_deref()
                .ok_or_else(|| "x360db source missing image_template".to_string())?;
            let text = fetch_cached_text_index(&client, index_url, "x360db").await?;
            parse_x360db_index(&text, template, &source.label, trimmed, max_results)
        }
        "ps_store" => {
            let tpl = source
                .search_url
                .as_deref()
                .ok_or_else(|| "ps_store source missing search_url".to_string())?;
            let url = tpl.replace("{query}", &urlencoding::encode(trimmed));
            let json: serde_json::Value = client
                .get(&url)
                .send()
                .await
                .map_err(|e| format!("PlayStation Store search failed: {e}"))?
                .error_for_status()
                .map_err(|e| format!("PlayStation Store rejected request: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Invalid PlayStation Store JSON: {e}"))?;
            Ok(parse_ps_store_response(&json, &source.label, max_results))
        }
        "titledb" => {
            let index_url = source
                .index_url
                .as_deref()
                .ok_or_else(|| "titledb source missing index_url".to_string())?;
            let text = fetch_cached_text_index(&client, index_url, "titledb").await?;
            let json: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("Invalid TitleDB JSON: {e}"))?;
            let map = json
                .as_object()
                .ok_or_else(|| "Unexpected TitleDB format (expected JSON object)".to_string())?;
            let mut scored: Vec<(i32, ArtworkSearchResult)> = Vec::new();
            let mut seen = HashSet::new();
            for (key, entry) in map {
                if entry.get("isDemo").and_then(|v| v.as_bool()).unwrap_or(false) {
                    continue;
                }
                let Some(title) = entry.get("name").and_then(|v| v.as_str()).map(str::trim) else {
                    continue;
                };
                let Some(icon_url) = entry
                    .get("iconUrl")
                    .and_then(|v| v.as_str())
                    .filter(|u| u.starts_with("https://"))
                else {
                    continue;
                };
                let Some(score) = score_title_match(title, "", trimmed) else {
                    continue;
                };
                if !seen.insert(title.to_ascii_lowercase()) {
                    continue;
                }
                let banner_url = entry
                    .get("bannerUrl")
                    .and_then(|v| v.as_str())
                    .filter(|u| u.starts_with("https://"))
                    .map(|s| s.to_string());
                let title_id = entry
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(key)
                    .to_string();
                scored.push((
                    score,
                    ArtworkSearchResult {
                        id: title_id.clone(),
                        title: title.to_string(),
                        subtitle: Some(title_id),
                        cover_url: icon_url.to_string(),
                        wide_url: banner_url.clone(),
                        hero_url: banner_url,
                        logo_url: None,
                        icon_url: Some(icon_url.to_string()),
                        source_label: source.label.clone(),
                    },
                ));
            }
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
            Ok(scored.into_iter().take(max_results).map(|(_, i)| i).collect())
        }
        "steamgriddb" => {
            let key = steamgriddb_api_key
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .ok_or_else(|| {
                    "SteamGridDB search requires an API key in Settings -> Steam.".to_string()
                })?;
            let url = format!(
                "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
                urlencoding::encode(trimmed)
            );
            let json: serde_json::Value = client
                .get(&url)
                .bearer_auth(key)
                .send()
                .await
                .map_err(|e| format!("SteamGridDB search failed: {e}"))?
                .error_for_status()
                .map_err(|e| format!("SteamGridDB rejected request: {e}"))?
                .json()
                .await
                .map_err(|e| format!("Invalid SteamGridDB JSON: {e}"))?;
            let mut results = Vec::new();
            if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
                for item in arr.iter().take(max_results.min(8)) {
                    let Some(gid) = item.get("id").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let Some(cover_url) = fetch_first_asset_url(
                        &client,
                        key,
                        &format!("grids/game/{gid}?dimensions=600x900"),
                    )
                    .await
                    else {
                        continue;
                    };
                    let hero_url =
                        fetch_first_asset_url(&client, key, &format!("heroes/game/{gid}")).await;
                    let logo_url =
                        fetch_first_asset_url(&client, key, &format!("logos/game/{gid}")).await;
                    let icon_url =
                        fetch_first_asset_url(&client, key, &format!("icons/game/{gid}")).await;
                    results.push(ArtworkSearchResult {
                        id: gid.to_string(),
                        title: name.to_string(),
                        subtitle: Some(format!("SteamGridDB #{gid}")),
                        cover_url,
                        wide_url: None,
                        hero_url,
                        logo_url,
                        icon_url,
                        source_label: source.label.clone(),
                    });
                }
            }
            Ok(results)
        }
        other => Err(format!("Unsupported artwork_source provider '{other}'")),
    }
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

    #[test]
    fn parses_libretro_html_index_and_ranks_usa_releases() {
        let html = r#"
<a href="../">../</a>
<a href="Banjo-Kazooie%20%28Europe%29%20%28Beta%29.png">Banjo-Kazooie (Europe) (Beta).png</a>
<a href="Banjo-Kazooie%20%28USA%29.png">Banjo-Kazooie (USA).png</a>
<a href="Super%20Mario%2064%20%28USA%29.png">Super Mario 64 (USA).png</a>
"#;
        let results = parse_libretro_html_index(
            html,
            "https://thumbnails.libretro.com/Nintendo%20-%20Nintendo%2064/Named_Boxarts/",
            "Libretro Thumbnails (N64)",
            "banjo",
            10,
        );
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].title, "Banjo-Kazooie");
        assert_eq!(results[0].subtitle.as_deref(), Some("USA"));
        assert_eq!(
            results[0].cover_url,
            "https://thumbnails.libretro.com/Nintendo%20-%20Nintendo%2064/Named_Boxarts/Banjo-Kazooie%20%28USA%29.png"
        );
    }

    #[test]
    fn parses_gametdb_ps3_and_switch_indexes_with_region_inference() {
        let text = "TITLES = https://www.gametdb.com\nBLUS30443 = Demon's Souls\nBLES00932 = Demon's Souls\nAP3RA = Hades\n";
        let ps3 = parse_gametdb_index(
            text,
            "https://art.gametdb.com/ps3/cover/{region}/{id}.jpg",
            "GameTDB (PS3)",
            "demon",
            10,
        );
        assert_eq!(ps3.len(), 2);
        assert_eq!(
            ps3[0].cover_url,
            "https://art.gametdb.com/ps3/cover/US/BLUS30443.jpg"
        );
        let sw = parse_gametdb_index(
            text,
            "https://art.gametdb.com/switch/cover/{region}/{id}.jpg",
            "GameTDB (Switch)",
            "hades",
            10,
        );
        assert_eq!(sw.len(), 1);
        assert_eq!(
            sw[0].cover_url,
            "https://art.gametdb.com/switch/cover/US/AP3RA.jpg"
        );
    }

    #[test]
    fn parses_x360db_and_derives_hero_banner_and_icon_urls() {
        let json = r#"[{"id":"4D5307E6","title":" Halo 3","release_date":"2007-09-25"}]"#;
        let res = parse_x360db_index(
            json,
            "https://raw.githubusercontent.com/xenia-manager/x360db/main/titles/{id}/artwork/boxart.jpg",
            "Xenia x360db",
            "halo",
            5,
        )
        .unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].title, "Halo 3");
        assert_eq!(
            res[0].hero_url.as_deref(),
            Some("https://raw.githubusercontent.com/xenia-manager/x360db/main/titles/4D5307E6/artwork/background.jpg")
        );
        assert_eq!(
            res[0].wide_url.as_deref(),
            Some("https://raw.githubusercontent.com/xenia-manager/x360db/main/titles/4D5307E6/artwork/banner.png")
        );
        assert_eq!(
            res[0].icon_url.as_deref(),
            Some("https://raw.githubusercontent.com/xenia-manager/x360db/main/titles/4D5307E6/artwork/icon.png")
        );
    }
}
