use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{oneshot, Mutex};
use uuid::Uuid;

use crate::config::LauncherConfig;
use crate::distro::{
    check_distrobox_container, sanitize_tokio_command, SystemEnvironment, DEFAULT_DISTROBOX_IMAGE,
};
use crate::manifest::{
    discover_compiled_binary, load_library, normalize_recompiler_inputs, render_args_template,
    render_string_template, save_library, upsert_manifest_in_vec, write_generated_manifest,
    RecompManifest, RecompMode,
};
use crate::nsp::{
    build_nsp_extract_and_recomp_script, detect_switch_prod_keys, is_nsp_path,
};

pub const EVENT_JOB_STARTED: &str = "recomp:job-started";
pub const EVENT_JOB_LOG: &str = "recomp:log";
pub const EVENT_JOB_FINISHED: &str = "recomp:job-finished";
pub const EVENT_LIBRARY_UPDATED: &str = "recomp:library-updated";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobStartedEvent {
    pub job_id: String,
    pub manifest_id: String,
    pub title: String,
    pub command_preview: String,
    pub via_distrobox: bool,
    pub container: Option<String>,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobLogEvent {
    pub job_id: String,
    pub stream: String, // "stdout" | "stderr" | "system"
    pub line: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobFinishedEvent {
    pub job_id: String,
    pub manifest_id: String,
    pub exit_code: Option<i32>,
    pub success: bool,
    pub cancelled: bool,
    pub duration_ms: u64,
    pub output_binary: Option<String>,
    pub registered_manifest: Option<RecompManifest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionPlan {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<String>,
    pub env: HashMap<String, String>,
    pub via_distrobox: bool,
    pub container: Option<String>,
    pub preview: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompiledTargetMetadata {
    #[serde(default)]
    pub game_name: Option<String>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub hero_art: Option<String>,
    #[serde(default)]
    pub logo_art: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
struct PostCompileContext {
    source_manifest: RecompManifest,
    output_dir: Option<String>,
    library_dirs: Vec<String>,
    target_game: Option<CompiledTargetMetadata>,
}

#[derive(Default)]
pub struct JobManager {
    cancel_handles: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
}

impl JobManager {
    pub async fn cancel(&self, job_id: &str) -> bool {
        let mut map = self.cancel_handles.lock().await;
        if let Some(tx) = map.remove(job_id) {
            let _ = tx.send(());
            true
        } else {
            false
        }
    }

    pub async fn list_active(&self) -> Vec<String> {
        let map = self.cancel_handles.lock().await;
        map.keys().cloned().collect()
    }
}

/// Pure function deciding whether to run directly on the host or delegate to Distrobox
/// on immutable Linux distros (Bazzite, SteamOS, Fedora Atomic, etc.).
pub fn build_execution_plan(
    program: &str,
    args: &[String],
    working_dir: Option<&str>,
    env: HashMap<String, String>,
    prefer_distrobox: bool,
    env_info: &SystemEnvironment,
    cfg: &LauncherConfig,
) -> ExecutionPlan {
    let should_use_distrobox =
        prefer_distrobox && (env_info.is_immutable || cfg.force_distrobox);

    let expanded_wd = working_dir.map(|wd| shellexpand::tilde(wd).into_owned());

    // Resolve relative `./binary` paths against `working_dir` so `posix_spawn` on Linux
    // and `distrobox enter` always execute the exact binary inside the tool directory.
    let expanded_program = {
        let tilde_prog = shellexpand::tilde(program).into_owned();
        if (tilde_prog.starts_with("./") || tilde_prog.starts_with("../"))
            && expanded_wd.as_deref().is_some_and(|wd| !wd.is_empty())
        {
            std::path::Path::new(expanded_wd.as_deref().unwrap())
                .join(tilde_prog.trim_start_matches("./"))
                .to_string_lossy()
                .to_string()
        } else {
            tilde_prog
        }
    };

    if should_use_distrobox && !cfg.distrobox_container.trim().is_empty() {
        let container = cfg.distrobox_container.trim().to_string();
        let mut db_args = vec![
            "enter".to_string(),
            "--no-tty".to_string(),
            container.clone(),
            "--".to_string(),
            expanded_program.clone(),
        ];
        db_args.extend(args.iter().cloned());

        let preview = format!(
            "distrobox enter --no-tty {} -- {} {}",
            container,
            expanded_program,
            shell_preview_args(args)
        )
        .trim()
        .to_string();

        ExecutionPlan {
            program: "distrobox".to_string(),
            args: db_args,
            working_dir: expanded_wd,
            env,
            via_distrobox: true,
            container: Some(container),
            preview,
        }
    } else {
        let preview = format!("{} {}", expanded_program, shell_preview_args(args))
            .trim()
            .to_string();

        ExecutionPlan {
            program: expanded_program,
            args: args.to_vec(),
            working_dir: expanded_wd,
            env,
            via_distrobox: false,
            container: None,
            preview,
        }
    }
}

fn shell_preview_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.contains('\n') {
                "\"<shell script>\"".to_string()
            } else if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ensures the configured Distrobox container exists before `distrobox enter` is invoked.
/// If missing, streams `distrobox create --name <container> --image <image> --yes` live
/// to the Console so immutable OS users (Bazzite / SteamOS) never hit an interactive `[Y/n]` prompt.
pub async fn ensure_distrobox_container_ready(
    app: &AppHandle,
    job_id: &str,
    container: &str,
) -> Result<(), String> {
    let (has_db, exists) = check_distrobox_container(container);
    if !has_db {
        return Err(
            "Distrobox is not installed on this system. Install distrobox or disable Distrobox delegation in Settings -> Advanced."
                .to_string(),
        );
    }
    if exists {
        return Ok(());
    }

    let emit_sys = |line: String| {
        let _ = app.emit(
            EVENT_JOB_LOG,
            JobLogEvent {
                job_id: job_id.to_string(),
                stream: "system".to_string(),
                line,
                timestamp: Utc::now().to_rfc3339(),
            },
        );
    };

    emit_sys(format!(
        "Distrobox container '{container}' not found — creating it from {DEFAULT_DISTROBOX_IMAGE} (first run may take 1–2 minutes)..."
    ));
    emit_sys(format!(
        "$ distrobox create --name {container} --image {DEFAULT_DISTROBOX_IMAGE} --yes"
    ));

    let mut create_cmd = Command::new("distrobox");
    sanitize_tokio_command(&mut create_cmd);
    create_cmd
        .args([
            "create",
            "--name",
            container,
            "--image",
            DEFAULT_DISTROBOX_IMAGE,
            "--yes",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = create_cmd
        .spawn()
        .map_err(|e| format!("Failed to start 'distrobox create': {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let stdout_task = stdout.map(|out| {
        let app_clone = app.clone();
        let jid = job_id.to_string();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app_clone.emit(
                    EVENT_JOB_LOG,
                    JobLogEvent {
                        job_id: jid.clone(),
                        stream: "stdout".to_string(),
                        line,
                        timestamp: Utc::now().to_rfc3339(),
                    },
                );
            }
        })
    });

    let stderr_task = stderr.map(|err| {
        let app_clone = app.clone();
        let jid = job_id.to_string();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app_clone.emit(
                    EVENT_JOB_LOG,
                    JobLogEvent {
                        job_id: jid.clone(),
                        stream: "stderr".to_string(),
                        line,
                        timestamp: Utc::now().to_rfc3339(),
                    },
                );
            }
        })
    });

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Error waiting for 'distrobox create': {e}"))?;

    if let Some(t) = stdout_task {
        let _ = t.await;
    }
    if let Some(t) = stderr_task {
        let _ = t.await;
    }

    if !status.success() {
        return Err(format!(
            "Failed to create Distrobox container '{container}' (exit code {:?}).",
            status.code()
        ));
    }

    emit_sys(format!(
        "Distrobox container '{container}' created successfully. Continuing..."
    ));
    Ok(())
}

/// Start a CLI recompiler job (e.g., Switch2RECOMP) and stream stdout/stderr to the Tauri UI.
/// On exit code 0, automatically discovers the compiled binary, generates `recomplauncher.json`,
/// and registers it in the Library.
pub async fn start_recompiler_job(
    app: AppHandle,
    jobs: Arc<JobManager>,
    manifest: RecompManifest,
    inputs: HashMap<String, String>,
    target_game: Option<CompiledTargetMetadata>,
    env_info: SystemEnvironment,
    cfg: LauncherConfig,
) -> Result<String, String> {
    if manifest.mode != RecompMode::CliRecompiler {
        return Err("Manifest is not a CLI recompiler entry".to_string());
    }
    let recomp = manifest
        .recompiler
        .as_ref()
        .ok_or_else(|| "Missing recompiler configuration in manifest".to_string())?;

    let inputs = normalize_recompiler_inputs(&recomp.inputs, &inputs)?;
    let args = render_args_template(&recomp.args_template, &inputs)?;
    let expected_binary = recomp
        .expected_output_binary
        .as_ref()
        .map(|tpl| render_string_template(tpl, &inputs));
    let output_dir = inputs
        .get("output_dir")
        .map(|s| shellexpand::tilde(s).into_owned());

    let nsp_input = inputs
        .get("exefs_romfs_dir")
        .map(|s| s.trim())
        .filter(|s| is_nsp_path(s));

    let plan = if let Some(base_nsp) = nsp_input {
        let keys_path = inputs
            .get("prod_keys")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| detect_switch_prod_keys(&cfg.user_data_root))
            .ok_or_else(|| {
                "Switch .nsp extraction requires prod.keys. Place prod.keys in ~/HandCompiled/keys/prod.keys or select it in the NSP extraction panel."
                    .to_string()
            })?;

        let update_nsp = inputs
            .get("update_nsp")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());

        let extracted_dir = output_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|d| PathBuf::from(d).join(".nsp_extracted"))
            .unwrap_or_else(|| {
                crate::config::default_data_dir()
                    .join("nsp-extracted")
                    .join(&manifest.id)
            });

        let script = build_nsp_extract_and_recomp_script(
            base_nsp,
            update_nsp,
            &keys_path,
            &extracted_dir,
            &recomp.command,
            &args,
            base_nsp,
        );

        build_execution_plan(
            "sh",
            &["-c".to_string(), script],
            recomp.working_dir.as_deref(),
            recomp.env.clone(),
            recomp.prefer_distrobox,
            &env_info,
            &cfg,
        )
    } else {
        build_execution_plan(
            &recomp.command,
            &args,
            recomp.working_dir.as_deref(),
            recomp.env.clone(),
            recomp.prefer_distrobox,
            &env_info,
            &cfg,
        )
    };

    let job_title = target_game
        .as_ref()
        .and_then(|t| t.game_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|name| format!("Compile: {name}"))
        .unwrap_or_else(|| format!("Compile: {}", manifest.name));

    let post_compile = Some(PostCompileContext {
        source_manifest: manifest.clone(),
        output_dir,
        library_dirs: cfg.library_dirs.clone(),
        target_game,
    });

    spawn_streaming_job(
        app,
        jobs,
        manifest.id,
        job_title,
        plan,
        expected_binary,
        post_compile,
    )
    .await
}

/// Launch a standalone pre-built game recompilation and stream its logs to the UI.
pub async fn launch_standalone_game(
    app: AppHandle,
    jobs: Arc<JobManager>,
    manifest: RecompManifest,
    extra_args: Vec<String>,
    env_info: SystemEnvironment,
    cfg: LauncherConfig,
) -> Result<String, String> {
    let standalone = manifest
        .standalone
        .as_ref()
        .ok_or_else(|| "Manifest is missing standalone configuration".to_string())?;

    let mut args = standalone.launch_args.clone();
    args.extend(extra_args);

    let plan = build_execution_plan(
        &standalone.binary_path,
        &args,
        standalone.working_dir.as_deref(),
        standalone.env.clone(),
        false,
        &env_info,
        &cfg,
    );

    spawn_streaming_job(
        app,
        jobs,
        manifest.id,
        format!("Launch: {}", manifest.name),
        plan,
        Some(shellexpand::tilde(&standalone.binary_path).into_owned()),
        None,
    )
    .await
}

/// Run an installer/maintenance script and stream its logs to the Console.
pub async fn spawn_script_job(
    app: AppHandle,
    jobs: Arc<JobManager>,
    manifest_id: String,
    title: String,
    plan: ExecutionPlan,
) -> Result<String, String> {
    spawn_streaming_job(app, jobs, manifest_id, title, plan, None, None).await
}

async fn spawn_streaming_job(
    app: AppHandle,
    jobs: Arc<JobManager>,
    manifest_id: String,
    title: String,
    plan: ExecutionPlan,
    output_binary: Option<String>,
    post_compile: Option<PostCompileContext>,
) -> Result<String, String> {
    let job_id = Uuid::new_v4().to_string();

    let started = JobStartedEvent {
        job_id: job_id.clone(),
        manifest_id: manifest_id.clone(),
        title,
        command_preview: plan.preview.clone(),
        via_distrobox: plan.via_distrobox,
        container: plan.container.clone(),
        started_at: Utc::now().to_rfc3339(),
    };
    let _ = app.emit(EVENT_JOB_STARTED, &started);

    if plan.via_distrobox {
        let _ = app.emit(
            EVENT_JOB_LOG,
            JobLogEvent {
                job_id: job_id.clone(),
                stream: "system".to_string(),
                line: format!(
                    "Immutable Linux detected — delegating execution to Distrobox container '{}'",
                    plan.container.as_deref().unwrap_or("default")
                ),
                timestamp: Utc::now().to_rfc3339(),
            },
        );
    }

    let _ = app.emit(
        EVENT_JOB_LOG,
        JobLogEvent {
            job_id: job_id.clone(),
            stream: "system".to_string(),
            line: format!("$ {}", plan.preview),
            timestamp: Utc::now().to_rfc3339(),
        },
    );

    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    {
        let mut guard = jobs.cancel_handles.lock().await;
        guard.insert(job_id.clone(), cancel_tx);
    }

    let job_id_bg = job_id.clone();
    let jobs_bg = Arc::clone(&jobs);

    tokio::spawn(async move {
        let started_instant = Instant::now();

        if plan.via_distrobox {
            if let Some(ref container) = plan.container {
                if let Err(err_msg) =
                    ensure_distrobox_container_ready(&app, &job_id_bg, container).await
                {
                    let _ = app.emit(
                        EVENT_JOB_LOG,
                        JobLogEvent {
                            job_id: job_id_bg.clone(),
                            stream: "stderr".to_string(),
                            line: err_msg,
                            timestamp: Utc::now().to_rfc3339(),
                        },
                    );
                    {
                        let mut guard = jobs_bg.cancel_handles.lock().await;
                        guard.remove(&job_id_bg);
                    }
                    let _ = app.emit(
                        EVENT_JOB_FINISHED,
                        JobFinishedEvent {
                            job_id: job_id_bg,
                            manifest_id,
                            exit_code: Some(1),
                            success: false,
                            cancelled: false,
                            duration_ms: started_instant.elapsed().as_millis() as u64,
                            output_binary: None,
                            registered_manifest: None,
                        },
                    );
                    return;
                }
            }
        }

        let mut cmd = Command::new(&plan.program);
        sanitize_tokio_command(&mut cmd);
        cmd.args(&plan.args)
            .envs(&plan.env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(ref wd) = plan.working_dir {
            if !wd.is_empty() && std::path::Path::new(wd).is_dir() {
                cmd.current_dir(wd);
            }
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = app.emit(
                    EVENT_JOB_LOG,
                    JobLogEvent {
                        job_id: job_id_bg.clone(),
                        stream: "stderr".to_string(),
                        line: format!("Failed to start '{}' ({}): {e}", plan.program, plan.preview),
                        timestamp: Utc::now().to_rfc3339(),
                    },
                );
                {
                    let mut guard = jobs_bg.cancel_handles.lock().await;
                    guard.remove(&job_id_bg);
                }
                let _ = app.emit(
                    EVENT_JOB_FINISHED,
                    JobFinishedEvent {
                        job_id: job_id_bg,
                        manifest_id,
                        exit_code: Some(1),
                        success: false,
                        cancelled: false,
                        duration_ms: started_instant.elapsed().as_millis() as u64,
                        output_binary: None,
                        registered_manifest: None,
                    },
                );
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let stdout_task = stdout.map(|out| {
            let app_clone = app.clone();
            let jid = job_id_bg.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = app_clone.emit(
                        EVENT_JOB_LOG,
                        JobLogEvent {
                            job_id: jid.clone(),
                            stream: "stdout".to_string(),
                            line: crate::storage::sanitize_log_line_for_pr(&line, None),
                            timestamp: Utc::now().to_rfc3339(),
                        },
                    );
                }
            })
        });

        let stderr_task = stderr.map(|err| {
            let app_clone = app.clone();
            let jid = job_id_bg.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let _ = app_clone.emit(
                        EVENT_JOB_LOG,
                        JobLogEvent {
                            job_id: jid.clone(),
                            stream: "stderr".to_string(),
                            line: crate::storage::sanitize_log_line_for_pr(&line, None),
                            timestamp: Utc::now().to_rfc3339(),
                        },
                    );
                }
            })
        });

        let (exit_code, success, cancelled) = tokio::select! {
            status_res = child.wait() => {
                match status_res {
                    Ok(status) => (status.code(), status.success(), false),
                    Err(e) => {
                        let _ = app.emit(
                            EVENT_JOB_LOG,
                            JobLogEvent {
                                job_id: job_id_bg.clone(),
                                stream: "stderr".to_string(),
                                line: format!("Process wait error: {e}"),
                                timestamp: Utc::now().to_rfc3339(),
                            },
                        );
                        (None, false, false)
                    }
                }
            }
            _ = &mut cancel_rx => {
                let _ = child.kill().await;
                let _ = app.emit(
                    EVENT_JOB_LOG,
                    JobLogEvent {
                        job_id: job_id_bg.clone(),
                        stream: "system".to_string(),
                        line: "Process terminated by user.".to_string(),
                        timestamp: Utc::now().to_rfc3339(),
                    },
                );
                (None, false, true)
            }
        };

        if let Some(t) = stdout_task {
            let _ = t.await;
        }
        if let Some(t) = stderr_task {
            let _ = t.await;
        }

        {
            let mut guard = jobs_bg.cancel_handles.lock().await;
            guard.remove(&job_id_bg);
        }

        // Post-compile auto-registration: generate recomplauncher.json & upsert into Library
        let mut final_output_binary = output_binary;
        let mut registered_manifest: Option<RecompManifest> = None;

        if success {
            if let Some(ctx) = post_compile {
                if let Some(found_bin) = discover_compiled_binary(
                    final_output_binary.as_deref(),
                    ctx.output_dir.as_deref(),
                ) {
                    final_output_binary = Some(found_bin.to_string_lossy().to_string());
                    let out_dir_path = ctx
                        .output_dir
                        .as_deref()
                        .map(PathBuf::from)
                        .or_else(|| found_bin.parent().map(|p| p.to_path_buf()));

                    if let Some(dir_path) = out_dir_path {
                        match write_generated_manifest(&ctx.source_manifest, &found_bin, &dir_path) {
                            Ok(mut new_entry) => {
                                if let Some(ref meta) = ctx.target_game {
                                    let mut changed = false;
                                    if let Some(name) = meta
                                        .game_name
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                    {
                                        new_entry.name = name.to_string();
                                        new_entry.game_title = Some(name.to_string());
                                        changed = true;
                                    }
                                    if meta.cover_art.is_some() {
                                        new_entry.cover_art = meta.cover_art.clone();
                                        changed = true;
                                    }
                                    if meta.hero_art.is_some() {
                                        new_entry.hero_art = meta.hero_art.clone();
                                        changed = true;
                                    }
                                    if meta.logo_art.is_some() {
                                        new_entry.logo_art = meta.logo_art.clone();
                                        changed = true;
                                    }
                                    if meta.icon.is_some() {
                                        new_entry.icon = meta.icon.clone();
                                        changed = true;
                                    }
                                    if changed {
                                        if let Some(ref mp) = new_entry.manifest_path {
                                            if let Ok(json) = serde_json::to_string_pretty(&new_entry) {
                                                let _ = std::fs::write(mp, json);
                                            }
                                        }
                                    }
                                }
                                let mut library = load_library(&ctx.library_dirs);
                                upsert_manifest_in_vec(&mut library, new_entry.clone());
                                if save_library(&library).is_ok() {
                                    let _ = app.emit(EVENT_LIBRARY_UPDATED, &library);
                                    let _ = app.emit(
                                        EVENT_JOB_LOG,
                                        JobLogEvent {
                                            job_id: job_id_bg.clone(),
                                            stream: "system".to_string(),
                                            line: format!(
                                                "Auto-registered '{}' in Library (wrote {}/recomplauncher.json)",
                                                new_entry.name,
                                                dir_path.display()
                                            ),
                                            timestamp: Utc::now().to_rfc3339(),
                                        },
                                    );
                                    registered_manifest = Some(new_entry);
                                }
                            }
                            Err(e) => {
                                let _ = app.emit(
                                    EVENT_JOB_LOG,
                                    JobLogEvent {
                                        job_id: job_id_bg.clone(),
                                        stream: "system".to_string(),
                                        line: format!("Auto-registration skipped: {e}"),
                                        timestamp: Utc::now().to_rfc3339(),
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }

        let _ = app.emit(
            EVENT_JOB_FINISHED,
            JobFinishedEvent {
                job_id: job_id_bg,
                manifest_id,
                exit_code,
                success,
                cancelled,
                duration_ms: started_instant.elapsed().as_millis() as u64,
                output_binary: final_output_binary,
                registered_manifest,
            },
        );
    });

    Ok(job_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_env(is_immutable: bool) -> SystemEnvironment {
        SystemEnvironment {
            os_family: "linux".to_string(),
            distro_name: if is_immutable { "Bazzite" } else { "Arch Linux" }.to_string(),
            distro_id: if is_immutable { "bazzite" } else { "arch" }.to_string(),
            variant_id: None,
            hardware_profile: "Steam Deck LCD".to_string(),
            is_immutable,
            immutable_reasons: vec![],
            has_distrobox: true,
            distrobox_containers: vec![],
            configured_container: "recomp-dev".to_string(),
            is_steam_gaming_mode: false,
        }
    }

    #[test]
    fn delegates_switch2recomp_to_distrobox_on_immutable_distro() {
        let env = mock_env(true);
        let cfg = LauncherConfig {
            distrobox_container: "recomp-dev".to_string(),
            ..Default::default()
        };
        let args = vec![
            "switchrecomp.py".to_string(),
            "/games/dump".to_string(),
            "-o".to_string(),
            "/games/out".to_string(),
        ];

        let plan = build_execution_plan("python3", &args, Some("/tools"), HashMap::new(), true, &env, &cfg);
        assert!(plan.via_distrobox);
        assert_eq!(plan.program, "distrobox");
        assert_eq!(
            plan.args,
            vec![
                "enter",
                "--no-tty",
                "recomp-dev",
                "--",
                "python3",
                "switchrecomp.py",
                "/games/dump",
                "-o",
                "/games/out"
            ]
        );
    }

    #[test]
    fn runs_directly_on_mutable_distro_unless_forced() {
        let env = mock_env(false);
        let mut cfg = LauncherConfig::default();
        let args = vec!["switchrecomp.py".to_string()];

        let direct = build_execution_plan("python3", &args, None, HashMap::new(), true, &env, &cfg);
        assert!(!direct.via_distrobox);
        assert_eq!(direct.program, "python3");

        cfg.force_distrobox = true;
        let forced = build_execution_plan("python3", &args, None, HashMap::new(), true, &env, &cfg);
        assert!(forced.via_distrobox);
        assert_eq!(forced.program, "distrobox");
    }

    #[test]
    fn resolves_relative_binary_against_working_dir() {
        let env = mock_env(false);
        let cfg = LauncherConfig::default();
        let plan = build_execution_plan(
            "./N64Recomp",
            &["game.toml".to_string()],
            Some("/tools/n64recomp/build"),
            HashMap::new(),
            true,
            &env,
            &cfg,
        );
        assert_eq!(plan.program, "/tools/n64recomp/build/N64Recomp");
    }
}
