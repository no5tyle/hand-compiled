use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use tokio::process::Command;

pub const PROC_MMAP_MIN_ADDR_PATH: &str = "/proc/sys/vm/mmap_min_addr";
pub const SYSCTL_DROPIN_PATH: &str = "/etc/sysctl.d/99-recomp-mmap.conf";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MmapStatus {
    pub current_value: Option<u64>,
    pub is_zero: bool,
    pub persisted: bool,
    pub sysctl_file: String,
    pub recommended_command: String,
    pub pkexec_available: bool,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MmapApplyResult {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub updated_status: MmapStatus,
}

pub fn recommended_shell_command() -> String {
    format!(
        "printf 'vm.mmap_min_addr = 0\\n' | sudo tee {SYSCTL_DROPIN_PATH} && sudo sysctl --system && sudo sysctl -w vm.mmap_min_addr=0"
    )
}

pub fn parse_mmap_value(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

pub fn sysctl_content_sets_mmap_zero(content: &str) -> bool {
    for line in content.lines() {
        let stripped = line.split('#').next().unwrap_or("").trim();
        if stripped.is_empty() {
            continue;
        }
        if let Some((key, val)) = stripped.split_once('=') {
            if key.trim() == "vm.mmap_min_addr" && val.trim() == "0" {
                return true;
            }
        }
    }
    false
}

fn check_sysctl_dir_persisted(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("conf") {
            if let Ok(content) = fs::read_to_string(&path) {
                if sysctl_content_sets_mmap_zero(&content) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn check_mmap_min_addr() -> MmapStatus {
    let current_value = fs::read_to_string(PROC_MMAP_MIN_ADDR_PATH)
        .ok()
        .and_then(|s| parse_mmap_value(&s));

    let is_zero = current_value == Some(0);
    let persisted = check_sysctl_dir_persisted(Path::new("/etc/sysctl.d"));
    let pkexec_available = Path::new("/usr/bin/pkexec").exists() || Path::new("/bin/pkexec").exists();

    let status_message = match (current_value, persisted) {
        (Some(0), true) => {
            "vm.mmap_min_addr is 0 and persisted in /etc/sysctl.d/. Ready for low-address static recomps.".to_string()
        }
        (Some(0), false) => {
            "vm.mmap_min_addr is currently 0, but not persisted in /etc/sysctl.d/ (will reset after reboot).".to_string()
        }
        (Some(val), _) => {
            format!("vm.mmap_min_addr is {val} (recommended: 0 for Xbox 360 / Switch / N64 low-address recomps).")
        }
        (None, _) => {
            "Could not read /proc/sys/vm/mmap_min_addr (non-Linux host or restricted procfs).".to_string()
        }
    };

    MmapStatus {
        current_value,
        is_zero,
        persisted,
        sysctl_file: SYSCTL_DROPIN_PATH.to_string(),
        recommended_command: recommended_shell_command(),
        pkexec_available,
        status_message,
    }
}

/// Persists `vm.mmap_min_addr = 0` to `/etc/sysctl.d/99-recomp-mmap.conf` and applies it live
/// using PolicyKit (`pkexec`) so desktop and handheld users get a native auth dialog.
pub async fn apply_mmap_min_addr_zero() -> MmapApplyResult {
    let script = format!(
        "mkdir -p /etc/sysctl.d && printf 'vm.mmap_min_addr = 0\\n' > {SYSCTL_DROPIN_PATH} && sysctl --system && sysctl -w vm.mmap_min_addr=0"
    );

    let mut pkexec_cmd = Command::new("pkexec");
    crate::distro::sanitize_tokio_command(&mut pkexec_cmd);
    let output = pkexec_cmd
        .args(["sh", "-c", &script])
        .output()
        .await;

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            let updated_status = check_mmap_min_addr();
            MmapApplyResult {
                success: out.status.success() && updated_status.is_zero,
                stdout,
                stderr,
                updated_status,
            }
        }
        Err(err) => {
            let updated_status = check_mmap_min_addr();
            MmapApplyResult {
                success: false,
                stdout: String::new(),
                stderr: format!(
                    "Failed to invoke pkexec ({err}). Run this manually in a terminal:\n{}",
                    recommended_shell_command()
                ),
                updated_status,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_mmap_values() {
        assert_eq!(parse_mmap_value("65536\n"), Some(65536));
        assert_eq!(parse_mmap_value("0\n"), Some(0));
        assert_eq!(parse_mmap_value("invalid"), None);
    }

    #[test]
    fn detects_sysctl_persistence_ignoring_comments() {
        let active = "# Hand Compiled config\nvm.mmap_min_addr = 0\n";
        let commented = "# vm.mmap_min_addr = 0\nvm.mmap_min_addr = 65536\n";
        assert!(sysctl_content_sets_mmap_zero(active));
        assert!(!sysctl_content_sets_mmap_zero(commented));
    }
}
