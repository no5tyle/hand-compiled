use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use tokio::process::Command;

use crate::config::{default_data_dir, LauncherConfig};
use crate::distro::SystemEnvironment;
use crate::runner::build_execution_plan;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    SystemPackage,
    SourceTool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DependencyProbe {
    #[serde(default)]
    pub binary: Option<String>,
    #[serde(default)]
    pub pkg_config: Option<String>,
    #[serde(default)]
    pub min_version: Option<String>,
    #[serde(default)]
    pub header: Option<String>,
    #[serde(default)]
    pub link_lib: Option<String>,
    #[serde(default)]
    pub shared_lib: Option<String>,
    #[serde(default)]
    pub fc_match: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DistroPackages {
    #[serde(default)]
    pub fedora: Vec<String>,
    #[serde(default)]
    pub arch: Vec<String>,
    #[serde(default)]
    pub debian: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymlinkShim {
    pub target: String,
    pub alias: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderGitShim {
    pub repo_url: String,
    pub source_path: String,
    pub dest_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DistroShim {
    #[serde(default)]
    pub symlink_if_missing: Option<SymlinkShim>,
    #[serde(default)]
    pub install_header_from_git: Option<HeaderGitShim>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceToolBuild {
    pub repo_url: String,
    #[serde(default)]
    pub build_requires: Vec<String>,
    #[serde(default)]
    pub build_steps: Vec<String>,
    pub binary_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyDefinition {
    pub label: String,
    pub kind: DependencyKind,
    #[serde(default)]
    pub probe: DependencyProbe,
    #[serde(default)]
    pub packages: Option<DistroPackages>,
    #[serde(default)]
    pub min_container_base: HashMap<String, String>,
    #[serde(default)]
    pub shims: HashMap<String, DistroShim>,
    #[serde(default)]
    pub source_build: Option<SourceToolBuild>,
    #[serde(default)]
    pub diagnostic_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemDataRequirement {
    pub id: String,
    pub source: String,
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub output_file: Option<String>,
    #[serde(default)]
    pub extractor: Option<String>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EntryDependencies {
    #[serde(default)]
    pub build: Vec<String>,
    #[serde(default)]
    pub runtime: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub min_container_base: HashMap<String, String>,
    #[serde(default)]
    pub system_data: Vec<SystemDataRequirement>,
}

impl EntryDependencies {
    pub fn is_empty(&self) -> bool {
        self.build.is_empty()
            && self.runtime.is_empty()
            && self.tools.is_empty()
            && self.system_data.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDepSpec {
    pub id: String,
    pub min_version: Option<String>,
}

pub fn parse_dep_spec(spec: &str) -> ParsedDepSpec {
    if let Some((id, ver)) = spec.split_once(">=") {
        ParsedDepSpec {
            id: id.trim().to_string(),
            min_version: Some(ver.trim().to_string()),
        }
    } else {
        ParsedDepSpec {
            id: spec.trim().to_string(),
            min_version: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DistroFamily {
    Fedora,
    Arch,
    Debian,
    Unknown,
}

impl DistroFamily {
    pub fn key(&self) -> &'static str {
        match self {
            DistroFamily::Fedora => "fedora",
            DistroFamily::Arch => "arch",
            DistroFamily::Debian => "debian",
            DistroFamily::Unknown => "unknown",
        }
    }
}

pub fn detect_distro_family_from_os_release(content: &str) -> (DistroFamily, String) {
    let mut id = String::new();
    let mut id_like = String::new();
    let mut pretty = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            match k.trim() {
                "ID" => id = val.to_lowercase(),
                "ID_LIKE" => id_like = val.to_lowercase(),
                "PRETTY_NAME" => pretty = val,
                _ => {}
            }
        }
    }

    let combined = format!("{id} {id_like}");
    let family = if combined.contains("fedora")
        || combined.contains("bazzite")
        || combined.contains("rhel")
        || combined.contains("centos")
    {
        DistroFamily::Fedora
    } else if combined.contains("arch")
        || combined.contains("cachyos")
        || combined.contains("steamos")
        || combined.contains("manjaro")
        || combined.contains("endeavouros")
    {
        DistroFamily::Arch
    } else if combined.contains("debian")
        || combined.contains("ubuntu")
        || combined.contains("pop")
        || combined.contains("mint")
    {
        DistroFamily::Debian
    } else {
        DistroFamily::Unknown
    };

    if pretty.is_empty() {
        pretty = if id.is_empty() {
            "Linux".to_string()
        } else {
            id
        };
    }

    (family, pretty)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyPreflightItem {
    pub id: String,
    pub spec: String,
    pub label: String,
    pub kind: DependencyKind,
    pub scope: String, // "build" | "runtime" | "tool"
    pub satisfied: bool,
    pub detail: String,
    pub packages_for_distro: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyPreflightReport {
    pub distro_family: DistroFamily,
    pub distro_pretty: String,
    pub via_distrobox: bool,
    pub container: Option<String>,
    pub all_satisfied: bool,
    pub missing_packages: Vec<String>,
    pub missing_tools: Vec<String>,
    pub install_command: Option<String>,
    pub items: Vec<DependencyPreflightItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogDependencyHint {
    pub dep_id: String,
    pub label: String,
    pub matched_pattern: String,
    pub packages_hint: Option<DistroPackages>,
}

fn packages_for_family(def: &DependencyDefinition, family: DistroFamily) -> Vec<String> {
    let Some(ref pkgs) = def.packages else {
        return Vec::new();
    };
    match family {
        DistroFamily::Fedora => pkgs.fedora.clone(),
        DistroFamily::Arch => pkgs.arch.clone(),
        DistroFamily::Debian => pkgs.debian.clone(),
        DistroFamily::Unknown => pkgs.fedora.clone(),
    }
}

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn build_probe_condition(spec: &ParsedDepSpec, def: &DependencyDefinition, shim_dir: &str) -> String {
    let mut checks = Vec::new();
    let p = &def.probe;

    if let Some(ref bin) = p.binary {
        checks.push(format!("command -v {} >/dev/null 2>&1", shell_single_quote(bin)));
    }
    if let Some(ref pc) = p.pkg_config {
        let min_v = spec.min_version.as_deref().or(p.min_version.as_deref());
        if let Some(ver) = min_v {
            checks.push(format!(
                "pkg-config --atleast-version={} {} >/dev/null 2>&1",
                shell_single_quote(ver),
                shell_single_quote(pc)
            ));
        } else {
            checks.push(format!(
                "pkg-config --exists {} >/dev/null 2>&1",
                shell_single_quote(pc)
            ));
        }
    }
    if let Some(ref header) = p.header {
        checks.push(format!(
            "( [ -f {shim}/include/{h} ] || [ -f /usr/include/{h} ] || [ -f /usr/local/include/{h} ] || [ -f /usr/include/x86_64-linux-gnu/{h} ] )",
            shim = shell_single_quote(shim_dir),
            h = header
        ));
    }
    if let Some(ref lib) = p.link_lib {
        checks.push(format!(
            "( [ -f {shim}/lib{lib}.so ] || [ -f /usr/lib64/lib{lib}.so ] || [ -f /usr/lib/lib{lib}.so ] || [ -f /usr/lib/x86_64-linux-gnu/lib{lib}.so ] )",
            shim = shell_single_quote(shim_dir),
            lib = lib
        ));
    }
    if let Some(ref slib) = p.shared_lib {
        checks.push(format!(
            "( (ldconfig -p 2>/dev/null | grep -Fq {s}) || [ -e /usr/lib64/{raw} ] || [ -e /usr/lib/{raw} ] || [ -e /usr/lib/x86_64-linux-gnu/{raw} ] )",
            s = shell_single_quote(slib),
            raw = slib
        ));
    }
    if let Some(ref fc) = p.fc_match {
        checks.push(format!(
            "( command -v fc-match >/dev/null 2>&1 && [ -n \"$(fc-match -f '%{{file}}' {} 2>/dev/null)\" ] )",
            shell_single_quote(fc)
        ));
    }

    if checks.is_empty() {
        "true".to_string()
    } else {
        checks.join(" && ")
    }
}

/// Collect ordered, deduplicated `(spec_string, scope)` tuples from an entry's dependencies.
fn collect_specs(
    deps: &EntryDependencies,
    include_build: bool,
    include_runtime: bool,
    include_tools: bool,
) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let mut push_list = |items: &[String], scope: &'static str| {
        for raw in items {
            let parsed = parse_dep_spec(raw);
            if seen.insert(parsed.id) {
                out.push((raw.clone(), scope));
            }
        }
    };

    if include_build {
        push_list(&deps.build, "build");
    }
    if include_tools {
        push_list(&deps.tools, "tool");
    }
    if include_runtime {
        push_list(&deps.runtime, "runtime");
    }

    out
}

/// Generates a POSIX shell snippet that reserves CPU cores and RAM during heavy
/// C/C++/Rust builds so handheld UIs (WebKitGTK/Gamescope) don't freeze or thrash swap.
pub fn build_parallelism_prelude() -> String {
    [
        "HC_CORES=\"$(nproc 2>/dev/null || echo 4)\"",
        "if [ \"$HC_CORES\" -gt 2 ]; then HC_BUILD_JOBS=$((HC_CORES - 2)); else HC_BUILD_JOBS=1; fi",
        "if [ -r /proc/meminfo ]; then",
        "  HC_MEM_KB=\"$(awk '/^MemTotal:/ {print $2; exit}' /proc/meminfo 2>/dev/null || echo 0)\"",
        "  if [ \"${HC_MEM_KB:-0}\" -gt 0 ] && [ \"$HC_MEM_KB\" -lt 14680064 ] && [ \"$HC_BUILD_JOBS\" -gt 6 ]; then",
        "    HC_BUILD_JOBS=6",
        "  fi",
        "fi",
        "export HC_BUILD_JOBS",
        "export MAKEFLAGS=\"${MAKEFLAGS:--j$HC_BUILD_JOBS}\"",
        "export CMAKE_BUILD_PARALLEL_LEVEL=\"${CMAKE_BUILD_PARALLEL_LEVEL:-$HC_BUILD_JOBS}\"",
        "export CARGO_BUILD_JOBS=\"${CARGO_BUILD_JOBS:-$HC_BUILD_JOBS}\"",
        "echo \"[Hand Compiled] Parallel build jobs: $HC_BUILD_JOBS (of $HC_CORES cores)\"",
    ]
    .join("\n")
}

/// Generates a POSIX shell prelude that:
/// 1. Detects the active distro family (`/etc/os-release`) inside the build environment.
/// 2. Checks declared `build` and `tools` dependencies via their registry probes.
/// 3. Auto-installs missing distro packages when running inside Distrobox or passwordless sudo,
///    or prints the exact install command if manual elevation is required.
/// 4. Applies declared distro shims (e.g., Fedora's `libshaderc_shared.so` -> `libshaderc.so`)
///    and exports `LIBRARY_PATH` / `CMAKE_LIBRARY_PATH`.
/// 5. Builds any missing `source_tool` (e.g., `hactool`) once under `~/.local/share/hand-compiled/tools/`
///    and adds it to `PATH`.
pub fn build_auto_install_prelude(
    deps: &EntryDependencies,
    registry: &HashMap<String, DependencyDefinition>,
) -> String {
    let specs = collect_specs(deps, true, false, true);
    if specs.is_empty() {
        return String::new();
    }

    let shim_dir = default_data_dir()
        .join("shims")
        .to_string_lossy()
        .to_string();
    let tools_dir = default_data_dir()
        .join("tools")
        .to_string_lossy()
        .to_string();
    let shim_q = shell_single_quote(&shim_dir);
    let tools_q = shell_single_quote(&tools_dir);

    let mut lines = vec![
        "echo '==> Checking declared build dependencies...'".to_string(),
        format!("HC_SHIM_DIR={shim_q}"),
        format!("HC_TOOLS_DIR={tools_q}"),
        "mkdir -p \"$HC_SHIM_DIR\" \"$HC_TOOLS_DIR\"".to_string(),
        "export PATH=\"$HC_TOOLS_DIR/bin:$PATH\"".to_string(),
        "HC_DISTRO='unknown'".to_string(),
        "if [ -r /etc/os-release ]; then".to_string(),
        "  HC_OS_RAW=$(grep -E '^(ID|ID_LIKE)=' /etc/os-release | tr '[:upper:]' '[:lower:]' | tr '\\n' ' ')".to_string(),
        "  case \"$HC_OS_RAW\" in".to_string(),
        "    *fedora*|*bazzite*|*rhel*|*centos*) HC_DISTRO='fedora' ;;".to_string(),
        "    *arch*|*cachyos*|*steamos*|*manjaro*) HC_DISTRO='arch' ;;".to_string(),
        "    *debian*|*ubuntu*|*mint*|*pop*) HC_DISTRO='debian' ;;".to_string(),
        "  esac".to_string(),
        "fi".to_string(),
        "HC_MISSING_FEDORA=''".to_string(),
        "HC_MISSING_ARCH=''".to_string(),
        "HC_MISSING_DEBIAN=''".to_string(),
    ];

    // Also include build_requires of any requested source_tool
    let mut expanded_ids: Vec<ParsedDepSpec> = Vec::new();
    let mut seen_ids = HashSet::new();

    for (raw, _) in &specs {
        let parsed = parse_dep_spec(raw);
        if let Some(def) = registry.get(&parsed.id) {
            if def.kind == DependencyKind::SourceTool {
                if let Some(ref sb) = def.source_build {
                    for req in &sb.build_requires {
                        let req_parsed = parse_dep_spec(req);
                        if seen_ids.insert(req_parsed.id.clone()) {
                            expanded_ids.push(req_parsed);
                        }
                    }
                }
            }
        }
        if seen_ids.insert(parsed.id.clone()) {
            expanded_ids.push(parsed);
        }
    }

    // Check system_package entries
    for parsed in &expanded_ids {
        let Some(def) = registry.get(&parsed.id) else {
            continue;
        };
        if def.kind != DependencyKind::SystemPackage {
            continue;
        }
        let cond = build_probe_condition(parsed, def, &shim_dir);
        let fed = def
            .packages
            .as_ref()
            .map(|p| p.fedora.join(" "))
            .unwrap_or_default();
        let arch = def
            .packages
            .as_ref()
            .map(|p| p.arch.join(" "))
            .unwrap_or_default();
        let deb = def
            .packages
            .as_ref()
            .map(|p| p.debian.join(" "))
            .unwrap_or_default();

        lines.push(format!("if ! ( {cond} ); then"));
        lines.push(format!(
            "  echo '  [missing] {} ({})'",
            def.label.replace('\'', ""),
            parsed.id
        ));
        if !fed.is_empty() {
            lines.push(format!("  HC_MISSING_FEDORA=\"$HC_MISSING_FEDORA {fed}\""));
        }
        if !arch.is_empty() {
            lines.push(format!("  HC_MISSING_ARCH=\"$HC_MISSING_ARCH {arch}\""));
        }
        if !deb.is_empty() {
            lines.push(format!("  HC_MISSING_DEBIAN=\"$HC_MISSING_DEBIAN {deb}\""));
        }
        lines.push("fi".to_string());
    }

    // Install missing system packages automatically when sudo is non-interactive (e.g. inside Distrobox)
    lines.push("HC_INSTALL_CMD=''".to_string());
    lines.push(
        "if [ \"$HC_DISTRO\" = 'fedora' ] && [ -n \"$HC_MISSING_FEDORA\" ]; then HC_INSTALL_CMD=\"dnf install -y$HC_MISSING_FEDORA\"; fi"
            .to_string(),
    );
    lines.push(
        "if [ \"$HC_DISTRO\" = 'arch' ] && [ -n \"$HC_MISSING_ARCH\" ]; then HC_INSTALL_CMD=\"pacman -S --noconfirm --needed$HC_MISSING_ARCH\"; fi"
            .to_string(),
    );
    lines.push(
        "if [ \"$HC_DISTRO\" = 'debian' ] && [ -n \"$HC_MISSING_DEBIAN\" ]; then HC_INSTALL_CMD=\"apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y$HC_MISSING_DEBIAN\"; fi"
            .to_string(),
    );
    lines.push("if [ -n \"$HC_INSTALL_CMD\" ]; then".to_string());
    lines.push("  if [ \"$(id -u)\" -eq 0 ]; then".to_string());
    lines.push("    echo \"==> Installing missing packages: $HC_INSTALL_CMD\"".to_string());
    lines.push("    sh -c \"$HC_INSTALL_CMD\"".to_string());
    lines.push("  elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then".to_string());
    lines.push("    echo \"==> Installing missing packages via sudo: $HC_INSTALL_CMD\"".to_string());
    lines.push("    sudo sh -c \"$HC_INSTALL_CMD\"".to_string());
    lines.push("  elif command -v pkexec >/dev/null 2>&1 && ( [ -n \"${DISPLAY:-}\" ] || [ -n \"${WAYLAND_DISPLAY:-}\" ] ); then".to_string());
    lines.push("    echo \"==> Requesting permission to install missing packages: $HC_INSTALL_CMD\"".to_string());
    lines.push("    pkexec sh -c \"$HC_INSTALL_CMD\"".to_string());
    lines.push("  else".to_string());
    lines.push("    echo \"==> Missing system packages detected. Install them with: sudo $HC_INSTALL_CMD\" >&2".to_string());
    lines.push("  fi".to_string());
    lines.push("fi".to_string());

    // Apply declared distro shims (e.g. libshaderc_shared.so -> libshaderc.so on Fedora)
    for parsed in &expanded_ids {
        let Some(def) = registry.get(&parsed.id) else {
            continue;
        };
        for (distro_key, shim) in &def.shims {
            if let Some(ref sym) = shim.symlink_if_missing {
                let target = &sym.target;
                let alias = &sym.alias;
                lines.push(format!("if [ \"$HC_DISTRO\" = '{}' ]; then", distro_key));
                lines.push(format!(
                    "  if [ ! -f /usr/lib64/{alias} ] && [ ! -f /usr/lib/{alias} ] && [ ! -f \"$HC_SHIM_DIR/{alias}\" ]; then"
                ));
                lines.push(
                    "    for d in /usr/lib64 /usr/lib /usr/lib/x86_64-linux-gnu; do".to_string(),
                );
                lines.push(format!(
                    "      if [ -f \"$d/{target}\" ]; then ln -sf \"$d/{target}\" \"$HC_SHIM_DIR/{alias}\"; echo \"==> Applied {distro_key} linker shim: {alias} -> $d/{target}\"; break; fi"
                ));
                lines.push("    done".to_string());
                lines.push("  fi".to_string());
                lines.push("fi".to_string());
            }
            if let Some(ref hdr) = shim.install_header_from_git {
                let dest = &hdr.dest_name;
                let src_path = &hdr.source_path;
                let repo_q = shell_single_quote(&hdr.repo_url);
                let tool_id = &parsed.id;
                lines.push(format!("if [ \"$HC_DISTRO\" = '{}' ]; then", distro_key));
                lines.push(format!(
                    "  if [ ! -f /usr/include/{dest} ] && [ ! -f \"$HC_SHIM_DIR/include/{dest}\" ]; then"
                ));
                lines.push("    mkdir -p \"$HC_SHIM_DIR/include\" \"$HC_TOOLS_DIR/headers\"".to_string());
                lines.push(format!(
                    "    HC_HDR_SRC=\"$HC_TOOLS_DIR/headers/{tool_id}\""
                ));
                lines.push(format!(
                    "    if [ -d \"$HC_HDR_SRC/.git\" ]; then git -C \"$HC_HDR_SRC\" pull --ff-only; else git clone --depth 1 {repo_q} \"$HC_HDR_SRC\"; fi"
                ));
                lines.push(format!(
                    "    cp \"$HC_HDR_SRC/{src_path}\" \"$HC_SHIM_DIR/include/{dest}\" && echo \"==> Installed {distro_key} header shim: {dest}\""
                ));
                lines.push("  fi".to_string());
                lines.push("fi".to_string());
            }
        }
    }

    lines.push(
        "if [ -n \"$(ls -A \"$HC_SHIM_DIR\" 2>/dev/null)\" ]; then export LIBRARY_PATH=\"$HC_SHIM_DIR:${LIBRARY_PATH:-}\"; export CMAKE_LIBRARY_PATH=\"$HC_SHIM_DIR:${CMAKE_LIBRARY_PATH:-}\"; export LDFLAGS=\"-L$HC_SHIM_DIR ${LDFLAGS:-}\"; fi"
            .to_string(),
    );
    lines.push(
        "if [ -d \"$HC_SHIM_DIR/include\" ]; then export CPATH=\"$HC_SHIM_DIR/include:${CPATH:-}\"; export CMAKE_INCLUDE_PATH=\"$HC_SHIM_DIR/include:${CMAKE_INCLUDE_PATH:-}\"; fi"
            .to_string(),
    );

    // Build any declared source_tool entries if not already available
    for parsed in &expanded_ids {
        let Some(def) = registry.get(&parsed.id) else {
            continue;
        };
        if def.kind != DependencyKind::SourceTool {
            continue;
        }
        let Some(ref sb) = def.source_build else {
            continue;
        };
        let bin = shell_single_quote(&sb.binary_name);
        let repo = shell_single_quote(&sb.repo_url);
        let tool_id = &parsed.id;
        lines.push(format!("if ! command -v {bin} >/dev/null 2>&1; then"));
        lines.push(format!("  echo '==> Building helper tool {tool_id} from source...'"));
        lines.push("  mkdir -p \"$HC_TOOLS_DIR/bin\"".to_string());
        lines.push(format!("  HC_TOOL_SRC=\"$HC_TOOLS_DIR/{tool_id}\""));
        lines.push(format!(
            "  if [ -d \"$HC_TOOL_SRC/.git\" ]; then git -C \"$HC_TOOL_SRC\" pull --ff-only; else git clone --depth 1 {repo} \"$HC_TOOL_SRC\"; fi"
        ));
        lines.push("  ( cd \"$HC_TOOL_SRC\"".to_string());
        for step in &sb.build_steps {
            lines.push(format!("    {step}"));
        }
        lines.push(format!(
            "    if [ -f {bin} ]; then cp {bin} \"$HC_TOOLS_DIR/bin/{}\" && chmod +x \"$HC_TOOLS_DIR/bin/{}\"; fi",
            sb.binary_name, sb.binary_name
        ));
        lines.push("  )".to_string());
        lines.push("fi".to_string());
    }

    lines.join("\n")
}

/// Runs a live, non-mutating dependency preflight inside either the configured Distrobox container
/// (for build deps on immutable distros) or the host, returning structured per-dependency status.
pub async fn run_dependency_preflight(
    deps: &EntryDependencies,
    registry: &HashMap<String, DependencyDefinition>,
    prefer_distrobox: bool,
    env_info: &SystemEnvironment,
    cfg: &LauncherConfig,
) -> Result<DependencyPreflightReport, String> {
    let specs = collect_specs(deps, true, true, true);
    let shim_dir = default_data_dir()
        .join("shims")
        .to_string_lossy()
        .to_string();
    let tools_bin = default_data_dir()
        .join("tools")
        .join("bin")
        .to_string_lossy()
        .to_string();

    let mut script_lines = vec![
        format!("export PATH={}:\"$PATH\"", shell_single_quote(&tools_bin)),
        "if [ -r /etc/os-release ]; then".to_string(),
        "  echo 'HC_OS_BEGIN'".to_string(),
        "  cat /etc/os-release".to_string(),
        "  echo 'HC_OS_END'".to_string(),
        "fi".to_string(),
    ];

    for (raw, _) in &specs {
        let parsed = parse_dep_spec(raw);
        let Some(def) = registry.get(&parsed.id) else {
            continue;
        };
        let cond = build_probe_condition(&parsed, def, &shim_dir);
        script_lines.push(format!(
            "if ({cond}); then echo 'HC_DEP|{}|ok'; else echo 'HC_DEP|{}|missing'; fi",
            parsed.id, parsed.id
        ));
    }

    let plan = build_execution_plan(
        "sh",
        &["-c".to_string(), script_lines.join("\n")],
        None,
        HashMap::new(),
        prefer_distrobox,
        env_info,
        cfg,
    );

    if plan.via_distrobox {
        if let Some(ref container) = plan.container {
            let (has_db, exists) = crate::distro::check_distrobox_container(container);
            if !has_db {
                return Err("Distrobox is not installed on this system.".to_string());
            }
            if !exists {
                return Err(format!(
                    "Distrobox container '{container}' has not been created yet — it will be created automatically when you click Install Tool or Compile."
                ));
            }
        }
    }

    let mut preflight_cmd = Command::new(&plan.program);
    crate::distro::sanitize_tokio_command(&mut preflight_cmd);
    let out = preflight_cmd
        .args(&plan.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| format!("Failed to run dependency preflight: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout);

    // Extract /etc/os-release block from probe output
    let mut os_release_buf = String::new();
    let mut in_os = false;
    let mut status_map: HashMap<String, bool> = HashMap::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed == "HC_OS_BEGIN" {
            in_os = true;
            continue;
        }
        if trimmed == "HC_OS_END" {
            in_os = false;
            continue;
        }
        if in_os {
            os_release_buf.push_str(line);
            os_release_buf.push('\n');
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("HC_DEP|") {
            let parts: Vec<&str> = rest.split('|').collect();
            if parts.len() >= 2 {
                status_map.insert(parts[0].to_string(), parts[1] == "ok");
            }
        }
    }

    let (distro_family, distro_pretty) = if os_release_buf.trim().is_empty() {
        (DistroFamily::Unknown, env_info.distro_name.clone())
    } else {
        detect_distro_family_from_os_release(&os_release_buf)
    };

    let mut items = Vec::new();
    let mut missing_packages = Vec::new();
    let mut missing_tools = Vec::new();

    for (raw, scope) in &specs {
        let parsed = parse_dep_spec(raw);
        let Some(def) = registry.get(&parsed.id) else {
            items.push(DependencyPreflightItem {
                id: parsed.id.clone(),
                spec: raw.clone(),
                label: parsed.id.clone(),
                kind: DependencyKind::SystemPackage,
                scope: scope.to_string(),
                satisfied: false,
                detail: "Unregistered dependency ID".to_string(),
                packages_for_distro: Vec::new(),
            });
            continue;
        };

        let satisfied = status_map.get(&parsed.id).copied().unwrap_or(false);
        let pkgs = packages_for_family(def, distro_family);

        if !satisfied {
            match def.kind {
                DependencyKind::SystemPackage => {
                    for p in &pkgs {
                        if !missing_packages.contains(p) {
                            missing_packages.push(p.clone());
                        }
                    }
                }
                DependencyKind::SourceTool => {
                    if !missing_tools.contains(&parsed.id) {
                        missing_tools.push(parsed.id.clone());
                    }
                }
            }
        }

        let detail = if satisfied {
            "Installed".to_string()
        } else if def.kind == DependencyKind::SourceTool {
            "Will be built automatically from source before compiling".to_string()
        } else if !pkgs.is_empty() {
            format!("Missing package(s): {}", pkgs.join(", "))
        } else {
            "Not detected".to_string()
        };

        items.push(DependencyPreflightItem {
            id: parsed.id,
            spec: raw.clone(),
            label: def.label.clone(),
            kind: def.kind.clone(),
            scope: scope.to_string(),
            satisfied,
            detail,
            packages_for_distro: pkgs,
        });
    }

    let install_command = if missing_packages.is_empty() {
        None
    } else {
        let pkg_list = missing_packages.join(" ");
        let base_cmd = match distro_family {
            DistroFamily::Fedora => format!("sudo dnf install -y {pkg_list}"),
            DistroFamily::Arch => format!("sudo pacman -S --needed {pkg_list}"),
            DistroFamily::Debian => format!("sudo apt-get install -y {pkg_list}"),
            DistroFamily::Unknown => format!("Install packages: {pkg_list}"),
        };
        if plan.via_distrobox {
            if let Some(ref c) = plan.container {
                Some(format!("distrobox enter {c} -- {base_cmd}"))
            } else {
                Some(base_cmd)
            }
        } else {
            Some(base_cmd)
        }
    };

    let all_satisfied = items.iter().all(|i| i.satisfied);

    Ok(DependencyPreflightReport {
        distro_family,
        distro_pretty,
        via_distrobox: plan.via_distrobox,
        container: plan.container,
        all_satisfied,
        missing_packages,
        missing_tools,
        install_command,
        items,
    })
}

/// Scans build/runtime logs against `diagnostic_patterns` from `dependencies.json`
/// to detect likely missing or undeclared dependencies.
pub fn analyze_logs_for_missing_deps(
    lines: &[String],
    registry: &HashMap<String, DependencyDefinition>,
) -> Vec<LogDependencyHint> {
    let mut hints = Vec::new();
    let mut seen_ids = HashSet::new();

    for line in lines {
        let lower = line.to_lowercase();
        for (id, def) in registry {
            if seen_ids.contains(id) {
                continue;
            }
            for pattern in &def.diagnostic_patterns {
                if lower.contains(&pattern.to_lowercase()) {
                    seen_ids.insert(id.clone());
                    hints.push(LogDependencyHint {
                        dep_id: id.clone(),
                        label: def.label.clone(),
                        matched_pattern: pattern.clone(),
                        packages_hint: def.packages.clone(),
                    });
                    break;
                }
            }
        }
    }

    hints.sort_by(|a, b| a.dep_id.cmp(&b.dep_id));
    hints
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::bundled_fallback_dependencies;

    #[test]
    fn parses_dependency_specs_with_and_without_min_version() {
        assert_eq!(
            parse_dep_spec("sdl3>=3.2.0"),
            ParsedDepSpec {
                id: "sdl3".to_string(),
                min_version: Some("3.2.0".to_string()),
            }
        );
        assert_eq!(
            parse_dep_spec("vma"),
            ParsedDepSpec {
                id: "vma".to_string(),
                min_version: None,
            }
        );
    }

    #[test]
    fn detects_distro_families_from_os_release() {
        let (fam, pretty) = detect_distro_family_from_os_release(
            "ID=fedora\nVERSION_ID=42\nPRETTY_NAME=\"Fedora Linux 42 (Container Image)\"\n",
        );
        assert_eq!(fam, DistroFamily::Fedora);
        assert!(pretty.contains("Fedora Linux 42"));

        let (fam2, _) = detect_distro_family_from_os_release(
            "ID=cachyos\nID_LIKE=arch\nPRETTY_NAME=\"CachyOS\"\n",
        );
        assert_eq!(fam2, DistroFamily::Arch);

        let (fam3, _) = detect_distro_family_from_os_release(
            "ID=ubuntu\nID_LIKE=debian\nPRETTY_NAME=\"Ubuntu 24.04\"\n",
        );
        assert_eq!(fam3, DistroFamily::Debian);
    }

    #[test]
    fn builds_prelude_with_fedora_packages_shaderc_shim_and_hactool() {
        let registry = bundled_fallback_dependencies();
        let deps = EntryDependencies {
            build: vec![
                "cmake".to_string(),
                "lld".to_string(),
                "sdl3>=3.2.0".to_string(),
                "vma".to_string(),
                "shaderc".to_string(),
            ],
            runtime: vec!["system-fonts".to_string()],
            tools: vec!["hactool".to_string()],
            min_container_base: HashMap::new(),
            system_data: vec![],
        };

        let script = build_auto_install_prelude(&deps, &registry);
        assert!(script.contains("VulkanMemoryAllocator-devel"));
        assert!(script.contains("libshaderc-devel"));
        assert!(script.contains("SDL3-devel"));
        assert!(script.contains("libshaderc_shared.so"));
        assert!(script.contains("libshaderc.so"));
        assert!(script.contains("https://github.com/SciresM/hactool"));
    }

    #[test]
    fn detects_missing_dependencies_from_compiler_and_runtime_logs() {
        let registry = bundled_fallback_dependencies();
        let logs = vec![
            "fatal error: vk_mem_alloc.h: No such file or directory".to_string(),
            "/usr/bin/ld: cannot find -lshaderc: No such file or directory".to_string(),
            "Error: no usable system font substitute".to_string(),
        ];

        let hints = analyze_logs_for_missing_deps(&logs, &registry);
        let ids: Vec<&str> = hints.iter().map(|h| h.dep_id.as_str()).collect();
        assert!(ids.contains(&"vma"));
        assert!(ids.contains(&"shaderc"));
        assert!(ids.contains(&"system-fonts"));
    }
}
