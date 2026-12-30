use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::config::default_data_dir;
use crate::deps::EntryDependencies;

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
    pub default_dir: Option<String>,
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
    /// Declarative in-place update spec embedded into generated recomplauncher.json manifests
    #[serde(default)]
    pub update: Option<UpdateSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStrategy {
    GithubRelease,
    GithubReleaseFlatpak,
    BuildRecipe,
    RecompilerCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSpec {
    pub strategy: UpdateStrategy,
    #[serde(default)]
    pub repo_url: Option<String>,
    #[serde(default)]
    pub asset_pattern: Option<String>,
    #[serde(default)]
    pub binary_hint: Option<String>,
    #[serde(default)]
    pub flatpak_app_id: Option<String>,
    #[serde(default)]
    pub build_steps: Vec<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args_template: Vec<String>,
    #[serde(default)]
    pub working_dir: Option<String>,
    #[serde(default = "default_true")]
    pub replace_in_place: bool,
    #[serde(default)]
    pub preserve_files: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn default_schema_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkSource {
    /// "libretro_thumbnails" | "gametdb" | "x360db" | "ps_store" | "titledb" | "steamgriddb"
    pub provider: String,
    pub label: String,
    #[serde(default)]
    pub index_url: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub image_template: Option<String>,
    #[serde(default)]
    pub search_url: Option<String>,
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
    pub artwork_source: Option<ArtworkSource>,
    #[serde(default)]
    pub update: Option<UpdateSpec>,
    #[serde(default)]
    pub dependencies: EntryDependencies,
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

/// Validates and normalizes CLI recompiler input values against the tool's declared input fields:
/// - Applies non-empty `default_value` when a field is omitted
/// - Supplies `""` for omitted optional (`required: false`) fields such as `extra_args`
/// - Rejects missing or blank `required: true` fields with a clear error message
pub fn normalize_recompiler_inputs(
    fields: &[RecompilerInputField],
    provided: &HashMap<String, String>,
) -> Result<HashMap<String, String>, String> {
    let mut normalized = provided.clone();
    for field in fields {
        let current = normalized
            .get(&field.key)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if current.is_empty() {
            if !field.default_value.trim().is_empty() {
                normalized.insert(field.key.clone(), field.default_value.clone());
            } else if field.required {
                return Err(format!("Missing required input: '{}'", field.label));
            } else {
                normalized.insert(field.key.clone(), String::new());
            }
        }
    }
    Ok(normalized)
}

/// Interpolate `{placeholder}` tokens across an argument list.
/// Empty or omitted optional placeholders like `{extra_args}` are cleanly omitted;
/// space-separated extra args are split when the key is `extra_args`.
pub fn render_args_template(
    template: &[String],
    values: &HashMap<String, String>,
) -> Result<Vec<String>, String> {
    let mut rendered = Vec::with_capacity(template.len());
    for arg in template {
        let mut current = arg.clone();
        if current == "{extra_args}" && !values.contains_key("extra_args") {
            continue;
        }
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
        artwork_source: None,
        update: source_recompiler
            .recompiler
            .as_ref()
            .and_then(|r| r.update.clone()),
        dependencies: EntryDependencies::default(),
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

const LEGACY_SAMPLE_IDS: [&str; 3] = [
    "zelda64-recomp-sample",
    "unleashed-recomp-sample",
    "starfox64-recomp-sample",
];

/// Removes legacy placeholder sample standalone entries from an existing `library.json`
/// unless their configured binary actually exists on disk.
fn prune_uninstalled_legacy_samples(entries: &mut Vec<RecompManifest>) -> bool {
    let before = entries.len();
    entries.retain(|m| {
        if m.mode != RecompMode::Standalone || !LEGACY_SAMPLE_IDS.contains(&m.id.as_str()) {
            return true;
        }
        m.standalone
            .as_ref()
            .map(|s| {
                let expanded = shellexpand::tilde(&s.binary_path).into_owned();
                Path::new(&expanded).exists()
            })
            .unwrap_or(false)
    });
    entries.len() != before
}

/// Curated catalog of CLI recompilers (remote/cached registry with bundled offline fallback
/// synced from `no5tyle/hand-compiled-catalog`). Standalone games are added only when
/// actually installed, compiled, imported, or discovered via `recomplauncher.json`.
pub fn builtin_starter_manifests() -> Vec<RecompManifest> {
    crate::catalog::load_cached_or_fallback_recompilers()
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

    if prune_uninstalled_legacy_samples(&mut entries) {
        let _ = save_library(&entries);
    }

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

        // Completely omitting extra_args from the HashMap should also succeed
        values.remove("extra_args");
        let args_without_key = render_args_template(&template, &values).unwrap();
        assert_eq!(
            args_without_key,
            vec!["switchrecomp.py", "/games/dump", "-o", "/games/out"]
        );

        values.remove("output_dir");
        assert!(render_args_template(&template, &values).is_err());
    }

    #[test]
    fn normalizes_optional_and_default_recompiler_inputs() {
        let switch_tool = builtin_starter_manifests()
            .into_iter()
            .find(|m| m.id == "switch2recomp")
            .unwrap();
        let recomp = switch_tool.recompiler.unwrap();

        let mut provided = HashMap::new();
        provided.insert("exefs_romfs_dir".to_string(), "/roms/switch/game.nsp".to_string());

        let normalized = normalize_recompiler_inputs(&recomp.inputs, &provided).unwrap();
        assert_eq!(normalized.get("extra_args").map(String::as_str), Some(""));
        assert!(
            !normalized
                .get("output_dir")
                .map(|s| s.trim().is_empty())
                .unwrap_or(true),
            "default_value for output_dir should be applied"
        );

        let args = render_args_template(&recomp.args_template, &normalized).unwrap();
        assert_eq!(args[0], "switchrecomp.py");
        assert_eq!(args[1], "/roms/switch/game.nsp");
        assert_eq!(args[2], "-o");
        assert_eq!(args.len(), 4);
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

    #[test]
    fn starter_library_contains_no_uninstalled_sample_games() {
        let starters = builtin_starter_manifests();
        assert!(
            starters.iter().all(|m| m.mode == RecompMode::CliRecompiler),
            "Starter manifests should not prepopulate uninstalled standalone games"
        );
    }

    #[test]
    fn prunes_legacy_sample_entries_when_binary_missing() {
        let dir = tempdir().unwrap();
        let existing_bin = dir.path().join("RealBinary");
        fs::write(&existing_bin, b"ok").unwrap();

        let make_entry = |id: &str, bin: &str| RecompManifest {
            schema_version: 1,
            id: id.to_string(),
            name: id.to_string(),
            game_title: None,
            platform: "N64".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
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
                binary_path: bin.to_string(),
                working_dir: None,
                launch_args: vec![],
                env: HashMap::new(),
                build_command: None,
                build_args: vec![],
            }),
            recompiler: None,
            manifest_path: None,
        };

        let mut entries = vec![
            make_entry("zelda64-recomp-sample", "/nonexistent/Zelda64Recompiled"),
            make_entry("unleashed-recomp-sample", "/nonexistent/UnleashedRecomp"),
            make_entry("banjo-recompiled", existing_bin.to_str().unwrap()),
        ];

        assert!(prune_uninstalled_legacy_samples(&mut entries));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "banjo-recompiled");
    }
}
