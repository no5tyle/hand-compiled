use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

use crate::catalog::load_cached_or_fallback_dependencies;
use crate::config::{default_data_dir, LauncherConfig};
use crate::deps::build_auto_install_prelude;
use crate::distro::SystemEnvironment;
use crate::manifest::{RecompManifest, RecompMode, ToolInstallMethod};
use crate::runner::{
    build_execution_plan, spawn_script_job, JobLogEvent, JobManager, EVENT_JOB_LOG,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInstallStatus {
    pub manifest_id: String,
    pub installed: bool,
    pub install_dir: String,
    pub binary_path: Option<String>,
    pub git_revision: Option<String>,
    pub repo_url: Option<String>,
}

pub fn tools_root_dir() -> PathBuf {
    default_data_dir().join("tools")
}

/// Evaluate whether a CLI recompiler tool is installed locally by checking its configured
/// `install.check_binary` (or working directory + command binary).
pub fn check_tool_status(manifest: &RecompManifest) -> ToolInstallStatus {
    let default_dir = tools_root_dir().join(&manifest.id);

    let (install_dir, check_rel) = if let Some(ref spec) = manifest
        .recompiler
        .as_ref()
        .and_then(|r| r.install.as_ref())
    {
        let dir = PathBuf::from(shellexpand::tilde(&spec.install_dir).into_owned());
        (dir, Some(spec.check_binary.clone()))
    } else if let Some(ref wd) = manifest
        .recompiler
        .as_ref()
        .and_then(|r| r.working_dir.as_ref())
    {
        let dir = PathBuf::from(shellexpand::tilde(wd).into_owned());
        (dir, None)
    } else {
        (default_dir, None)
    };

    let candidate_bin = check_rel
        .as_ref()
        .map(|rel| install_dir.join(rel))
        .filter(|p| p.exists());

    let installed = if let Some(ref rel) = check_rel {
        install_dir.join(rel).exists()
    } else {
        install_dir.is_dir()
    };

    let git_revision = read_git_short_rev(&install_dir);

    ToolInstallStatus {
        manifest_id: manifest.id.clone(),
        installed,
        install_dir: install_dir.to_string_lossy().to_string(),
        binary_path: candidate_bin.map(|p| p.to_string_lossy().to_string()),
        git_revision,
        repo_url: manifest.repo_url.clone(),
    }
}

pub fn check_all_tools_status(manifests: &[RecompManifest]) -> HashMap<String, ToolInstallStatus> {
    let mut map = HashMap::new();
    for m in manifests {
        if m.mode == RecompMode::CliRecompiler {
            map.insert(m.id.clone(), check_tool_status(m));
        }
    }
    map
}

fn read_git_short_rev(repo_dir: &Path) -> Option<String> {
    let head = fs::read_to_string(repo_dir.join(".git/HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(ref_path) = trimmed.strip_prefix("ref: ") {
        let rev = fs::read_to_string(repo_dir.join(".git").join(ref_path)).ok()?;
        let sha = rev.trim();
        if sha.len() >= 7 {
            return Some(sha[..7].to_string());
        }
    } else if trimmed.len() >= 7 {
        return Some(trimmed[..7].to_string());
    }
    None
}

/// Builds a clean, POSIX-shell script that clones or updates the upstream recompiler repo
/// and runs its build/dependency steps (delegated to Distrobox automatically on immutable OSes).
pub fn build_install_shell_script(manifest: &RecompManifest) -> Result<(String, PathBuf), String> {
    let recomp = manifest
        .recompiler
        .as_ref()
        .ok_or_else(|| "Manifest is not a CLI recompiler".to_string())?;
    let spec = recomp
        .install
        .as_ref()
        .ok_or_else(|| format!("No install specification configured for '{}'", manifest.name))?;

    let install_dir = PathBuf::from(shellexpand::tilde(&spec.install_dir).into_owned());
    let dir_str = shell_single_quote(&install_dir.to_string_lossy());
    let repo_url = manifest
        .repo_url
        .as_deref()
        .ok_or_else(|| format!("Missing repo_url for '{}'", manifest.name))?;
    let repo_q = shell_single_quote(repo_url);

    let mut steps = vec!["set -e".to_string()];

    let dep_registry = load_cached_or_fallback_dependencies();
    let mut effective_deps = manifest.dependencies.clone();
    if manifest.id == "switch2recomp" {
        for req in ["gcc", "sdl2", "opengl", "egl", "x11"] {
            if !effective_deps.build.iter().any(|d| d == req) {
                effective_deps.build.push(req.to_string());
            }
        }
    }
    let dep_prelude = build_auto_install_prelude(&effective_deps, &dep_registry);
    if !dep_prelude.is_empty() {
        steps.push(dep_prelude);
    }

    steps.extend(vec![
        format!("mkdir -p $(dirname {dir_str})"),
        format!(
            "if [ -d {dir_str}/.git ]; then echo '==> Updating existing repository...'; git -C {dir_str} pull --ff-only; else echo '==> Cloning {repo_url}...'; git clone --depth 1 --recurse-submodules {repo_q} {dir_str}; fi"
        ),
        format!("cd {dir_str}"),
    ]);

    match spec.method {
        ToolInstallMethod::GitPython => {
            steps.push(
                "if [ -f requirements.txt ]; then echo '==> Installing Python requirements...'; python3 -m pip install --user -r requirements.txt || python3 -m pip install --break-system-packages -r requirements.txt; fi"
                    .to_string(),
            );
        }
        ToolInstallMethod::GitCmake => {
            steps.push("echo '==> Configuring CMake build...'".to_string());
            steps.push(
                "if command -v ninja >/dev/null 2>&1; then cmake -B build -G Ninja -DCMAKE_BUILD_TYPE=Release; else cmake -B build -DCMAKE_BUILD_TYPE=Release; fi"
                    .to_string(),
            );
            steps.push("echo '==> Building native tool...'".to_string());
            steps.push("cmake --build build --parallel".to_string());
        }
        ToolInstallMethod::GitCargo => {
            steps.push("echo '==> Building Rust tool (release)...'".to_string());
            steps.push("cargo build --release".to_string());
        }
        ToolInstallMethod::GitCloneOnly => {}
    }

    for custom_cmd in &spec.post_install_commands {
        steps.push(custom_cmd.clone());
    }

    steps.push(format!("echo '==> {} ready in {}'", manifest.name, install_dir.display()));

    Ok((steps.join("\n"), install_dir))
}

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Fetches the latest GitHub Release tag (optional preflight info) and executes the
/// clone/update/build pipeline (via Distrobox on immutable Linux distros), streaming logs to UI.
pub async fn install_or_update_tool(
    app: AppHandle,
    jobs: Arc<JobManager>,
    manifest: RecompManifest,
    env_info: SystemEnvironment,
    cfg: LauncherConfig,
) -> Result<String, String> {
    let (script, install_dir) = build_install_shell_script(&manifest)?;

    // Ensure parent directory exists on host before entering Distrobox
    if let Some(parent) = install_dir.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let plan = build_execution_plan(
        "sh",
        &["-c".to_string(), script],
        None,
        HashMap::new(),
        true, // Always prefer Distrobox on immutable distros for git/cmake/pip toolchains
        &env_info,
        &cfg,
    );

    let title = format!("Install / Update: {}", manifest.name);
    let job_id = spawn_script_job(app.clone(), jobs, manifest.id.clone(), title, plan).await?;

    // Non-blocking best-effort GitHub latest release check logged into the console
    if let Some(repo_slug) = manifest
        .repo_url
        .as_deref()
        .and_then(extract_github_slug)
    {
        let app_clone = app.clone();
        let jid = job_id.clone();
        tokio::spawn(async move {
            if let Some(tag) = fetch_latest_github_tag(&repo_slug).await {
                let _ = app_clone.emit(
                    EVENT_JOB_LOG,
                    JobLogEvent {
                        job_id: jid,
                        stream: "system".to_string(),
                        line: format!("Upstream GitHub latest release for {repo_slug}: {tag}"),
                        timestamp: Utc::now().to_rfc3339(),
                    },
                );
            }
        });
    }

    Ok(job_id)
}

pub fn extract_github_slug(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))?;
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() >= 2 && !parts[0].is_empty() && !parts[1].is_empty() {
        Some(format!("{}/{}", parts[0], parts[1]))
    } else {
        None
    }
}

async fn fetch_latest_github_tag(slug: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .user_agent("Hand-Compiled/0.1")
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .ok()?;
    let url = format!("https://api.github.com/repos/{slug}/releases/latest");
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    json.get("tag_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::builtin_starter_manifests;

    #[test]
    fn extracts_github_owner_and_repo_slug() {
        assert_eq!(
            extract_github_slug("https://github.com/SwitchRECOMP-Dev/Switch2RECOMP"),
            Some("SwitchRECOMP-Dev/Switch2RECOMP".to_string())
        );
        assert_eq!(
            extract_github_slug("https://github.com/ran-j/PS2Recomp.git"),
            Some("ran-j/PS2Recomp".to_string())
        );
        assert_eq!(extract_github_slug("https://example.com/foo"), None);
    }

    #[test]
    fn builds_install_scripts_for_all_builtin_recompilers() {
        let starters = builtin_starter_manifests();
        let cli_tools: Vec<_> = starters
            .into_iter()
            .filter(|m| m.mode == RecompMode::CliRecompiler)
            .collect();
        assert!(cli_tools.len() >= 9);
        for tool in cli_tools {
            let (script, _dir) = build_install_shell_script(&tool)
                .unwrap_or_else(|e| panic!("Expected install script for {}: {e}", tool.id));
            assert!(script.contains("git clone"));
        }
    }
}
