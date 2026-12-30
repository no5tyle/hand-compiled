use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistroboxContainer {
    pub id: String,
    pub name: String,
    pub status: String,
    pub image: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemEnvironment {
    pub os_family: String,
    pub distro_name: String,
    pub distro_id: String,
    pub variant_id: Option<String>,
    pub hardware_profile: String,
    pub is_immutable: bool,
    pub immutable_reasons: Vec<String>,
    pub has_distrobox: bool,
    pub distrobox_containers: Vec<DistroboxContainer>,
    pub configured_container: String,
    pub is_steam_gaming_mode: bool,
}

#[derive(Debug, Default, Clone)]
pub struct OsReleaseInfo {
    pub id: String,
    pub id_like: String,
    pub pretty_name: String,
    pub variant_id: Option<String>,
    pub image_id: Option<String>,
}

const IMMUTABLE_DISTRO_TOKENS: &[&str] = &[
    "bazzite",
    "steamos",
    "silverblue",
    "kinoite",
    "aurora",
    "bluefin",
    "ublue",
    "fedora-atomic",
    "atomic",
    "chimeraos",
    "nixos",
    "ostree",
    "immutable",
    "holo",
    "blendos",
    "vanilla",
];

pub fn parse_os_release(content: &str) -> OsReleaseInfo {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            map.insert(k.trim().to_string(), val);
        }
    }

    OsReleaseInfo {
        id: map.get("ID").cloned().unwrap_or_default().to_lowercase(),
        id_like: map.get("ID_LIKE").cloned().unwrap_or_default().to_lowercase(),
        pretty_name: map
            .get("PRETTY_NAME")
            .or_else(|| map.get("NAME"))
            .cloned()
            .unwrap_or_else(|| std::env::consts::OS.to_string()),
        variant_id: map.get("VARIANT_ID").map(|s| s.to_lowercase()),
        image_id: map.get("IMAGE_ID").map(|s| s.to_lowercase()),
    }
}

/// Pure, testable immutability evaluator used by both runtime detection and unit tests.
pub fn evaluate_immutability(
    os_info: &OsReleaseInfo,
    has_ostree_booted: bool,
    has_steamos_release: bool,
    has_rpm_ostree: bool,
    has_steamos_readonly: bool,
    mounts_content: Option<&str>,
) -> (bool, Vec<String>) {
    let mut reasons = Vec::new();

    if has_ostree_booted {
        reasons.push("Detected /run/ostree-booted (rpm-ostree / bootc immutable image)".to_string());
    }
    if has_steamos_release {
        reasons.push("Detected /etc/steamos-release (SteamOS immutable root)".to_string());
    }
    if has_rpm_ostree {
        reasons.push("Found rpm-ostree system manager".to_string());
    }
    if has_steamos_readonly {
        reasons.push("Found steamos-readonly utility".to_string());
    }

    let fields = [
        ("ID", os_info.id.as_str()),
        ("VARIANT_ID", os_info.variant_id.as_deref().unwrap_or("")),
        ("IMAGE_ID", os_info.image_id.as_deref().unwrap_or("")),
        ("PRETTY_NAME", os_info.pretty_name.as_str()),
    ];

    for (field_name, value) in fields {
        let lower = value.to_lowercase();
        for token in IMMUTABLE_DISTRO_TOKENS {
            if lower.contains(token) {
                let reason = format!("os-release {field_name} matches immutable distro '{token}'");
                if !reasons.contains(&reason) {
                    reasons.push(reason);
                }
                break;
            }
        }
    }

    if let Some(mounts) = mounts_content {
        for line in mounts.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 && cols[1] == "/" {
                let fstype = cols[2];
                let opts = cols[3];
                if fstype.contains("composefs") || opts.split(',').any(|o| o == "ro") {
                    reasons.push(format!(
                        "Root filesystem '/' is mounted read-only or composefs ({fstype}, {opts})"
                    ));
                }
            }
        }
    }

    (!reasons.is_empty(), reasons)
}

pub fn parse_distrobox_list(stdout: &str) -> Vec<DistroboxContainer> {
    let mut containers = Vec::new();
    for (idx, line) in stdout.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || idx == 0 && trimmed.to_uppercase().starts_with("ID") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('|').map(|s| s.trim()).collect();
        if cols.len() >= 4 {
            containers.push(DistroboxContainer {
                id: cols[0].to_string(),
                name: cols[1].to_string(),
                status: cols[2].to_string(),
                image: cols[3].to_string(),
            });
        }
    }
    containers
}

pub const DEFAULT_DISTROBOX_IMAGE: &str = "registry.fedoraproject.org/fedora-toolbox:42";

const APPIMAGE_STRIP_EXACT_VARS: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "GDK_PIXBUF_MODULE_FILE",
    "GDK_PIXBUF_MODULEDIR",
    "GIO_MODULE_DIR",
    "GTK_EXE_PREFIX",
    "GTK_PATH",
    "GTK_IM_MODULE_FILE",
    "GSETTINGS_SCHEMA_DIR",
    "QT_PLUGIN_PATH",
    "QML2_IMPORT_PATH",
    "PYTHONHOME",
    "PYTHONPATH",
    "PERLLIB",
    "GST_PLUGIN_PATH",
    "GST_PLUGIN_SYSTEM_PATH",
];

const APPIMAGE_CLEAN_PATH_VARS: &[&str] = &[
    "LD_LIBRARY_PATH",
    "LD_PRELOAD",
    "PATH",
    "XDG_DATA_DIRS",
    "PKG_CONFIG_PATH",
    "GI_TYPELIB_PATH",
];

fn is_appimage_mount_segment(segment: &str, appdir: Option<&str>) -> bool {
    let trimmed = segment.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(dir) = appdir.filter(|d| !d.is_empty()) {
        if trimmed == dir || trimmed.starts_with(&format!("{dir}/")) {
            return true;
        }
    }
    trimmed.contains("/.mount_")
}

/// Removes AppImage mount directories (e.g. `/tmp/.mount_hand_XXXXXX/usr/lib`) from a
/// colon-separated environment variable like `LD_LIBRARY_PATH`, `PATH`, or `XDG_DATA_DIRS`.
pub fn filter_appimage_paths(raw: &str, appdir: Option<&str>) -> Option<String> {
    let kept: Vec<&str> = raw
        .split(':')
        .filter(|seg| !seg.trim().is_empty() && !is_appimage_mount_segment(seg, appdir))
        .collect();
    if kept.is_empty() {
        None
    } else {
        Some(kept.join(":"))
    }
}

fn compute_sanitized_env_changes() -> (Vec<&'static str>, Vec<(&'static str, String)>) {
    let appdir = std::env::var("APPDIR").ok();
    let mut to_remove: Vec<&'static str> = APPIMAGE_STRIP_EXACT_VARS.to_vec();
    let mut to_set: Vec<(&'static str, String)> = Vec::new();

    for &var in APPIMAGE_CLEAN_PATH_VARS {
        if let Ok(val) = std::env::var(var) {
            if val.contains("/.mount_")
                || appdir
                    .as_deref()
                    .is_some_and(|d| !d.is_empty() && val.contains(d))
            {
                match filter_appimage_paths(&val, appdir.as_deref()) {
                    Some(cleaned) => to_set.push((var, cleaned)),
                    None => to_remove.push(var),
                }
            }
        }
    }

    (to_remove, to_set)
}

/// Strips AppImage-injected `LD_LIBRARY_PATH` and runtime env vars from a `std::process::Command`
/// so host binaries (`distrobox`, `podman`, `conmon`, `curl`, `grep`, games) load the host's
/// system libraries instead of the older Ubuntu libraries bundled inside the AppImage.
pub fn sanitize_std_command(cmd: &mut Command) {
    let (to_remove, to_set) = compute_sanitized_env_changes();
    for var in to_remove {
        cmd.env_remove(var);
    }
    for (var, val) in to_set {
        cmd.env(var, val);
    }
}

/// Strips AppImage-injected `LD_LIBRARY_PATH` and runtime env vars from a `tokio::process::Command`.
pub fn sanitize_tokio_command(cmd: &mut tokio::process::Command) {
    let (to_remove, to_set) = compute_sanitized_env_changes();
    for var in to_remove {
        cmd.env_remove(var);
    }
    for (var, val) in to_set {
        cmd.env(var, val);
    }
}

pub fn list_distrobox_containers() -> (bool, Vec<DistroboxContainer>) {
    let mut cmd = Command::new("distrobox");
    sanitize_std_command(&mut cmd);
    let output = cmd.args(["list", "--no-color"]).output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            (true, parse_distrobox_list(&stdout))
        }
        Ok(_) => (true, Vec::new()),
        Err(_) => (false, Vec::new()),
    }
}

/// Returns `(has_distrobox, container_exists)` for the specified container name.
pub fn check_distrobox_container(name: &str) -> (bool, bool) {
    let (has_db, containers) = list_distrobox_containers();
    let exists = containers.iter().any(|c| c.name == name);
    (has_db, exists)
}

pub fn detect_hardware_profile(
    product_name: Option<&str>,
    board_name: Option<&str>,
) -> String {
    let combined = format!(
        "{} {}",
        product_name.unwrap_or(""),
        board_name.unwrap_or("")
    )
    .to_lowercase();

    if combined.contains("galileo") {
        "Steam Deck OLED".to_string()
    } else if combined.contains("jupiter") || combined.contains("steam deck") {
        "Steam Deck LCD".to_string()
    } else if combined.contains("rog ally x") || combined.contains("rc72l") {
        "ROG Ally X".to_string()
    } else if combined.contains("rog ally") || combined.contains("rc71l") {
        "ROG Ally".to_string()
    } else if combined.contains("legion go") || combined.contains("83e1") {
        "Legion Go".to_string()
    } else {
        "Linux Desktop".to_string()
    }
}

pub fn is_big_picture_env_vars(
    gamescope_wayland: Option<&str>,
    steam_gamepad_ui: Option<&str>,
    steam_tenfoot: Option<&str>,
    steam_deck: Option<&str>,
    xdg_current_desktop: Option<&str>,
) -> bool {
    let truthy = |v: Option<&str>| matches!(v, Some(s) if !s.trim().is_empty() && s.trim() != "0");
    if truthy(gamescope_wayland)
        || truthy(steam_gamepad_ui)
        || truthy(steam_tenfoot)
        || truthy(steam_deck)
    {
        return true;
    }
    xdg_current_desktop
        .map(|s| s.to_lowercase().contains("gamescope"))
        .unwrap_or(false)
}

pub fn is_big_picture_or_gaming_mode() -> bool {
    is_big_picture_env_vars(
        std::env::var("GAMESCOPE_WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("SteamGamepadUI").ok().as_deref(),
        std::env::var("SteamTenfoot").ok().as_deref(),
        std::env::var("STEAM_DECK").ok().as_deref(),
        std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
    )
}

pub fn detect_environment(configured_container: &str) -> SystemEnvironment {
    let os_release_raw = fs::read_to_string("/etc/os-release")
        .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();

    let os_info = if os_release_raw.is_empty() {
        OsReleaseInfo {
            id: std::env::consts::OS.to_string(),
            pretty_name: format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
            ..Default::default()
        }
    } else {
        parse_os_release(&os_release_raw)
    };

    let has_ostree_booted = Path::new("/run/ostree-booted").exists();
    let has_steamos_release = Path::new("/etc/steamos-release").exists();
    let has_rpm_ostree = Path::new("/usr/bin/rpm-ostree").exists();
    let has_steamos_readonly = Path::new("/usr/bin/steamos-readonly").exists();
    let mounts_content = fs::read_to_string("/proc/mounts").ok();

    let (is_immutable, immutable_reasons) = evaluate_immutability(
        &os_info,
        has_ostree_booted,
        has_steamos_release,
        has_rpm_ostree,
        has_steamos_readonly,
        mounts_content.as_deref(),
    );

    let (has_distrobox, distrobox_containers) = list_distrobox_containers();

    let is_steam_gaming_mode =
        is_big_picture_or_gaming_mode() || std::env::var("SteamOS").is_ok();

    let product_name = fs::read_to_string("/sys/devices/virtual/dmi/id/product_name").ok();
    let board_name = fs::read_to_string("/sys/devices/virtual/dmi/id/board_name").ok();
    let hardware_profile =
        detect_hardware_profile(product_name.as_deref(), board_name.as_deref());

    SystemEnvironment {
        os_family: std::env::consts::OS.to_string(),
        distro_name: os_info.pretty_name,
        distro_id: os_info.id,
        variant_id: os_info.variant_id,
        hardware_profile,
        is_immutable,
        immutable_reasons,
        has_distrobox,
        distrobox_containers,
        configured_container: configured_container.to_string(),
        is_steam_gaming_mode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_bazzite_as_immutable() {
        let os_release = r#"
NAME="Bazzite"
PRETTY_NAME="Bazzite 41 (FROM Fedora Kinoite)"
ID=bazzite
ID_LIKE="fedora"
VARIANT_ID=bazzite-deck
IMAGE_ID=bazzite-deck-stable
"#;
        let info = parse_os_release(os_release);
        let (is_imm, reasons) = evaluate_immutability(&info, true, false, true, false, None);
        assert!(is_imm);
        assert!(reasons.iter().any(|r| r.contains("ostree")));
        assert!(reasons.iter().any(|r| r.contains("bazzite")));
    }

    #[test]
    fn detects_steamos_as_immutable() {
        let os_release = r#"
NAME="SteamOS"
PRETTY_NAME="SteamOS"
ID=steamos
ID_LIKE=arch
VARIANT_ID=steamdeck
"#;
        let info = parse_os_release(os_release);
        let mounts = "/dev/nvme0n1p5 / ext4 ro,relatime 0 0\n";
        let (is_imm, reasons) =
            evaluate_immutability(&info, false, true, false, true, Some(mounts));
        assert!(is_imm);
        assert!(reasons.len() >= 3);
    }

    #[test]
    fn detects_arch_linux_as_mutable() {
        let os_release = r#"
NAME="Arch Linux"
PRETTY_NAME="Arch Linux"
ID=arch
"#;
        let info = parse_os_release(os_release);
        let mounts = "/dev/nvme0n1p2 / btrfs rw,relatime 0 0\n";
        let (is_imm, reasons) =
            evaluate_immutability(&info, false, false, false, false, Some(mounts));
        assert!(!is_imm);
        assert!(reasons.is_empty());
    }

    #[test]
    fn parses_distrobox_list_output() {
        let sample = "\
ID           | NAME                 | STATUS             | IMAGE
a1b2c3d4e5f6 | recomp-dev           | Up 2 hours         | ghcr.io/ublue-os/arch-distrobox:latest
998877665544 | ubuntu-build         | Exited (0) 3 days  | docker.io/library/ubuntu:24.04
";
        let parsed = parse_distrobox_list(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "recomp-dev");
        assert_eq!(parsed[1].image, "docker.io/library/ubuntu:24.04");
    }

    #[test]
    fn detects_handheld_dmi_hardware_profiles() {
        assert_eq!(
            detect_hardware_profile(Some("Galileo"), Some("Galileo")),
            "Steam Deck OLED"
        );
        assert_eq!(
            detect_hardware_profile(Some("Jupiter"), Some("Jupiter")),
            "Steam Deck LCD"
        );
        assert_eq!(
            detect_hardware_profile(Some("ROG Ally RC71L"), None),
            "ROG Ally"
        );
        assert_eq!(
            detect_hardware_profile(Some("83E1"), Some("LNVNB161216")),
            "Legion Go"
        );
        assert_eq!(
            detect_hardware_profile(Some("System Product Name"), None),
            "Linux Desktop"
        );
    }

    #[test]
    fn filters_appimage_mount_paths_from_ld_library_path_and_path() {
        let appdir = Some("/tmp/.mount_hand_capmCLO");
        assert_eq!(
            filter_appimage_paths(
                "/tmp/.mount_hand_capmCLO/usr/lib:/tmp/.mount_hand_capmCLO/usr/lib/x86_64-linux-gnu",
                appdir
            ),
            None
        );
        assert_eq!(
            filter_appimage_paths(
                "/tmp/.mount_hand_capmCLO/usr/lib:/usr/local/lib64:/opt/custom/lib",
                appdir
            )
            .as_deref(),
            Some("/usr/local/lib64:/opt/custom/lib")
        );
        assert_eq!(
            filter_appimage_paths("/tmp/.mount_OtherApp123/usr/bin:/usr/bin:/bin", None)
                .as_deref(),
            Some("/usr/bin:/bin")
        );
    }

    #[test]
    fn detects_big_picture_and_gamescope_env_vars() {
        assert!(!is_big_picture_env_vars(None, None, None, None, Some("KDE")));
        assert!(!is_big_picture_env_vars(Some(""), Some("0"), Some("0"), Some(""), Some("GNOME")));
        assert!(is_big_picture_env_vars(Some("gamescope-0"), None, None, None, None));
        assert!(is_big_picture_env_vars(None, Some("1"), None, None, None));
        assert!(is_big_picture_env_vars(None, None, Some("1"), None, None));
        assert!(is_big_picture_env_vars(None, None, None, Some("1"), None));
        assert!(is_big_picture_env_vars(None, None, None, None, Some("gamescope")));
    }
}
