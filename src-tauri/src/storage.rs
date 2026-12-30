use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::catalog::PortRequiredFile;
use crate::config::default_data_dir;

const ROM_PLATFORM_SUBDIRS: &[&str] = &[
    "switch", "n64", "ps1", "ps2", "ps3", "ps4", "psp", "gamecube", "wii", "xbox360", "multi",
];
const BIOS_SUBDIRS: &[&str] = &["ps1", "ps2", "gamecube", "dreamcast"];
const FIRMWARE_SUBDIRS: &[&str] = &["switch", "ps3", "ps4"];

const FOLDER_README_TEXT: &str = r#"Hand Compiled — User Game Files Directory
=========================================

Place your legally dumped game files, BIOS images, encryption keys, and console
firmware in these folders so Hand Compiled can locate them automatically when
installing ports or running static recompilers:

  roms/      ($ROMS / $ROM)  Game ROMs, ISOs, and extracted game dumps (organized by console)
  bios/      ($BIOS)         Console BIOS images
  keys/      ($KEYS)         Console encryption keys (e.g. prod.keys)
  firmware/  ($FIRMWARE)     Console firmware dumps (e.g. firmware/switch/ for Switch NCAs)
  saves/     ($SAVES)        Shared save data and exports
  mods/      ($MODS)         Texture packs and LayeredFS mods
  logs/                      Exported build & launch verification logs for catalog PRs

You can always browse to any other folder or SD card during installation if your
files are stored elsewhere, or change this root directory in Settings -> General.
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaffoldedDirectories {
    pub root: String,
    pub roms: String,
    pub bios: String,
    pub keys: String,
    pub firmware: String,
    pub saves: String,
    pub mods: String,
    pub logs: String,
    pub tokens: HashMap<String, String>,
}

pub fn default_user_data_root() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(default_data_dir)
        .join("HandCompiled")
}

/// Creates the standard Hand Compiled user directory structure idempotently
/// (`roms/<console>`, `bios/`, `keys/`, `firmware/`, `saves/`, `mods/`) and
/// writes a `README.txt` if one does not already exist.
pub fn scaffold_user_directories(root_str: &str) -> Result<ScaffoldedDirectories, String> {
    let trimmed = root_str.trim();
    let root_path = if trimmed.is_empty() {
        default_user_data_root()
    } else {
        PathBuf::from(shellexpand::tilde(trimmed).into_owned())
    };

    let roms = root_path.join("roms");
    let bios = root_path.join("bios");
    let keys = root_path.join("keys");
    let firmware = root_path.join("firmware");
    let saves = root_path.join("saves");
    let mods = root_path.join("mods");
    let logs = root_path.join("logs");

    for dir in [&root_path, &roms, &bios, &keys, &firmware, &saves, &mods, &logs] {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to scaffold directory {}: {e}", dir.display()))?;
    }

    for sub in ROM_PLATFORM_SUBDIRS {
        let _ = fs::create_dir_all(roms.join(sub));
    }
    for sub in BIOS_SUBDIRS {
        let _ = fs::create_dir_all(bios.join(sub));
    }
    for sub in FIRMWARE_SUBDIRS {
        let _ = fs::create_dir_all(firmware.join(sub));
    }

    let readme_path = root_path.join("README.txt");
    if !readme_path.exists() {
        let _ = fs::write(&readme_path, FOLDER_README_TEXT);
    }

    let roms_s = roms.to_string_lossy().to_string();
    let bios_s = bios.to_string_lossy().to_string();
    let keys_s = keys.to_string_lossy().to_string();
    let firmware_s = firmware.to_string_lossy().to_string();
    let saves_s = saves.to_string_lossy().to_string();
    let mods_s = mods.to_string_lossy().to_string();

    let mut tokens = HashMap::new();
    tokens.insert("$ROMS".to_string(), roms_s.clone());
    tokens.insert("$ROM".to_string(), roms_s.clone());
    tokens.insert("$BIOS".to_string(), bios_s.clone());
    tokens.insert("$KEYS".to_string(), keys_s.clone());
    tokens.insert("$FIRMWARE".to_string(), firmware_s.clone());
    tokens.insert("$SAVES".to_string(), saves_s.clone());
    tokens.insert("$MODS".to_string(), mods_s.clone());

    Ok(ScaffoldedDirectories {
        root: root_path.to_string_lossy().to_string(),
        roms: roms_s,
        bios: bios_s,
        keys: keys_s,
        firmware: firmware_s,
        saves: saves_s,
        mods: mods_s,
        logs: logs.to_string_lossy().to_string(),
        tokens,
    })
}

/// Redacts local usernames and hex key/token material so exported verification logs
/// can be safely attached to public GitHub Pull Requests.
pub fn sanitize_log_line_for_pr(line: &str, home_dir: Option<&str>) -> String {
    let mut out = line.to_string();
    if let Some(home) = home_dir.filter(|h| h.len() > 1) {
        out = out.replace(home, "~");
    }
    let lower = out.to_lowercase();
    if lower.contains("prod.keys") && out.contains('=') {
        return "[REDACTED: key assignment line]".to_string();
    }
    // Redact 32+ hex-character key/token values assigned via `=` or `:`
    let bytes = out.as_bytes();
    let mut run = 0usize;
    for &b in bytes {
        if b.is_ascii_hexdigit() {
            run += 1;
            if run >= 32 {
                if lower.contains("key") || lower.contains("token") || lower.contains("secret") {
                    return "[REDACTED: sensitive key/token value]".to_string();
                }
            }
        } else {
            run = 0;
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaffoldedEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

/// Lists immediate files or folders inside a scaffolded directory token (e.g. `$ROMS/xbox`,
/// `$ROMS/switch`, `$KEYS`, `$FIRMWARE/switch`) so handheld users can pick assets in-app
/// without opening an OS file browser. Skips hidden files and macOS `._*` AppleDouble junk.
pub fn list_scaffolded_entries(
    token: &str,
    kind: &str,
    extensions: &[String],
    dirs: &ScaffoldedDirectories,
) -> Vec<ScaffoldedEntry> {
    let target = resolve_folder_token(token, dirs);
    let Ok(rd) = fs::read_dir(&target) else {
        return Vec::new();
    };
    let lower_exts: Vec<String> = extensions
        .iter()
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    let want_dir = kind.eq_ignore_ascii_case("directory");
    let want_any = kind.eq_ignore_ascii_case("any");

    let mut out = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.starts_with("._") {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let is_dir = meta.is_dir();
        if want_dir && !is_dir {
            continue;
        }
        if !want_dir && !want_any && is_dir {
            continue;
        }
        if !is_dir && !lower_exts.is_empty() {
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| lower_exts.iter().any(|w| w == &e.to_lowercase()));
            if !ext_ok {
                continue;
            }
        }
        out.push(ScaffoldedEntry {
            name,
            path: path.to_string_lossy().to_string(),
            is_dir,
            size_bytes: if is_dir { 0 } else { meta.len() },
        });
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedLogResult {
    pub file_path: String,
    pub line_count: usize,
}

#[allow(clippy::too_many_arguments)]
pub fn export_pr_log_file(
    logs_dir: &Path,
    manifest_id: &str,
    title: &str,
    command_preview: &str,
    hardware_profile: &str,
    distro_name: &str,
    is_immutable: bool,
    via_distrobox: bool,
    container: Option<&str>,
    exit_code: Option<i32>,
    duration_ms: Option<u64>,
    lines: &[String],
) -> Result<ExportedLogResult, String> {
    fs::create_dir_all(logs_dir)
        .map_err(|e| format!("Failed to create logs directory {}: {e}", logs_dir.display()))?;

    let home_str = dirs::home_dir().map(|p| p.to_string_lossy().to_string());
    let safe_id: String = manifest_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let filename = format!(
        "{}-{}.log",
        if safe_id.is_empty() { "hand-compiled" } else { &safe_id },
        stamp
    );
    let dest = logs_dir.join(filename);

    let mut content = String::new();
    content.push_str("# Hand Compiled — Verification Log (PR Attachment)\n");
    content.push_str(&format!("# Target: {manifest_id} ({title})\n"));
    content.push_str(&format!("# Hardware: {hardware_profile}\n"));
    content.push_str(&format!("# Linux Distro: {distro_name} (immutable={is_immutable})\n"));
    content.push_str(&format!(
        "# Execution: {}\n",
        if via_distrobox {
            format!("Distrobox ({})", container.unwrap_or("configured"))
        } else {
            "Native Host".to_string()
        }
    ));
    if let Some(code) = exit_code {
        content.push_str(&format!("# Exit Code: {code}\n"));
    }
    if let Some(ms) = duration_ms {
        content.push_str(&format!("# Duration: {:.2}s\n", ms as f64 / 1000.0));
    }
    content.push_str(&format!(
        "# Command: {}\n",
        sanitize_log_line_for_pr(command_preview, home_str.as_deref())
    ));
    content.push_str(&format!("# Exported (UTC): {}\n", chrono::Utc::now().to_rfc3339()));
    content.push_str("# ------------------------------------------------------------\n\n");

    for line in lines {
        content.push_str(&sanitize_log_line_for_pr(line, home_str.as_deref()));
        content.push('\n');
    }

    fs::write(&dest, content)
        .map_err(|e| format!("Failed to write log file {}: {e}", dest.display()))?;

    Ok(ExportedLogResult {
        file_path: dest.to_string_lossy().to_string(),
        line_count: lines.len(),
    })
}

/// Resolves a catalog folder token expression (e.g. `$ROMS/switch`, `$ROM/n64`,
/// `$KEYS`, `$FIRMWARE/switch`, `$BIOS`) into a real directory path under the
/// scaffolded user root. Rejects `..` traversal and ensures the target folder exists.
pub fn resolve_folder_token(expr: &str, dirs: &ScaffoldedDirectories) -> PathBuf {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return PathBuf::from(&dirs.root);
    }

    let (token, subpath) = match trimmed.split_once('/') {
        Some((t, rest)) => (t, Some(rest)),
        None => (trimmed, None),
    };

    let base = match dirs.tokens.get(token) {
        Some(resolved) => PathBuf::from(resolved),
        None => {
            if !trimmed.starts_with('$') {
                return PathBuf::from(shellexpand::tilde(trimmed).into_owned());
            }
            return PathBuf::from(&dirs.root);
        }
    };

    let mut final_path = base;
    if let Some(rest) = subpath {
        for comp in Path::new(rest).components() {
            if let Component::Normal(seg) = comp {
                final_path.push(seg);
            }
        }
    }

    let _ = fs::create_dir_all(&final_path);
    final_path
}

/// Scans the scaffolded default directories for any `required_files` entries whose
/// `target_filename` (or firmware `.nca` contents) already exists in place.
pub fn detect_prefilled_required_files(
    required_files: &[PortRequiredFile],
    dirs: &ScaffoldedDirectories,
) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for rf in required_files {
        let dir = resolve_folder_token(&rf.default_dir, dirs);
        if rf.kind == "file" {
            if let Some(ref target) = rf.target_filename {
                let candidate = dir.join(target);
                if candidate.is_file() {
                    found.insert(rf.id.clone(), candidate.to_string_lossy().to_string());
                }
            }
        } else if rf.kind == "directory" && rf.id.contains("firmware") {
            if let Ok(entries) = fs::read_dir(&dir) {
                let has_nca = entries.flatten().any(|e| {
                    e.path()
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("nca"))
                        .unwrap_or(false)
                });
                if has_nca {
                    found.insert(rf.id.clone(), dir.to_string_lossy().to_string());
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scaffolds_standard_directory_tree_and_readme() {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("HandCompiled");
        let dirs = scaffold_user_directories(root.to_str().unwrap()).unwrap();

        assert!(Path::new(&dirs.roms).join("switch").is_dir());
        assert!(Path::new(&dirs.roms).join("n64").is_dir());
        assert!(Path::new(&dirs.bios).is_dir());
        assert!(Path::new(&dirs.keys).is_dir());
        assert!(Path::new(&dirs.firmware).join("switch").is_dir());
        assert!(Path::new(&dirs.saves).is_dir());
        assert!(Path::new(&dirs.mods).is_dir());
        assert!(root.join("README.txt").is_file());
    }

    #[test]
    fn resolves_folder_tokens_and_blocks_traversal() {
        let tmp = tempdir().unwrap();
        let dirs = scaffold_user_directories(tmp.path().to_str().unwrap()).unwrap();

        assert_eq!(
            resolve_folder_token("$ROMS/switch", &dirs),
            PathBuf::from(&dirs.roms).join("switch")
        );
        assert_eq!(
            resolve_folder_token("$ROM/n64", &dirs),
            PathBuf::from(&dirs.roms).join("n64")
        );
        assert_eq!(resolve_folder_token("$KEYS", &dirs), PathBuf::from(&dirs.keys));
        assert_eq!(
            resolve_folder_token("$FIRMWARE/switch", &dirs),
            PathBuf::from(&dirs.firmware).join("switch")
        );
        // Traversal segments are stripped safely
        assert_eq!(
            resolve_folder_token("$KEYS/../../etc", &dirs),
            PathBuf::from(&dirs.keys).join("etc")
        );
    }

    #[test]
    fn detects_prefilled_keys_and_switch_firmware_in_scaffolded_folders() {
        let tmp = tempdir().unwrap();
        let dirs = scaffold_user_directories(tmp.path().to_str().unwrap()).unwrap();

        let keys_file = PathBuf::from(&dirs.keys).join("prod.keys");
        fs::write(&keys_file, "dummy").unwrap();
        let fw_dir = PathBuf::from(&dirs.firmware).join("switch");
        fs::write(fw_dir.join("0100000000000810.nca"), "dummy").unwrap();

        let reqs = vec![
            PortRequiredFile {
                id: "prod_keys".to_string(),
                label: "prod.keys".to_string(),
                kind: "file".to_string(),
                default_dir: "$KEYS".to_string(),
                extensions: vec!["keys".to_string()],
                target_filename: Some("prod.keys".to_string()),
                required: true,
                help_text: None,
            },
            PortRequiredFile {
                id: "switch_firmware".to_string(),
                label: "Switch Firmware".to_string(),
                kind: "directory".to_string(),
                default_dir: "$FIRMWARE/switch".to_string(),
                extensions: vec![],
                target_filename: None,
                required: true,
                help_text: None,
            },
        ];

        let detected = detect_prefilled_required_files(&reqs, &dirs);
        assert_eq!(
            detected.get("prod_keys").map(String::as_str),
            Some(keys_file.to_string_lossy().as_ref())
        );
        assert_eq!(
            detected.get("switch_firmware").map(String::as_str),
            Some(fw_dir.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn exports_sanitized_pr_log_file_with_system_header() {
        let tmp = tempdir().unwrap();
        let logs_dir = tmp.path().join("logs");
        let lines = vec![
            "Building /home/deck/HandCompiled/roms/switch/smm2".to_string(),
            "token=0123456789abcdef0123456789abcdef01234567".to_string(),
            "Build succeeded.".to_string(),
        ];
        assert_eq!(
            sanitize_log_line_for_pr(&lines[0], Some("/home/deck")),
            "Building ~/HandCompiled/roms/switch/smm2"
        );
        assert!(sanitize_log_line_for_pr(&lines[1], None).contains("REDACTED"));

        let res = export_pr_log_file(
            &logs_dir,
            "smm2recomp",
            "Install Port: SMM2 Recomp",
            "make -C recomp smm2",
            "ROG Ally",
            "Bazzite",
            true,
            true,
            Some("recomp-dev"),
            Some(0),
            Some(12400),
            &lines,
        )
        .unwrap();
        let saved = fs::read_to_string(&res.file_path).unwrap();
        assert!(saved.contains("# Hardware: ROG Ally"));
        assert!(saved.contains("# Linux Distro: Bazzite (immutable=true)"));
        assert!(saved.contains("REDACTED"));
        assert!(saved.contains("Build succeeded."));
    }

    #[test]
    fn lists_scaffolded_entries_filtered_by_kind_and_extension() {
        let tmp = tempdir().unwrap();
        let dirs = scaffold_user_directories(tmp.path().to_str().unwrap()).unwrap();
        let xbox_dir = Path::new(&dirs.roms).join("xbox");
        fs::create_dir_all(&xbox_dir).unwrap();
        fs::write(xbox_dir.join("Halo.iso"), b"iso").unwrap();
        fs::write(xbox_dir.join("._Halo.iso"), b"junk").unwrap();
        fs::write(xbox_dir.join("readme.txt"), b"txt").unwrap();
        fs::create_dir_all(xbox_dir.join("ExtractedDisc")).unwrap();

        let isos = list_scaffolded_entries("$ROMS/xbox", "file", &["iso".into()], &dirs);
        assert_eq!(isos.len(), 1);
        assert_eq!(isos[0].name, "Halo.iso");

        let folders = list_scaffolded_entries("$ROMS/xbox", "directory", &[], &dirs);
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].name, "ExtractedDisc");

        let both = list_scaffolded_entries("$ROMS/xbox", "any", &["iso".into()], &dirs);
        assert_eq!(both.len(), 2);
        assert!(both[0].is_dir);
        assert_eq!(both[1].name, "Halo.iso");
    }
}
