use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::config::default_data_dir;
use crate::deps::{DependencyDefinition, EntryDependencies};
use crate::manifest::{
    load_library, save_library, upsert_manifest_in_vec, RecompManifest, RecompMode, UpdateSpec,
};

pub const DEFAULT_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/no5tyle/hand-compiled-catalog/main/catalog.json";
pub const DEFAULT_PORTAL_URL: &str = "https://no5tyle.github.io/hand-compiled-catalog/";

const FALLBACK_CATALOG_JSON: &str = include_str!("../resources/catalog.fallback.json");
const FALLBACK_SCORES_JSON: &str = include_str!("../resources/scores.fallback.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceReport {
    pub hardware: String,
    pub os: String,
    #[serde(default)]
    pub gpu: Option<String>,
    pub rating: String,
    #[serde(default)]
    pub fps_avg: Option<u32>,
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub tdp_watts: Option<u32>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub verified_version: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareScoreSummary {
    pub tier: String,
    pub score: u32,
    pub report_count: usize,
    #[serde(default)]
    pub avg_fps: Option<u32>,
    #[serde(default)]
    pub avg_tdp_watts: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortScoreSummary {
    pub port_id: String,
    pub tier: String,
    pub score: u32,
    pub report_count: usize,
    #[serde(default)]
    pub avg_fps: Option<u32>,
    #[serde(default)]
    pub avg_tdp_watts: Option<u32>,
    #[serde(default)]
    pub by_hardware: HashMap<String, HardwareScoreSummary>,
    #[serde(default)]
    pub reports: Vec<PerformanceReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoresCatalog {
    #[serde(default = "default_one")]
    pub scores_version: u32,
    #[serde(default)]
    pub portal_url: Option<String>,
    #[serde(default)]
    pub ports: HashMap<String, PortScoreSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PortInstallStrategy {
    GithubRelease,
    GithubReleaseFlatpak,
    WindowsProton,
    BuildRecipe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortRequiredFile {
    pub id: String,
    pub label: String,
    pub kind: String, // "file" | "directory"
    pub default_dir: String, // e.g. "$ROMS/switch", "$KEYS", "$FIRMWARE/switch", "$BIOS"
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub target_filename: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub help_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortAssetPrompt {
    pub label: String,
    pub kind: String, // "file" | "directory"
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub target_filename: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub help_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortInstallSpec {
    pub strategy: PortInstallStrategy,
    #[serde(default)]
    pub asset_pattern: Option<String>,
    #[serde(default)]
    pub binary_hint: Option<String>,
    #[serde(default)]
    pub flatpak_app_id: Option<String>,
    #[serde(default)]
    pub build_steps: Vec<String>,
    #[serde(default)]
    pub launch_args: Vec<String>,
    #[serde(default)]
    pub prepare_args: Vec<String>,
    #[serde(default)]
    pub self_unpacks: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GamePortRecipe {
    #[serde(default = "default_one")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub game_title: String,
    pub platform: String,
    #[serde(default)]
    pub author: Option<String>,
    pub description: String,
    pub repo_url: String,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub requires_mmap_min_addr_zero: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub dependencies: EntryDependencies,
    #[serde(default)]
    pub required_files: Vec<PortRequiredFile>,
    #[serde(default)]
    pub asset_prompt: Option<PortAssetPrompt>,
    pub install: PortInstallSpec,
    #[serde(default)]
    pub update: Option<UpdateSpec>,
}

fn default_one() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteCatalog {
    pub catalog_version: u32,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub dependencies: HashMap<String, DependencyDefinition>,
    #[serde(default)]
    pub recompilers: Vec<RecompManifest>,
    #[serde(default)]
    pub ports: Vec<GamePortRecipe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSyncResult {
    pub source_url: String,
    pub recompiler_count: usize,
    pub port_count: usize,
    pub updated_library: Vec<RecompManifest>,
    pub updated_ports: Vec<GamePortRecipe>,
    pub updated_scores: ScoresCatalog,
    #[serde(default)]
    pub updated_dependencies: HashMap<String, DependencyDefinition>,
}

pub fn catalog_cache_path() -> PathBuf {
    default_data_dir().join("catalog-cache.json")
}

pub fn scores_cache_path() -> PathBuf {
    default_data_dir().join("scores-cache.json")
}

pub fn bundled_fallback_scores() -> ScoresCatalog {
    serde_json::from_str::<ScoresCatalog>(FALLBACK_SCORES_JSON).unwrap_or(ScoresCatalog {
        scores_version: 1,
        portal_url: Some(DEFAULT_PORTAL_URL.to_string()),
        ports: HashMap::new(),
    })
}

pub fn load_cached_or_fallback_scores() -> ScoresCatalog {
    let cache_path = scores_cache_path();
    if let Ok(raw) = fs::read_to_string(&cache_path) {
        if let Ok(parsed) = serde_json::from_str::<ScoresCatalog>(&raw) {
            if !parsed.ports.is_empty() {
                return parsed;
            }
        }
    }
    bundled_fallback_scores()
}

fn derive_scores_url(catalog_url: &str) -> Option<String> {
    if let Some(prefix) = catalog_url.strip_suffix("catalog.json") {
        Some(format!("{prefix}scores.json"))
    } else {
        None
    }
}

fn parse_fallback_catalog() -> RemoteCatalog {
    serde_json::from_str::<RemoteCatalog>(FALLBACK_CATALOG_JSON).unwrap_or(RemoteCatalog {
        catalog_version: 3,
        repository: None,
        dependencies: HashMap::new(),
        recompilers: Vec::new(),
        ports: Vec::new(),
    })
}

fn load_cached_or_fallback_catalog() -> RemoteCatalog {
    let cache_path = catalog_cache_path();
    if let Ok(raw) = fs::read_to_string(&cache_path) {
        if let Ok(parsed) = serde_json::from_str::<RemoteCatalog>(&raw) {
            if !parsed.recompilers.is_empty() || !parsed.ports.is_empty() {
                return parsed;
            }
        }
    }
    parse_fallback_catalog()
}

pub fn bundled_fallback_recompilers() -> Vec<RecompManifest> {
    parse_fallback_catalog().recompilers
}

pub fn bundled_fallback_ports() -> Vec<GamePortRecipe> {
    parse_fallback_catalog().ports
}

pub fn bundled_fallback_dependencies() -> HashMap<String, DependencyDefinition> {
    parse_fallback_catalog().dependencies
}

pub fn load_cached_or_fallback_dependencies() -> HashMap<String, DependencyDefinition> {
    let cat = load_cached_or_fallback_catalog();
    if cat.dependencies.is_empty() {
        bundled_fallback_dependencies()
    } else {
        cat.dependencies
    }
}

pub fn load_cached_or_fallback_recompilers() -> Vec<RecompManifest> {
    let cat = load_cached_or_fallback_catalog();
    if cat.recompilers.is_empty() {
        bundled_fallback_recompilers()
    } else {
        cat.recompilers
    }
}

pub fn load_cached_or_fallback_ports() -> Vec<GamePortRecipe> {
    let cat = load_cached_or_fallback_catalog();
    if cat.ports.is_empty() {
        bundled_fallback_ports()
    } else {
        cat.ports
    }
}

pub fn merge_catalog_into_library(
    library: &mut Vec<RecompManifest>,
    catalog_recompilers: Vec<RecompManifest>,
) -> usize {
    let incoming_ids: std::collections::HashSet<String> = catalog_recompilers
        .iter()
        .filter(|e| e.mode == RecompMode::CliRecompiler)
        .map(|e| e.id.clone())
        .collect();

    // Remove previously-synced catalog recompilers that are no longer in the catalog,
    // while preserving user-created custom tools (version == "custom") and all standalone games.
    library.retain(|m| {
        m.mode != RecompMode::CliRecompiler
            || m.version == "custom"
            || incoming_ids.contains(&m.id)
    });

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

    if parsed.recompilers.is_empty() && parsed.ports.is_empty() {
        return Err("Remote catalog contained zero entries.".to_string());
    }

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

    let updated_ports = if parsed.ports.is_empty() {
        bundled_fallback_ports()
    } else {
        parsed.ports
    };
    let port_count = updated_ports.len();

    // Best-effort sync of sibling scores.json alongside catalog.json
    let updated_scores = if let Some(scores_url) = derive_scores_url(url) {
        match client.get(&scores_url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(scores_raw) => match serde_json::from_str::<ScoresCatalog>(&scores_raw) {
                    Ok(parsed_scores) => {
                        let sc_path = scores_cache_path();
                        if let Some(parent) = sc_path.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let tmp = sc_path.with_extension("json.tmp");
                        if fs::write(&tmp, &scores_raw).is_ok() {
                            let _ = fs::rename(&tmp, &sc_path);
                        }
                        parsed_scores
                    }
                    Err(_) => load_cached_or_fallback_scores(),
                },
                Err(_) => load_cached_or_fallback_scores(),
            },
            _ => load_cached_or_fallback_scores(),
        }
    } else {
        load_cached_or_fallback_scores()
    };

    let updated_dependencies = if parsed.dependencies.is_empty() {
        bundled_fallback_dependencies()
    } else {
        parsed.dependencies
    };

    Ok(CatalogSyncResult {
        source_url: url.to_string(),
        recompiler_count,
        port_count,
        updated_library: library,
        updated_ports,
        updated_scores,
        updated_dependencies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::StandaloneConfig;
    use std::collections::HashMap;

    #[test]
    fn bundled_fallback_catalog_parses_all_handheld_consoles_and_ports() {
        let tools = bundled_fallback_recompilers();
        assert!(tools.len() >= 9);
        let platforms: Vec<&str> = tools.iter().map(|t| t.platform.as_str()).collect();
        for expected in ["Switch", "PSP", "PS1", "PS2", "PS3", "PS4", "N64", "GameCube", "Xbox 360"]
        {
            assert!(platforms.contains(&expected), "Missing {expected}");
        }

        let ports = bundled_fallback_ports();
        assert!(ports.len() >= 20);
        assert!(ports.iter().any(|p| p.id == "zelda64-recompiled"));
        assert!(ports.iter().any(|p| p.id == "opengoal-jak"));

        let scores = bundled_fallback_scores();
        assert_eq!(scores.scores_version, 1);

        // Verify ScoresCatalog deserialization against an in-memory unit-test fixture
        let fixture: ScoresCatalog = serde_json::from_str(
            r#"{
                "scores_version": 1,
                "portal_url": "https://no5tyle.github.io/hand-compiled-catalog/",
                "ports": {
                    "zelda64-recompiled": {
                        "port_id": "zelda64-recompiled",
                        "tier": "platinum",
                        "score": 100,
                        "report_count": 1,
                        "avg_fps": 60,
                        "avg_tdp_watts": 8,
                        "by_hardware": {},
                        "reports": []
                    }
                }
            }"#,
        )
        .unwrap();
        assert_eq!(fixture.ports["zelda64-recompiled"].tier, "platinum");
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
            artwork_source: None,
            update: None,
            dependencies: EntryDependencies::default(),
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
