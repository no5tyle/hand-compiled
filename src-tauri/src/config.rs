use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

impl Default for ThemePreference {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    /// UI color theme preference: system, light, or dark
    pub theme: ThemePreference,
    /// Whether advanced settings and technical details are visible by default
    pub show_advanced_settings: bool,
    /// Distrobox container name used when delegating builds on immutable distros (e.g., Bazzite/SteamOS)
    pub distrobox_container: String,
    /// Force Distrobox delegation even on mutable distros
    pub force_distrobox: bool,
    /// Directories scanned recursively for `recomplauncher.json` manifests
    pub library_dirs: Vec<String>,
    /// Default output directory for CLI recompilers like Switch2RECOMP
    pub default_output_dir: String,
    /// Root directory where standard user folders (roms, bios, keys, firmware, saves, mods) are scaffolded
    pub user_data_root: String,
    /// Optional custom Steam userdata directory override
    pub steam_userdata_dir: Option<String>,
    /// Preferred Steam user ID inside userdata/<id>/config/shortcuts.vdf (legacy single-select)
    pub preferred_steam_user_id: Option<String>,
    /// Selected Steam user IDs for multi-account shortcut injection
    #[serde(default)]
    pub preferred_steam_user_ids: Vec<String>,
    /// Optional SteamGridDB API key for fetching cover/hero/logo artwork
    pub steamgriddb_api_key: Option<String>,
    /// Remote catalog.json URL (defaults to official hand-compiled-catalog on GitHub)
    pub catalog_url: String,
    /// Start in fullscreen Big Picture mode
    pub big_picture_fullscreen: bool,
    /// Automatically check GitHub Releases for a newer AppImage on startup
    pub check_updates_on_launch: bool,
    /// Release branch/channel to check for updates ("main" for stable releases, or a branch name)
    pub update_channel: String,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        let data_dir = default_data_dir();
        let recomps_dir = data_dir.join("recomps");
        let output_dir = data_dir.join("compiled");
        let user_root = crate::storage::default_user_data_root();

        Self {
            theme: ThemePreference::System,
            show_advanced_settings: false,
            distrobox_container: "recomp-dev".to_string(),
            force_distrobox: false,
            library_dirs: vec![recomps_dir.to_string_lossy().to_string()],
            default_output_dir: output_dir.to_string_lossy().to_string(),
            user_data_root: user_root.to_string_lossy().to_string(),
            steam_userdata_dir: None,
            preferred_steam_user_id: None,
            preferred_steam_user_ids: Vec::new(),
            steamgriddb_api_key: None,
            catalog_url: crate::catalog::DEFAULT_CATALOG_URL.to_string(),
            big_picture_fullscreen: false,
            check_updates_on_launch: true,
            update_channel: "main".to_string(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("hand-compiled")
}

pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("hand-compiled")
}

pub fn config_file_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_config() -> LauncherConfig {
    let path = config_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<LauncherConfig>(&raw) {
            return cfg;
        }
    }
    let default_cfg = LauncherConfig::default();
    let _ = save_config(&default_cfg);
    default_cfg
}

pub fn save_config(cfg: &LauncherConfig) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(config_file_path(), json).map_err(|e| format!("Failed to write config: {e}"))?;
    Ok(())
}
