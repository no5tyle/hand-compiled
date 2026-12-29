pub mod config;
pub mod distro;
pub mod manifest;
pub mod runner;
pub mod steam_vdf;
pub mod sysctl;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

use crate::config::{load_config, save_config, LauncherConfig};
use crate::distro::{detect_environment, SystemEnvironment};
use crate::manifest::{
    load_library, parse_manifest_file, save_library, upsert_manifest_in_vec, RecompManifest,
};
use crate::runner::{launch_standalone_game, start_recompiler_job, JobManager};
use crate::steam_vdf::{
    discover_steam_profiles, inject_shortcut_into_vdf, SteamInjectResult, SteamShortcutRequest,
    SteamUserProfile,
};
use crate::sysctl::{apply_mmap_min_addr_zero, check_mmap_min_addr, MmapApplyResult, MmapStatus};

pub struct AppState {
    pub config: Mutex<LauncherConfig>,
    pub jobs: Arc<JobManager>,
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<LauncherConfig, String> {
    Ok(state.config.lock().await.clone())
}

#[tauri::command]
async fn update_config(
    state: State<'_, AppState>,
    new_config: LauncherConfig,
) -> Result<LauncherConfig, String> {
    save_config(&new_config)?;
    let mut guard = state.config.lock().await;
    *guard = new_config.clone();
    Ok(new_config)
}

#[tauri::command]
async fn get_system_environment(
    state: State<'_, AppState>,
) -> Result<SystemEnvironment, String> {
    let cfg = state.config.lock().await.clone();
    Ok(detect_environment(&cfg.distrobox_container))
}

#[tauri::command]
async fn get_library(state: State<'_, AppState>) -> Result<Vec<RecompManifest>, String> {
    let cfg = state.config.lock().await.clone();
    Ok(load_library(&cfg.library_dirs))
}

#[tauri::command]
async fn import_manifest_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<RecompManifest>, String> {
    let expanded = shellexpand::tilde(&path).into_owned();
    let manifest = parse_manifest_file(&PathBuf::from(expanded))?;
    let cfg = state.config.lock().await.clone();
    let mut library = load_library(&cfg.library_dirs);
    upsert_manifest_in_vec(&mut library, manifest);
    save_library(&library)?;
    Ok(library)
}

#[tauri::command]
async fn save_manifest_entry(
    state: State<'_, AppState>,
    manifest: RecompManifest,
) -> Result<Vec<RecompManifest>, String> {
    let cfg = state.config.lock().await.clone();
    let mut library = load_library(&cfg.library_dirs);
    upsert_manifest_in_vec(&mut library, manifest);
    save_library(&library)?;
    Ok(library)
}

#[tauri::command]
async fn remove_manifest_entry(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<RecompManifest>, String> {
    let cfg = state.config.lock().await.clone();
    let mut library = load_library(&cfg.library_dirs);
    library.retain(|m| m.id != id);
    save_library(&library)?;
    Ok(library)
}

#[tauri::command]
async fn run_recompiler(
    app: AppHandle,
    state: State<'_, AppState>,
    manifest_id: String,
    inputs: HashMap<String, String>,
) -> Result<String, String> {
    let cfg = state.config.lock().await.clone();
    let library = load_library(&cfg.library_dirs);
    let manifest = library
        .into_iter()
        .find(|m| m.id == manifest_id)
        .ok_or_else(|| format!("Recompiler manifest '{manifest_id}' not found"))?;
    let env_info = detect_environment(&cfg.distrobox_container);

    start_recompiler_job(
        app,
        Arc::clone(&state.jobs),
        manifest,
        inputs,
        env_info,
        cfg,
    )
    .await
}

#[tauri::command]
async fn launch_standalone(
    app: AppHandle,
    state: State<'_, AppState>,
    manifest_id: String,
    extra_args: Option<Vec<String>>,
) -> Result<String, String> {
    let cfg = state.config.lock().await.clone();
    let library = load_library(&cfg.library_dirs);
    let manifest = library
        .into_iter()
        .find(|m| m.id == manifest_id)
        .ok_or_else(|| format!("Standalone manifest '{manifest_id}' not found"))?;
    let env_info = detect_environment(&cfg.distrobox_container);

    launch_standalone_game(
        app,
        Arc::clone(&state.jobs),
        manifest,
        extra_args.unwrap_or_default(),
        env_info,
        cfg,
    )
    .await
}

#[tauri::command]
async fn cancel_job(state: State<'_, AppState>, job_id: String) -> Result<bool, String> {
    Ok(state.jobs.cancel(&job_id).await)
}

#[tauri::command]
async fn get_mmap_status() -> Result<MmapStatus, String> {
    Ok(check_mmap_min_addr())
}

#[tauri::command]
async fn fix_mmap_min_addr() -> Result<MmapApplyResult, String> {
    Ok(apply_mmap_min_addr_zero().await)
}

#[tauri::command]
async fn get_steam_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<SteamUserProfile>, String> {
    let cfg = state.config.lock().await.clone();
    Ok(discover_steam_profiles(cfg.steam_userdata_dir.as_deref()))
}

#[tauri::command]
async fn inject_steam_shortcut(
    state: State<'_, AppState>,
    request: SteamShortcutRequest,
) -> Result<SteamInjectResult, String> {
    let cfg = state.config.lock().await.clone();
    let profiles = discover_steam_profiles(cfg.steam_userdata_dir.as_deref());

    let selected = if let Some(ref uid) = request.steam_user_id {
        profiles.into_iter().find(|p| &p.user_id == uid)
    } else if let Some(ref pref) = cfg.preferred_steam_user_id {
        profiles
            .iter()
            .find(|p| &p.user_id == pref)
            .cloned()
            .or_else(|| profiles.into_iter().next())
    } else {
        profiles.into_iter().next()
    };

    let profile = selected.ok_or_else(|| {
        "No Steam userdata profile found. Check ~/.local/share/Steam/userdata or set a custom path in System Settings.".to_string()
    })?;

    inject_shortcut_into_vdf(
        &PathBuf::from(&profile.shortcuts_vdf_path),
        &profile.user_id,
        &request,
    )
    .map_err(|e| format!("Failed to update shortcuts.vdf: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_config = load_config();
    let state = AppState {
        config: Mutex::new(initial_config),
        jobs: Arc::new(JobManager::default()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            get_system_environment,
            get_library,
            import_manifest_file,
            save_manifest_entry,
            remove_manifest_entry,
            run_recompiler,
            launch_standalone,
            cancel_job,
            get_mmap_status,
            fix_mmap_min_addr,
            get_steam_profiles,
            inject_steam_shortcut,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Hand Compiled");
}
