pub mod catalog;
pub mod config;
pub mod deps;
pub mod distro;
pub mod installer;
pub mod manifest;
pub mod nsp;
pub mod ports;
pub mod runner;
pub mod steam_grid;
pub mod steam_vdf;
pub mod storage;
pub mod sysctl;
pub mod updater;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tokio::sync::Mutex;

use crate::catalog::{
    load_cached_or_fallback_dependencies, load_cached_or_fallback_ports,
    load_cached_or_fallback_scores, sync_remote_catalog, CatalogSyncResult, GamePortRecipe,
    ScoresCatalog,
};
use crate::config::{load_config, save_config, LauncherConfig};
use crate::deps::{
    analyze_logs_for_missing_deps, run_dependency_preflight, DependencyDefinition,
    DependencyPreflightReport, LogDependencyHint,
};
use crate::distro::{detect_environment, is_big_picture_or_gaming_mode, SystemEnvironment};
use crate::installer::{check_all_tools_status, install_or_update_tool, ToolInstallStatus};
use crate::manifest::{
    load_library, parse_manifest_file, save_library, upsert_manifest_in_vec, ArtworkSource,
    RecompManifest,
};
use crate::nsp::detect_switch_prod_keys;
use crate::ports::{install_game_port, update_installed_recomp};
use crate::runner::{
    launch_standalone_game, start_recompiler_job, CompiledTargetMetadata, JobManager,
};
use crate::steam_grid::{
    fetch_steamgriddb_artwork, search_artwork_source, steam_grid_dir_from_vdf, ArtworkFetchResult,
    ArtworkSearchResult,
};
use crate::steam_vdf::{
    compute_steam_shortcut_appid, discover_steam_profiles, inject_shortcut_into_vdf,
    SteamInjectResult, SteamShortcutRequest, SteamUserProfile,
};
use crate::storage::{
    detect_prefilled_required_files, export_pr_log_file, resolve_folder_token,
    scaffold_user_directories, ExportedLogResult, ScaffoldedDirectories,
};
use crate::sysctl::{apply_mmap_min_addr_zero, check_mmap_min_addr, MmapApplyResult, MmapStatus};
use crate::updater::{
    check_for_app_update, current_app_version, download_and_install_update, list_update_channels,
    relaunch_current_app, UpdateChannelOption, UpdateCheckResult, UpdateInstallResult,
};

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
    let _ = scaffold_user_directories(&new_config.user_data_root);
    let mut guard = state.config.lock().await;
    *guard = new_config.clone();
    Ok(new_config)
}

#[tauri::command]
async fn get_user_directories(
    state: State<'_, AppState>,
) -> Result<ScaffoldedDirectories, String> {
    let cfg = state.config.lock().await.clone();
    scaffold_user_directories(&cfg.user_data_root)
}

#[tauri::command]
async fn resolve_user_folder_token(
    state: State<'_, AppState>,
    token_path: String,
) -> Result<String, String> {
    let cfg = state.config.lock().await.clone();
    let dirs = scaffold_user_directories(&cfg.user_data_root)?;
    Ok(resolve_folder_token(&token_path, &dirs)
        .to_string_lossy()
        .to_string())
}

#[tauri::command]
async fn detect_port_required_files(
    state: State<'_, AppState>,
    port_id: String,
) -> Result<HashMap<String, String>, String> {
    let cfg = state.config.lock().await.clone();
    let dirs = scaffold_user_directories(&cfg.user_data_root)?;
    let ports = load_cached_or_fallback_ports();
    let Some(port) = ports.into_iter().find(|p| p.id == port_id) else {
        return Ok(HashMap::new());
    };
    Ok(detect_prefilled_required_files(&port.required_files, &dirs))
}

#[tauri::command]
async fn detect_switch_keys(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let cfg = state.config.lock().await.clone();
    Ok(detect_switch_prod_keys(&cfg.user_data_root))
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
async fn sync_recompiler_catalog(
    state: State<'_, AppState>,
) -> Result<CatalogSyncResult, String> {
    let cfg = state.config.lock().await.clone();
    sync_remote_catalog(&cfg.catalog_url, &cfg.library_dirs).await
}

#[tauri::command]
async fn get_game_ports() -> Result<Vec<GamePortRecipe>, String> {
    Ok(load_cached_or_fallback_ports())
}

#[tauri::command]
async fn get_port_scores() -> Result<ScoresCatalog, String> {
    Ok(load_cached_or_fallback_scores())
}

#[tauri::command]
async fn get_dependency_registry() -> Result<HashMap<String, DependencyDefinition>, String> {
    Ok(load_cached_or_fallback_dependencies())
}

#[tauri::command]
async fn check_entry_dependencies(
    state: State<'_, AppState>,
    target_kind: String,
    entry_id: String,
) -> Result<DependencyPreflightReport, String> {
    let cfg = state.config.lock().await.clone();
    let env_info = detect_environment(&cfg.distrobox_container);
    let registry = load_cached_or_fallback_dependencies();

    let (deps, prefer_distrobox) = match target_kind.as_str() {
        "port" => {
            let ports = load_cached_or_fallback_ports();
            let port = ports
                .into_iter()
                .find(|p| p.id == entry_id)
                .ok_or_else(|| format!("Port '{entry_id}' not found"))?;
            let use_box = !port.dependencies.build.is_empty() || !port.dependencies.tools.is_empty();
            (port.dependencies, use_box)
        }
        "recompiler" => {
            let library = load_library(&cfg.library_dirs);
            let tool = library
                .into_iter()
                .find(|m| m.id == entry_id)
                .ok_or_else(|| format!("Recompiler '{entry_id}' not found"))?;
            let use_box = tool
                .recompiler
                .as_ref()
                .map(|r| r.prefer_distrobox)
                .unwrap_or(true);
            (tool.dependencies, use_box)
        }
        other => return Err(format!("Unsupported target_kind '{other}'")),
    };

    run_dependency_preflight(&deps, &registry, prefer_distrobox, &env_info, &cfg).await
}

#[tauri::command]
async fn diagnose_build_logs(lines: Vec<String>) -> Result<Vec<LogDependencyHint>, String> {
    let registry = load_cached_or_fallback_dependencies();
    Ok(analyze_logs_for_missing_deps(&lines, &registry))
}

#[derive(Debug, Clone, serde::Deserialize)]
struct ExportJobLogRequest {
    manifest_id: String,
    title: String,
    command_preview: String,
    via_distrobox: bool,
    container: Option<String>,
    exit_code: Option<i32>,
    duration_ms: Option<u64>,
    lines: Vec<String>,
}

#[tauri::command]
async fn export_job_log(
    state: State<'_, AppState>,
    request: ExportJobLogRequest,
) -> Result<ExportedLogResult, String> {
    let cfg = state.config.lock().await.clone();
    let dirs = scaffold_user_directories(&cfg.user_data_root)?;
    let env_info = detect_environment(&cfg.distrobox_container);
    export_pr_log_file(
        &PathBuf::from(&dirs.logs),
        &request.manifest_id,
        &request.title,
        &request.command_preview,
        &env_info.hardware_profile,
        &env_info.distro_name,
        env_info.is_immutable,
        request.via_distrobox,
        request.container.as_deref(),
        request.exit_code,
        request.duration_ms,
        &request.lines,
    )
}

#[tauri::command]
async fn install_port_recipe(
    app: AppHandle,
    state: State<'_, AppState>,
    port_id: String,
    user_asset_path: Option<String>,
    user_files: Option<HashMap<String, String>>,
    move_files: Option<bool>,
) -> Result<String, String> {
    let cfg = state.config.lock().await.clone();
    let ports = load_cached_or_fallback_ports();
    let recipe = ports
        .into_iter()
        .find(|p| p.id == port_id)
        .ok_or_else(|| format!("Port recipe '{port_id}' not found"))?;
    let env_info = detect_environment(&cfg.distrobox_container);

    install_game_port(
        app,
        recipe,
        user_asset_path,
        user_files.unwrap_or_default(),
        move_files.unwrap_or(false),
        env_info,
        cfg,
    )
    .await
}

#[tauri::command]
async fn update_recomp_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    manifest_id: String,
) -> Result<String, String> {
    let cfg = state.config.lock().await.clone();
    let library = load_library(&cfg.library_dirs);
    let manifest = library
        .into_iter()
        .find(|m| m.id == manifest_id)
        .ok_or_else(|| format!("Installed recomp '{manifest_id}' not found in library."))?;
    let env_info = detect_environment(&cfg.distrobox_container);
    update_installed_recomp(app, manifest, env_info, cfg).await
}

#[tauri::command]
async fn get_tool_statuses(
    state: State<'_, AppState>,
) -> Result<HashMap<String, ToolInstallStatus>, String> {
    let cfg = state.config.lock().await.clone();
    let library = load_library(&cfg.library_dirs);
    Ok(check_all_tools_status(&library))
}

#[tauri::command]
async fn install_recompiler_tool(
    app: AppHandle,
    state: State<'_, AppState>,
    manifest_id: String,
) -> Result<String, String> {
    let cfg = state.config.lock().await.clone();
    let library = load_library(&cfg.library_dirs);
    let manifest = library
        .into_iter()
        .find(|m| m.id == manifest_id)
        .ok_or_else(|| format!("Recompiler '{manifest_id}' not found"))?;
    let env_info = detect_environment(&cfg.distrobox_container);

    install_or_update_tool(app, Arc::clone(&state.jobs), manifest, env_info, cfg).await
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
    target_game: Option<CompiledTargetMetadata>,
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
        target_game,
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
        "No Steam userdata profile found. Check ~/.local/share/Steam/userdata or set a custom path in Settings -> Advanced.".to_string()
    })?;

    let resolved_request =
        steam_grid::resolve_shortcut_artwork(&request, cfg.steamgriddb_api_key.as_deref()).await;

    inject_shortcut_into_vdf(
        &PathBuf::from(&profile.shortcuts_vdf_path),
        &profile.user_id,
        &resolved_request,
    )
    .map_err(|e| format!("Failed to update shortcuts.vdf: {e}"))
}

#[tauri::command]
async fn list_scaffolded_entries_cmd(
    state: State<'_, AppState>,
    default_dir: String,
    kind: String,
    extensions: Option<Vec<String>>,
) -> Result<Vec<crate::storage::ScaffoldedEntry>, String> {
    let cfg = state.config.lock().await.clone();
    let root = PathBuf::from(shellexpand::tilde(&cfg.user_data_root).into_owned());
    let dirs = scaffold_user_directories(&cfg.user_data_root).unwrap_or_else(|_| ScaffoldedDirectories {
        root: root.to_string_lossy().to_string(),
        roms: root.join("roms").to_string_lossy().to_string(),
        bios: root.join("bios").to_string_lossy().to_string(),
        keys: root.join("keys").to_string_lossy().to_string(),
        firmware: root.join("firmware").to_string_lossy().to_string(),
        saves: root.join("saves").to_string_lossy().to_string(),
        mods: root.join("mods").to_string_lossy().to_string(),
        logs: root.join("logs").to_string_lossy().to_string(),
        tokens: HashMap::new(),
    });
    Ok(crate::storage::list_scaffolded_entries(
        &default_dir,
        &kind,
        &extensions.unwrap_or_default(),
        &dirs,
    ))
}

#[tauri::command]
fn get_self_app_path() -> Result<String, String> {
    if let Ok(appimage) = std::env::var("APPIMAGE") {
        let trimmed = appimage.trim();
        if !trimmed.is_empty() && PathBuf::from(trimmed).exists() {
            return Ok(trimmed.to_string());
        }
    }
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| format!("Failed to locate Hand Compiled executable: {e}"))
}

#[tauri::command]
async fn search_recompiler_artwork(
    state: State<'_, AppState>,
    source: ArtworkSource,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<ArtworkSearchResult>, String> {
    let cfg = state.config.lock().await.clone();
    search_artwork_source(
        &source,
        &query,
        limit.unwrap_or(18),
        cfg.steamgriddb_api_key.as_deref(),
    )
    .await
}

#[tauri::command]
async fn fetch_game_artwork(
    state: State<'_, AppState>,
    manifest_id: String,
    search_title: Option<String>,
    also_inject_steam_grid: Option<bool>,
) -> Result<ArtworkFetchResult, String> {
    let cfg = state.config.lock().await.clone();
    let api_key = cfg.steamgriddb_api_key.as_deref().unwrap_or("");
    let mut library = load_library(&cfg.library_dirs);
    let idx = library
        .iter()
        .position(|m| m.id == manifest_id)
        .ok_or_else(|| format!("Game '{manifest_id}' not found"))?;

    let query = search_title
        .filter(|s| !s.trim().is_empty())
        .or_else(|| library[idx].game_title.clone())
        .unwrap_or_else(|| library[idx].name.clone());

    let steam_target = if also_inject_steam_grid.unwrap_or(true) {
        let profiles = discover_steam_profiles(cfg.steam_userdata_dir.as_deref());
        let profile = cfg
            .preferred_steam_user_id
            .as_ref()
            .and_then(|pref| profiles.iter().find(|p| &p.user_id == pref))
            .or_else(|| profiles.first());

        profile.and_then(|p| {
            let grid_dir = steam_grid_dir_from_vdf(&PathBuf::from(&p.shortcuts_vdf_path))?;
            let exe_raw = library[idx]
                .standalone
                .as_ref()
                .map(|s| shellexpand::tilde(&s.binary_path).into_owned())?;
            let quoted = format!("\"{}\"", exe_raw.trim_matches('"'));
            let app_id = compute_steam_shortcut_appid(&quoted, &library[idx].name);
            Some((grid_dir, app_id))
        })
    } else {
        None
    };

    let result = fetch_steamgriddb_artwork(api_key, &manifest_id, &query, steam_target).await?;

    if result.local_cover_path.is_some() {
        library[idx].cover_art = result.local_cover_path.clone();
    }
    if result.local_hero_path.is_some() {
        library[idx].hero_art = result.local_hero_path.clone();
    }
    if result.local_logo_path.is_some() {
        library[idx].logo_art = result.local_logo_path.clone();
    }
    if result.local_icon_path.is_some() {
        library[idx].icon = result.local_icon_path.clone();
    }
    let _ = save_library(&library);

    Ok(result)
}

#[tauri::command]
async fn get_app_version() -> Result<String, String> {
    Ok(current_app_version())
}

#[tauri::command]
async fn list_app_update_channels() -> Result<Vec<UpdateChannelOption>, String> {
    list_update_channels().await
}

#[tauri::command]
async fn check_app_update(
    state: State<'_, AppState>,
    channel: Option<String>,
) -> Result<UpdateCheckResult, String> {
    let target = match channel.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(c) => c,
        None => state.config.lock().await.update_channel.clone(),
    };
    check_for_app_update(&target).await
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    info: UpdateCheckResult,
) -> Result<UpdateInstallResult, String> {
    download_and_install_update(&app, &info).await
}

#[tauri::command]
async fn relaunch_app(app: AppHandle) -> Result<(), String> {
    relaunch_current_app(&app)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_config = load_config();
    let start_fullscreen =
        initial_config.big_picture_fullscreen || is_big_picture_or_gaming_mode();
    // Automatically scaffold ~/HandCompiled/{roms,bios,keys,firmware,saves,mods} on first launch/install
    let _ = scaffold_user_directories(&initial_config.user_data_root);
    let state = AppState {
        config: Mutex::new(initial_config),
        jobs: Arc::new(JobManager::default()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            if start_fullscreen {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.maximize();
                    let _ = window.set_fullscreen(true);
                }
            }
            Ok(())
        })
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            get_user_directories,
            resolve_user_folder_token,
            detect_port_required_files,
            detect_switch_keys,
            get_system_environment,
            get_library,
            sync_recompiler_catalog,
            get_game_ports,
            get_port_scores,
            get_dependency_registry,
            check_entry_dependencies,
            diagnose_build_logs,
            export_job_log,
            install_port_recipe,
            update_recomp_entry,
            get_tool_statuses,
            install_recompiler_tool,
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
            list_scaffolded_entries_cmd,
            get_self_app_path,
            search_recompiler_artwork,
            fetch_game_artwork,
            get_app_version,
            list_app_update_channels,
            check_app_update,
            install_app_update,
            relaunch_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Hand Compiled");
}
