use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::config::default_data_dir;
use crate::manifest::{
    load_library, save_library, upsert_manifest_in_vec, RecompManifest, RecompMode,
};

pub const DEFAULT_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/no5tyle/hand-compiled-catalog/main/catalog.json";

const FALLBACK_CATALOG_JSON: &str = include_str!("../resources/catalog.fallback.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteCatalog {
    pub catalog_version: u32,
    #[serde(default)]
    pub repository: Option<String>,
    pub recompilers: Vec<RecompManifest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSyncResult {
    pub source_url: String,
    pub recompiler_count: usize,
    pub updated_library: Vec<RecompManifest>,
}

pub fn catalog_cache_path() -> PathBuf {
    default_data_dir().join("catalog-cache.json")
}

/// Parses the bundled offline fallback `catalog.fallback.json` shipped inside the binary.
pub fn bundled_fallback_recompilers() -> Vec<RecompManifest> {
    serde_json::from_str::<RemoteCatalog>(FALLBACK_CATALOG_JSON)
        .map(|c| c.recompilers)
        .unwrap_or_default()
}

/// Loads recompilers from the local disk cache if present, otherwise falls back to the
/// bundled offline snapshot so handhelds always work without internet access.
pub fn load_cached_or_fallback_recompilers() -> Vec<RecompManifest> {
    let cache_path = catalog_cache_path();
    if let Ok(raw) = fs::read_to_string(&cache_path) {
        if let Ok(parsed) = serde_json::from_str::<RemoteCatalog>(&raw) {
            if !parsed.recompilers.is_empty() {
                return parsed.recompilers;
            }
        }
    }
    bundled_fallback_recompilers()
}

/// Merges remote catalog recompiler definitions into an existing library, updating
/// catalog-managed entries while preserving user standalone games and custom tools.
pub fn merge_catalog_into_library(
    library: &mut Vec<RecompManifest>,
    catalog_recompilers: Vec<RecompManifest>,
) -> usize {
    let mut count = 0;
    for entry in catalog_recompilers {
        if entry.mode != RecompMode::CliRecompiler {
            continue;
        }
        upsert_manifest_in_vec(library, entry);
        count += 1;
    }
    count
}

/// Downloads `catalog.json` from the configured GitHub registry URL, caches it locally,
/// merges it into the persisted library, and returns the updated library.
pub async fn sync_remote_catalog(
    catalog_url: &str,
    scan_dirs: &[String],
) -> Result<CatalogSyncResult, String> {
    let url = if catalog_url.trim().is_empty() {
        DEFAULT_CATALOG_URL
    } else {
        catalog_url.trim()
    };

    if !url.starts_with("https://") && !url.starts_with("http://localhost") {
        return Err("Catalog URL must use HTTPS.".to_string());
    }

    let client = reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client init failed: {e}"))?;

    let raw = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch catalog from {url}: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Catalog server returned an error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read catalog response: {e}"))?;

    let parsed: RemoteCatalog = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid catalog.json format: {e}"))?;

    if parsed.recompilers.is_empty() {
        return Err("Remote catalog contained zero recompiler entries.".to_string());
    }

    // Write local offline cache atomically
    let cache_path = catalog_cache_path();
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = cache_path.with_extension("json.tmp");
    if fs::write(&tmp, &raw).is_ok() {
        let _ = fs::rename(&tmp, &cache_path);
    }

    let mut library = load_library(scan_dirs);
    let recompiler_count = merge_catalog_into_library(&mut library, parsed.recompilers);
    save_library(&library)?;

    Ok(CatalogSyncResult {
        source_url: url.to_string(),
        recompiler_count,
        updated_library: library,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::StandaloneConfig;
    use std::collections::HashMap;

    #[test]
    fn bundled_fallback_catalog_parses_all_handheld_consoles() {
        let tools = bundled_fallback_recompilers();
        assert!(tools.len() >= 9);
        let platforms: Vec<&str> = tools.iter().map(|t| t.platform.as_str()).collect();
        for expected in ["Switch", "PSP", "PS1", "PS2", "PS3", "PS4", "N64", "GameCube", "Xbox 360"]
        {
            assert!(platforms.contains(&expected), "Missing {expected}");
        }
    }

    #[test]
    fn merging_catalog_preserves_user_standalone_games() {
        let mut lib = vec![RecompManifest {
            schema_version: 1,
            id: "my-local-game".to_string(),
            name: "My Local Game".to_string(),
            game_title: None,
            platform: "N64".to_string(),
            version: "1.0.0".to_string(),
            description: "User game".to_string(),
            author: None,
            repo_url: None,
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::Standalone,
            requires_mmap_min_addr_zero: false,
            tags: vec![],
            standalone: Some(StandaloneConfig {
                binary_path: "/games/mygame".to_string(),
                working_dir: None,
                launch_args: vec![],
                env: HashMap::new(),
                build_command: None,
                build_args: vec![],
            }),
            recompiler: None,
            manifest_path: None,
        }];

        let added = merge_catalog_into_library(&mut lib, bundled_fallback_recompilers());
        assert!(added >= 9);
        assert!(lib.iter().any(|m| m.id == "my-local-game"));
        assert!(lib.iter().any(|m| m.id == "switch2recomp"));
    }
}
