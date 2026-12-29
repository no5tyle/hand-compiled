use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::config::default_data_dir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecompMode {
    Standalone,
    CliRecompiler,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputFieldKind {
    Directory,
    File,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolInstallMethod {
    GitPython,
    GitCmake,
    GitCargo,
    GitCloneOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInstallSpec {
    pub method: ToolInstallMethod,
    pub install_dir: String,
    /// Relative path inside `install_dir` used to detect if the tool is installed
    pub check_binary: String,
    #[serde(default)]
    pub post_install_commands: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecompilerInputField {
    pub key: String,
    pub label: String,
    pub kind: InputFieldKind,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub default_value: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub help_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandaloneConfig {
    /// Path to pre-built executable or AppImage (relative to manifest dir or absolute)
    pub binary_path: String,
    #[serde(default)]
    pub working_dir: Option<String>,
    #[serde(default)]
    pub launch_args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Optional rebuild command if the user wants to compile/update from source
    #[serde(default)]
    pub build_command: Option<String>,
    #[serde(default)]
    pub build_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliRecompilerConfig {
    /// Executable invoked for recompilation, e.g. "python3"
    pub command: String,
    /// Argument templates with `{key}` placeholders, e.g. ["switchrecomp.py", "{exefs_romfs_dir}", "-o", "{output_dir}"]
    pub args_template: Vec<String>,
    /// Working directory containing the recompiler tool/scripts
    #[serde(default)]
    pub working_dir: Option<String>,
    /// Named input parameters collected in the UI
    #[serde(default)]
    pub inputs: Vec<RecompilerInputField>,
    /// Relative name or template for the compiled output binary (e.g. "{output_dir}/recomp_game")
    #[serde(default)]
    pub expected_output_binary: Option<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Whether compilation should prefer Distrobox on immutable distros (default true)
    #[serde(default = "default_true")]
    pub prefer_distrobox: bool,
    /// Optional installation / update instructions for one-click setup
    #[serde(default)]
    pub install: Option<ToolInstallSpec>,
}

fn default_true() -> bool {
    true
}

fn default_schema_version() -> u32 {
    1
}

/// Canonical `recomplauncher.json` manifest schema supporting both
/// pre-built standalone game recomps and generic CLI recompilers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecompManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub game_title: Option<String>,
    #[serde(default = "default_platform")]
    pub platform: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub repo_url: Option<String>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub hero_art: Option<String>,
    #[serde(default)]
    pub logo_art: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub mode: RecompMode,
    #[serde(default)]
    pub requires_mmap_min_addr_zero: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub standalone: Option<StandaloneConfig>,
    #[serde(default)]
    pub recompiler: Option<CliRecompilerConfig>,
    /// Populated at runtime when loaded from a `recomplauncher.json` on disk
    #[serde(default)]
    pub manifest_path: Option<String>,
}

fn default_platform() -> String {
    "Multi".to_string()
}

fn default_version() -> String {
    "1.0.0".to_string()
}

impl RecompManifest {
    /// Resolve relative paths inside a manifest relative to its containing directory.
    pub fn resolve_relative_paths(&mut self, manifest_dir: &Path) {
        if let Some(ref mut standalone) = self.standalone {
            standalone.binary_path = resolve_path_if_relative(&standalone.binary_path, manifest_dir);
            if let Some(ref wd) = standalone.working_dir {
                standalone.working_dir = Some(resolve_path_if_relative(wd, manifest_dir));
            } else {
                standalone.working_dir = Some(manifest_dir.to_string_lossy().to_string());
            }
        }
        if let Some(ref mut recomp) = self.recompiler {
            if let Some(ref wd) = recomp.working_dir {
                recomp.working_dir = Some(resolve_path_if_relative(wd, manifest_dir));
            } else {
                recomp.working_dir = Some(manifest_dir.to_string_lossy().to_string());
            }
        }
        for art in [&mut self.cover_art, &mut self.hero_art, &mut self.logo_art, &mut self.icon] {
            if let Some(ref val) = art {
                if !val.starts_with("http://") && !val.starts_with("https://") {
                    *art = Some(resolve_path_if_relative(val, manifest_dir));
                }
            }
        }
    }
}

fn resolve_path_if_relative(raw: &str, base_dir: &Path) -> String {
    let expanded = shellexpand::tilde(raw).into_owned();
    let p = Path::new(&expanded);
    if p.is_absolute() {
        expanded
    } else {
        base_dir.join(p).to_string_lossy().to_string()
    }
}

/// Interpolate `{placeholder}` tokens across an argument list.
/// Empty optional placeholders like `{extra_args}` are cleanly omitted if empty;
/// space-separated extra args are split when the key is `extra_args`.
pub fn render_args_template(
    template: &[String],
    values: &HashMap<String, String>,
) -> Result<Vec<String>, String> {
    let mut rendered = Vec::with_capacity(template.len());
    for arg in template {
        let mut current = arg.clone();
        for (k, v) in values {
            let token = format!("{{{k}}}");
            if current == token && k == "extra_args" {
                let parts: Vec<String> = v
                    .split_whitespace()
                    .map(|s| s.to_string())
                    .collect();
                rendered.extend(parts);
                current.clear();
                break;
            }
            if current.contains(&token) {
                let expanded_val = shellexpand::tilde(v).into_owned();
                current = current.replace(&token, &expanded_val);
            }
        }
        if current.is_empty() {
            continue;
        }
        if let (Some(start), Some(end)) = (current.find('{'), current.find('}')) {
            if start < end {
                let missing = &current[start + 1..end];
                return Err(format!("Missing required parameter: '{missing}'"));
            }
        }
        rendered.push(current);
    }
    Ok(rendered)
}

pub fn render_string_template(template: &str, values: &HashMap<String, String>) -> String {
    let mut out = template.to_string();
    for (k, v) in values {
        let token = format!("{{{k}}}");
        let expanded_val = shellexpand::tilde(v).into_owned();
        out = out.replace(&token, &expanded_val);
    }
    out
}

/// Check if a file starts with the Linux ELF magic bytes (`\x7fELF`).
pub fn is_elf_binary(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 4];
    f.read_exact(&mut header).is_ok() && header == [0x7f, b'E', b'L', b'F']
}

/// Locate a freshly compiled binary after a CLI recompiler succeeds:
/// 1. Check `expected_binary` first if it exists on disk.
/// 2. Otherwise scan `output_dir` (and `output_dir/build`) for the newest ELF binary or `.AppImage`.
pub fn discover_compiled_binary(
    expected_binary: Option<&str>,
    output_dir: Option<&str>,
) -> Option<PathBuf> {
    if let Some(exp) = expected_binary {
        let p = PathBuf::from(shellexpand::tilde(exp).into_owned());
        if p.is_file() {
            return Some(p);
        }
    }

    let out_str = output_dir?;
    let out_path = PathBuf::from(shellexpand::tilde(out_str).into_owned());
    if !out_path.is_dir() {
        return None;
    }

    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for search_dir in [out_path.clone(), out_path.join("build")] {
        let Ok(entries) = fs::read_dir(&search_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_appimage = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("appimage"))
                .unwrap_or(false);
            if is_appimage || is_elf_binary(&path) {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                candidates.push((mtime, path));
            }
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

/// Auto-generates a `recomplauncher.json` manifest next to a newly compiled binary
/// and returns the resulting standalone `RecompManifest` ready for the Library.
pub fn write_generated_manifest(
    source_recompiler: &RecompManifest,
    compiled_binary: &Path,
    output_dir: &Path,
) -> Result<RecompManifest, String> {
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("Failed to ensure output dir: {e}"))?;

    let folder_title = output_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Compiled Game");

    let display_name = folder_title
        .replace(['-', '_'], " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");

    let slug: String = display_name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();

    let rel_binary = compiled_binary
        .strip_prefix(output_dir)
        .map(|rel| format!("./{}", rel.to_string_lossy()))
        .unwrap_or_else(|_| compiled_binary.to_string_lossy().to_string());

    let mut disk_manifest = RecompManifest {
        schema_version: 1,
        id: format!("{}-{}", source_recompiler.platform.to_lowercase().replace(' ', ""), slug),
        name: display_name,
        game_title: Some(format!("Compiled with {}", source_recompiler.name)),
        platform: source_recompiler.platform.clone(),
        version: "1.0.0".to_string(),
        description: format!(
            "Automatically registered {} static recompilation built using {}.",
            source_recompiler.platform, source_recompiler.name
        ),
        author: Some(source_recompiler.name.clone()),
        repo_url: source_recompiler.repo_url.clone(),
        cover_art: None,
        hero_art: None,
        logo_art: None,
        icon: None,
        mode: RecompMode::Standalone,
        requires_mmap_min_addr_zero: source_recompiler.requires_mmap_min_addr_zero,
        tags: vec![source_recompiler.platform.clone(), "Recomp".to_string()],
        standalone: Some(StandaloneConfig {
            binary_path: rel_binary,
            working_dir: Some(".".to_string()),
            launch_args: vec![],
            env: HashMap::new(),
            build_command: None,
            build_args: vec![],
        }),
        recompiler: None,
        manifest_path: None,
    };

    let manifest_file = output_dir.join("recomplauncher.json");
    let json = serde_json::to_string_pretty(&disk_manifest)
        .map_err(|e| format!("Failed to serialize generated manifest: {e}"))?;
    fs::write(&manifest_file, json)
        .map_err(|e| format!("Failed to write {}: {e}", manifest_file.display()))?;

    disk_manifest.manifest_path = Some(manifest_file.to_string_lossy().to_string());
    disk_manifest.resolve_relative_paths(output_dir);
    Ok(disk_manifest)
}

pub fn library_store_path() -> PathBuf {
    default_data_dir().join("library.json")
}

/// Curated catalog of top community static recompilers for handheld-targeted consoles
/// (Switch, PSP, PS1, PS2, PS3, PS4, N64, GameCube/Wii, Xbox 360) plus example standalone entries.
pub fn builtin_starter_manifests() -> Vec<RecompManifest> {
    vec![
        // --- Generic CLI Recompilers (by Console) ---
        RecompManifest {
            schema_version: 1,
            id: "switch2recomp".to_string(),
            name: "Switch2RECOMP".to_string(),
            game_title: Some("Nintendo Switch / Switch 2 Static Recompiler".to_string()),
            platform: "Switch".to_string(),
            version: "0.4.0".to_string(),
            description: "Translates Nintendo Switch AArch64 ExeFS modules and RomFS assets ahead-of-time into native C/C++ Linux binaries.".to_string(),
            author: Some("SwitchRECOMP-Dev".to_string()),
            repo_url: Some("https://github.com/SwitchRECOMP-Dev/Switch2RECOMP".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: true,
            tags: vec!["Switch".to_string(), "AArch64".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "python3".to_string(),
                args_template: vec![
                    "switchrecomp.py".to_string(),
                    "{exefs_romfs_dir}".to_string(),
                    "-o".to_string(),
                    "{output_dir}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/switch2recomp".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "exefs_romfs_dir".to_string(),
                        label: "ExeFS / RomFS Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "/home/deck/Games/Switch/MyTitle".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("Folder containing dumped exefs/ and romfs/ subdirectories.".to_string()),
                    },
                    RecompilerInputField {
                        key: "output_dir".to_string(),
                        label: "Output Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "~/.local/share/hand-compiled/compiled/switch-title".to_string(),
                        default_value: "~/.local/share/hand-compiled/compiled/switch-title".to_string(),
                        required: true,
                        help_text: Some("Destination folder for generated source and compiled executable.".to_string()),
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "--jobs 8 --optimize".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: Some("Optional arguments forwarded to switchrecomp.py.".to_string()),
                    },
                ],
                expected_output_binary: Some("{output_dir}/game_recomp".to_string()),
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitPython,
                    install_dir: "~/.local/share/hand-compiled/tools/switch2recomp".to_string(),
                    check_binary: "switchrecomp.py".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "psprecomp".to_string(),
            name: "psprecomp".to_string(),
            game_title: Some("PlayStation Portable (Allegrex MIPS) Recompiler".to_string()),
            platform: "PSP".to_string(),
            version: "0.2.0".to_string(),
            description: "Statically recompiles PSP Allegrex MIPS PRX/ELF binaries into native C++ linked against a host GU/GE and kernel runtime.".to_string(),
            author: Some("sp00nznet".to_string()),
            repo_url: Some("https://github.com/sp00nznet/psprecomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: false,
            tags: vec!["PSP".to_string(), "MIPS".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./psprecomp".to_string(),
                args_template: vec![
                    "{psp_binary}".to_string(),
                    "-o".to_string(),
                    "{output_dir}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/psprecomp/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "psp_binary".to_string(),
                        label: "PSP EBOOT.BIN / ISO".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/PSP/Game/EBOOT.BIN".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("Decrypted PSP executable (EBOOT.BIN / PRX / ELF) or ISO image.".to_string()),
                    },
                    RecompilerInputField {
                        key: "output_dir".to_string(),
                        label: "Output Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "~/.local/share/hand-compiled/compiled/psp-title".to_string(),
                        default_value: "~/.local/share/hand-compiled/compiled/psp-title".to_string(),
                        required: true,
                        help_text: None,
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "--build-native".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: Some("{output_dir}/psp_recomp".to_string()),
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/psprecomp".to_string(),
                    check_binary: "build/psprecomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "psxrecomp".to_string(),
            name: "psxrecomp".to_string(),
            game_title: Some("PlayStation 1 (MIPS R3000A) Static Recompiler".to_string()),
            platform: "PS1".to_string(),
            version: "0.3.0".to_string(),
            description: "RetroPortingToolKit static recompiler translating PS1 MIPS R3000A executables and disc overlays into native C++ applications.".to_string(),
            author: Some("RetroPortingToolKit".to_string()),
            repo_url: Some("https://github.com/RetroPortingToolKit/psxrecomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: false,
            tags: vec!["PS1".to_string(), "MIPS".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./psxrecomp".to_string(),
                args_template: vec![
                    "{psx_image}".to_string(),
                    "-o".to_string(),
                    "{output_dir}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/psxrecomp/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "psx_image".to_string(),
                        label: "PS1 Executable or Disc Image".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/PS1/SLUS_000.00".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("PS-EXE binary or CUE/BIN disc dump.".to_string()),
                    },
                    RecompilerInputField {
                        key: "output_dir".to_string(),
                        label: "Output Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "~/.local/share/hand-compiled/compiled/ps1-title".to_string(),
                        default_value: "~/.local/share/hand-compiled/compiled/ps1-title".to_string(),
                        required: true,
                        help_text: None,
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "--overlays".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: Some("{output_dir}/psx_recomp".to_string()),
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/psxrecomp".to_string(),
                    check_binary: "build/psxrecomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "ps2recomp".to_string(),
            name: "PS2Recomp".to_string(),
            game_title: Some("PlayStation 2 (Emotion Engine) Static Recompiler".to_string()),
            platform: "PS2".to_string(),
            version: "0.4.0".to_string(),
            description: "Parses PlayStation 2 ELF executables, decodes Emotion Engine MIPS R5900 instructions, and emits native C++ source code.".to_string(),
            author: Some("ran-j".to_string()),
            repo_url: Some("https://github.com/ran-j/PS2Recomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: false,
            tags: vec!["PS2".to_string(), "MIPS R5900".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./ps2recomp".to_string(),
                args_template: vec![
                    "{config_toml}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/ps2recomp/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "config_toml".to_string(),
                        label: "PS2Recomp Config (TOML)".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/PS2/game_recomp.toml".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("TOML specifying the PS2 ELF binary, output directory, and patches.".to_string()),
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "--single-file".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: None,
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/ps2recomp".to_string(),
                    check_binary: "build/ps2recomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "ps3recomp".to_string(),
            name: "ps3recomp".to_string(),
            game_title: Some("PlayStation 3 (Cell PPU) Static Recompiler".to_string()),
            platform: "PS3".to_string(),
            version: "0.2.0".to_string(),
            description: "PowerPC / Cell Broadband Engine static analysis and recompilation toolkit with native LV2/RSX runtime stubs.".to_string(),
            author: Some("sp00nznet".to_string()),
            repo_url: Some("https://github.com/sp00nznet/ps3recomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: true,
            tags: vec!["PS3".to_string(), "Cell PPU".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./ps3recomp".to_string(),
                args_template: vec![
                    "{eboot_elf}".to_string(),
                    "-o".to_string(),
                    "{output_dir}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/ps3recomp/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "eboot_elf".to_string(),
                        label: "Decrypted EBOOT.ELF".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/PS3/USRDIR/EBOOT.ELF".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("Decrypted PS3 PPU ELF extracted from EBOOT.BIN.".to_string()),
                    },
                    RecompilerInputField {
                        key: "output_dir".to_string(),
                        label: "Output Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "~/.local/share/hand-compiled/compiled/ps3-title".to_string(),
                        default_value: "~/.local/share/hand-compiled/compiled/ps3-title".to_string(),
                        required: true,
                        help_text: None,
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "--ppu-only".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: Some("{output_dir}/ps3_recomp".to_string()),
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/ps3recomp".to_string(),
                    check_binary: "build/ps3recomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "ps4recomp".to_string(),
            name: "PS4Recomp".to_string(),
            game_title: Some("PlayStation 4 Ahead-of-Time Recompiler".to_string()),
            platform: "PS4".to_string(),
            version: "0.1.0".to_string(),
            description: "Experimental AOT recompiler translating PlayStation 4 x86-64 ELF modules into native executables with host runtime shims.".to_string(),
            author: Some("wie-project".to_string()),
            repo_url: Some("https://github.com/wie-project/PS4Recomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: true,
            tags: vec!["PS4".to_string(), "Experimental".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./ps4recomp".to_string(),
                args_template: vec![
                    "{eboot_bin}".to_string(),
                    "-o".to_string(),
                    "{output_dir}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/ps4recomp/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "eboot_bin".to_string(),
                        label: "PS4 eboot.bin / ELF".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/PS4/CUSA00000/eboot.bin".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("Decrypted PS4 application ELF from a dumped package.".to_string()),
                    },
                    RecompilerInputField {
                        key: "output_dir".to_string(),
                        label: "Output Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "~/.local/share/hand-compiled/compiled/ps4-title".to_string(),
                        default_value: "~/.local/share/hand-compiled/compiled/ps4-title".to_string(),
                        required: true,
                        help_text: None,
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "--target linux".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: Some("{output_dir}/ps4_recomp".to_string()),
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/ps4recomp".to_string(),
                    check_binary: "build/ps4recomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "n64recomp".to_string(),
            name: "N64Recomp".to_string(),
            game_title: Some("Nintendo 64 (MIPS) Static Recompiler".to_string()),
            platform: "N64".to_string(),
            version: "1.1.0".to_string(),
            description: "Statically recompiles Nintendo 64 MIPS ROMs into portable C code for native widescreen, high-framerate Linux builds.".to_string(),
            author: Some("N64Recomp".to_string()),
            repo_url: Some("https://github.com/N64Recomp/N64Recomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: false,
            tags: vec!["N64".to_string(), "MIPS".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./N64Recomp".to_string(),
                args_template: vec![
                    "{recomp_toml}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/n64recomp/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "recomp_toml".to_string(),
                        label: "Recompiler Config (TOML)".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/N64/game.toml".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("TOML specifying the ROM, ELF symbols, and output C directory.".to_string()),
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: None,
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/n64recomp".to_string(),
                    check_binary: "build/N64Recomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "gekko-recomp".to_string(),
            name: "GekkoRecomp".to_string(),
            game_title: Some("GameCube / Wii (PowerPC Gekko) Recompiler".to_string()),
            platform: "GameCube".to_string(),
            version: "0.2.0".to_string(),
            description: "Statically translates GameCube and Wii PowerPC .dol executables into native host code with hardware abstraction runtimes.".to_string(),
            author: Some("Producdevity".to_string()),
            repo_url: Some("https://github.com/Producdevity/gekko-recomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: false,
            tags: vec!["GameCube".to_string(), "Wii".to_string(), "PowerPC".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./gekko-recomp".to_string(),
                args_template: vec![
                    "{dol_or_iso}".to_string(),
                    "-o".to_string(),
                    "{output_dir}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/gekko-recomp/target/release".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "dol_or_iso".to_string(),
                        label: "GameCube .DOL or .ISO".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/GameCube/main.dol".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("Extracted PowerPC .dol binary or GameCube disc image.".to_string()),
                    },
                    RecompilerInputField {
                        key: "output_dir".to_string(),
                        label: "Output Directory".to_string(),
                        kind: InputFieldKind::Directory,
                        placeholder: "~/.local/share/hand-compiled/compiled/gc-title".to_string(),
                        default_value: "~/.local/share/hand-compiled/compiled/gc-title".to_string(),
                        required: true,
                        help_text: None,
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: Some("{output_dir}/gekko_recomp".to_string()),
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCargo,
                    install_dir: "~/.local/share/hand-compiled/tools/gekko-recomp".to_string(),
                    check_binary: "target/release/gekko-recomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "xenon-recomp-cli".to_string(),
            name: "XenonRecomp".to_string(),
            game_title: Some("Xbox 360 (Xenon PowerPC) Static Recompiler".to_string()),
            platform: "Xbox 360".to_string(),
            version: "0.3.0".to_string(),
            description: "Statically recompiles Xbox 360 PowerPC XEX executables into C++ source files (pairs with XenosRecomp for shaders).".to_string(),
            author: Some("hedge-dev".to_string()),
            repo_url: Some("https://github.com/hedge-dev/XenonRecomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::CliRecompiler,
            requires_mmap_min_addr_zero: true,
            tags: vec!["Xbox 360".to_string(), "PowerPC".to_string()],
            standalone: None,
            recompiler: Some(CliRecompilerConfig {
                command: "./XenonRecomp".to_string(),
                args_template: vec![
                    "{toml_config}".to_string(),
                    "{ppc_context_header}".to_string(),
                    "{extra_args}".to_string(),
                ],
                working_dir: Some("~/.local/share/hand-compiled/tools/xenon-recomp-cli/build".to_string()),
                inputs: vec![
                    RecompilerInputField {
                        key: "toml_config".to_string(),
                        label: "Recompiler TOML Config".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "/home/deck/Games/Xbox360/game_recomp.toml".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: Some("TOML describing the XEX path, output folder, and switch tables.".to_string()),
                    },
                    RecompilerInputField {
                        key: "ppc_context_header".to_string(),
                        label: "PPC Context Header".to_string(),
                        kind: InputFieldKind::File,
                        placeholder: "~/.local/share/hand-compiled/tools/xenon-recomp-cli/ppc_context.h".to_string(),
                        default_value: String::new(),
                        required: true,
                        help_text: None,
                    },
                    RecompilerInputField {
                        key: "extra_args".to_string(),
                        label: "Extra CLI Flags".to_string(),
                        kind: InputFieldKind::Text,
                        placeholder: "".to_string(),
                        default_value: String::new(),
                        required: false,
                        help_text: None,
                    },
                ],
                expected_output_binary: None,
                env: HashMap::new(),
                prefer_distrobox: true,
                install: Some(ToolInstallSpec {
                    method: ToolInstallMethod::GitCmake,
                    install_dir: "~/.local/share/hand-compiled/tools/xenon-recomp-cli".to_string(),
                    check_binary: "build/XenonRecomp".to_string(),
                    post_install_commands: vec![],
                }),
            }),
            manifest_path: None,
        },
        // --- Example Standalone Pre-Built Recomps ---
        RecompManifest {
            schema_version: 1,
            id: "zelda64-recomp-sample".to_string(),
            name: "Zelda 64: Recompiled".to_string(),
            game_title: Some("Majora's Mask".to_string()),
            platform: "N64".to_string(),
            version: "1.2.1".to_string(),
            description: "Standalone pre-built N64 static recompilation with native widescreen, high framerate, RT64 Vulkan renderer, and full controller support.".to_string(),
            author: Some("Zelda64Recomp".to_string()),
            repo_url: Some("https://github.com/Zelda64Recomp/Zelda64Recomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::Standalone,
            requires_mmap_min_addr_zero: false,
            tags: vec!["N64".to_string(), "Standalone".to_string()],
            standalone: Some(StandaloneConfig {
                binary_path: "~/.local/share/hand-compiled/recomps/Zelda64Recomp/Zelda64Recompiled".to_string(),
                working_dir: Some("~/.local/share/hand-compiled/recomps/Zelda64Recomp".to_string()),
                launch_args: vec![],
                env: HashMap::new(),
                build_command: None,
                build_args: vec![],
            }),
            recompiler: None,
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "unleashed-recomp-sample".to_string(),
            name: "Unleashed Recompiled".to_string(),
            game_title: Some("Sonic Unleashed".to_string()),
            platform: "Xbox 360".to_string(),
            version: "1.0.3".to_string(),
            description: "Pre-built Xbox 360 static recompilation. Requires vm.mmap_min_addr=0 on Linux to map low console virtual addresses.".to_string(),
            author: Some("hedge-dev".to_string()),
            repo_url: Some("https://github.com/hedge-dev/UnleashedRecomp".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::Standalone,
            requires_mmap_min_addr_zero: true,
            tags: vec!["Xbox 360".to_string(), "Standalone".to_string()],
            standalone: Some(StandaloneConfig {
                binary_path: "~/.local/share/hand-compiled/recomps/UnleashedRecomp/UnleashedRecomp".to_string(),
                working_dir: Some("~/.local/share/hand-compiled/recomps/UnleashedRecomp".to_string()),
                launch_args: vec![],
                env: HashMap::new(),
                build_command: Some("cmake".to_string()),
                build_args: vec!["--build".to_string(), "build".to_string(), "--parallel".to_string()],
            }),
            recompiler: None,
            manifest_path: None,
        },
        RecompManifest {
            schema_version: 1,
            id: "starfox64-recomp-sample".to_string(),
            name: "Starship".to_string(),
            game_title: Some("Star Fox 64".to_string()),
            platform: "N64".to_string(),
            version: "1.0.0".to_string(),
            description: "Native Linux desktop and handheld port loaded from a recomplauncher.json manifest with 60 FPS and analog controller support.".to_string(),
            author: Some("HarbourMasters".to_string()),
            repo_url: Some("https://github.com/HarbourMasters/Starship".to_string()),
            cover_art: None,
            hero_art: None,
            logo_art: None,
            icon: None,
            mode: RecompMode::Standalone,
            requires_mmap_min_addr_zero: false,
            tags: vec!["N64".to_string(), "Standalone".to_string()],
            standalone: Some(StandaloneConfig {
                binary_path: "~/.local/share/hand-compiled/recomps/Starship/Starship.appimage".to_string(),
                working_dir: Some("~/.local/share/hand-compiled/recomps/Starship".to_string()),
                launch_args: vec![],
                env: HashMap::new(),
                build_command: None,
                build_args: vec![],
            }),
            recompiler: None,
            manifest_path: None,
        },
    ]
}

/// Load persisted library entries and merge any discovered `recomplauncher.json` files
/// from configured library directories.
pub fn load_library(scan_dirs: &[String]) -> Vec<RecompManifest> {
    let store_path = library_store_path();
    let mut entries: Vec<RecompManifest> = match fs::read_to_string(&store_path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|_| builtin_starter_manifests()),
        Err(_) => {
            let defaults = builtin_starter_manifests();
            let _ = save_library(&defaults);
            defaults
        }
    };

    for dir_str in scan_dirs {
        let expanded = shellexpand::tilde(dir_str).into_owned();
        let root = PathBuf::from(expanded);
        if root.is_dir() {
            for discovered in scan_dir_for_manifests(&root, 4) {
                upsert_manifest_in_vec(&mut entries, discovered);
            }
        }
    }

    entries
}

pub fn save_library(entries: &[RecompManifest]) -> Result<(), String> {
    let path = library_store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create library directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("Failed to serialize library: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to save library: {e}"))?;
    Ok(())
}

pub fn parse_manifest_file(path: &Path) -> Result<RecompManifest, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let mut manifest: RecompManifest = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid recomplauncher.json ({}): {e}", path.display()))?;
    manifest.manifest_path = Some(path.to_string_lossy().to_string());
    if let Some(parent) = path.parent() {
        manifest.resolve_relative_paths(parent);
    }
    Ok(manifest)
}

pub fn scan_dir_for_manifests(dir: &Path, max_depth: usize) -> Vec<RecompManifest> {
    let mut found = Vec::new();
    scan_recursive(dir, max_depth, &mut found);
    found
}

fn scan_recursive(dir: &Path, depth_remaining: usize, found: &mut Vec<RecompManifest>) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                if name.eq_ignore_ascii_case("recomplauncher.json") {
                    if let Ok(manifest) = parse_manifest_file(&path) {
                        found.push(manifest);
                    }
                }
            }
        } else if path.is_dir() && depth_remaining > 0 {
            scan_recursive(&path, depth_remaining - 1, found);
        }
    }
}

pub fn upsert_manifest_in_vec(entries: &mut Vec<RecompManifest>, manifest: RecompManifest) {
    if let Some(existing) = entries.iter_mut().find(|e| e.id == manifest.id) {
        *existing = manifest;
    } else {
        entries.push(manifest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn starter_catalog_covers_handheld_consoles() {
        let starters = builtin_starter_manifests();
        let platforms: Vec<&str> = starters
            .iter()
            .filter(|m| m.mode == RecompMode::CliRecompiler)
            .map(|m| m.platform.as_str())
            .collect();
        for expected in ["Switch", "PSP", "PS1", "PS2", "PS3", "PS4", "N64", "GameCube", "Xbox 360"]
        {
            assert!(
                platforms.contains(&expected),
                "Missing CLI recompiler for {expected}"
            );
        }
    }

    #[test]
    fn discovers_elf_and_auto_generates_recomplauncher_json() {
        let dir = tempdir().unwrap();
        let out_dir = dir.path().join("metroid-prime-recomp");
        fs::create_dir_all(&out_dir).unwrap();
        let elf_path = out_dir.join("metroid_recomp");
        fs::write(&elf_path, b"\x7fELF\x02\x01\x01\x00dummy-binary").unwrap();

        let found = discover_compiled_binary(None, Some(out_dir.to_str().unwrap())).unwrap();
        assert_eq!(found, elf_path);

        let switch_tool = builtin_starter_manifests()
            .into_iter()
            .find(|m| m.id == "switch2recomp")
            .unwrap();

        let generated = write_generated_manifest(&switch_tool, &found, &out_dir).unwrap();
        assert_eq!(generated.mode, RecompMode::Standalone);
        assert_eq!(generated.name, "Metroid Prime Recomp");
        assert!(out_dir.join("recomplauncher.json").exists());
    }

    #[test]
    fn interpolates_switch2recomp_args_cleanly() {
        let template = vec![
            "switchrecomp.py".to_string(),
            "{exefs_romfs_dir}".to_string(),
            "-o".to_string(),
            "{output_dir}".to_string(),
            "{extra_args}".to_string(),
        ];
        let mut values = HashMap::new();
        values.insert("exefs_romfs_dir".to_string(), "/games/dump".to_string());
        values.insert("output_dir".to_string(), "/games/out".to_string());
        values.insert("extra_args".to_string(), "--jobs 8 --release".to_string());

        let args = render_args_template(&template, &values).unwrap();
        assert_eq!(
            args,
            vec![
                "switchrecomp.py",
                "/games/dump",
                "-o",
                "/games/out",
                "--jobs",
                "8",
                "--release"
            ]
        );
    }

    #[test]
    fn omits_empty_extra_args_and_rejects_missing_required() {
        let template = vec![
            "switchrecomp.py".to_string(),
            "{exefs_romfs_dir}".to_string(),
            "-o".to_string(),
            "{output_dir}".to_string(),
            "{extra_args}".to_string(),
        ];
        let mut values = HashMap::new();
        values.insert("exefs_romfs_dir".to_string(), "/games/dump".to_string());
        values.insert("output_dir".to_string(), "/games/out".to_string());
        values.insert("extra_args".to_string(), "".to_string());

        let args = render_args_template(&template, &values).unwrap();
        assert_eq!(args, vec!["switchrecomp.py", "/games/dump", "-o", "/games/out"]);

        values.remove("output_dir");
        assert!(render_args_template(&template, &values).is_err());
    }

    #[test]
    fn scans_and_resolves_recomplauncher_json() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path().join("starfox-recomp");
        fs::create_dir_all(&game_dir).unwrap();
        let manifest_path = game_dir.join("recomplauncher.json");
        fs::write(
            &manifest_path,
            r#"{
                "schema_version": 1,
                "id": "starfox64-recomp",
                "name": "Star Fox 64 Recompiled",
                "platform": "N64",
                "version": "1.0.0",
                "mode": "standalone",
                "requires_mmap_min_addr_zero": false,
                "standalone": {
                    "binary_path": "./StarFox64Recompiled"
                }
            }"#,
        )
        .unwrap();

        let scanned = scan_dir_for_manifests(dir.path(), 3);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].id, "starfox64-recomp");
        let bin = &scanned[0].standalone.as_ref().unwrap().binary_path;
        assert!(bin.ends_with("starfox-recomp/./StarFox64Recompiled") || bin.ends_with("starfox-recomp/StarFox64Recompiled"));
    }
}
