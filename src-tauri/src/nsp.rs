use std::path::{Path, PathBuf};

/// Returns true if the supplied path points to a Nintendo Switch `.nsp` package file.
pub fn is_nsp_path(path: &str) -> bool {
    path.trim().to_ascii_lowercase().ends_with(".nsp")
}

/// Safely quotes a string for POSIX `sh` using single-quote escaping (`'` -> `'\''`).
pub fn shell_single_quote(s: &str) -> String {
    let escaped = s.replace('\'', "'\\''");
    format!("'{escaped}'")
}

/// Searches standard Hand Compiled and emulator paths for a Switch `prod.keys` file.
/// Never reads or logs the key contents; only checks file existence.
pub fn detect_switch_prod_keys(user_data_root: &str) -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if !user_data_root.trim().is_empty() {
        let root = PathBuf::from(shellexpand::tilde(user_data_root).into_owned());
        candidates.push(root.join("keys").join("prod.keys"));
    }

    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("HandCompiled/keys/prod.keys"));
        candidates.push(home.join(".config/Ryujinx/system/prod.keys"));
        candidates.push(
            home.join(".var/app/org.ryujinx.Ryujinx/config/Ryujinx/system/prod.keys"),
        );
        candidates.push(home.join(".local/share/eden/keys/prod.keys"));
        candidates.push(home.join(".local/share/yuzu/keys/prod.keys"));
        candidates.push(home.join(".local/share/suyu/keys/prod.keys"));
        candidates.push(home.join(".switch/prod.keys"));
    }

    for path in candidates {
        if path.is_file() {
            return Some(path.to_string_lossy().to_string());
        }
    }

    None
}

/// Builds a POSIX shell script that:
/// 1. Locates `hactool` and `prod.keys` (without printing key contents)
/// 2. Unpacks the base `.nsp` (and optional update `.nsp`) via `hactool -t pfs0`
/// 3. Identifies the Program (and optional Control) NCA files and extracts `exefs/` + `romfs/`
///    (merging `--basenca` when an update `.nsp` is provided)
/// 4. Cleans up intermediate `.nca` staging folders immediately to save handheld SSD space
/// 5. Runs the target recompiler command with the extracted directory substituted in place
///    of the `.nsp` argument
pub fn build_nsp_extract_and_recomp_script(
    base_nsp: &str,
    update_nsp: Option<&str>,
    prod_keys: &str,
    extracted_dir: &Path,
    recomp_command: &str,
    recomp_args: &[String],
    original_nsp_arg: &str,
) -> String {
    let base_nsp_expanded = shellexpand::tilde(base_nsp.trim()).into_owned();
    let keys_expanded = shellexpand::tilde(prod_keys.trim()).into_owned();
    let update_expanded = update_nsp
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| shellexpand::tilde(s).into_owned());

    let extracted_str = extracted_dir.to_string_lossy().to_string();
    let work_base_dir = format!("{extracted_str}/_nca_base");
    let work_update_dir = format!("{extracted_str}/_nca_update");

    // Replace any argument equal to the raw or expanded base NSP path with "$EXTRACTED_DIR"
    let mut rendered_cmd_parts = Vec::with_capacity(recomp_args.len() + 1);
    rendered_cmd_parts.push(shell_single_quote(recomp_command));
    for arg in recomp_args {
        if arg == original_nsp_arg || arg == base_nsp || arg == &base_nsp_expanded {
            rendered_cmd_parts.push("\"$EXTRACTED_DIR\"".to_string());
        } else {
            rendered_cmd_parts.push(shell_single_quote(arg));
        }
    }
    let exec_line = format!("exec {}", rendered_cmd_parts.join(" "));

    let mut lines: Vec<String> = vec![
        "set -e".to_string(),
        format!("BASE_NSP={}", shell_single_quote(&base_nsp_expanded)),
        format!("KEYS={}", shell_single_quote(&keys_expanded)),
        format!("EXTRACTED_DIR={}", shell_single_quote(&extracted_str)),
        format!("WORK_BASE={}", shell_single_quote(&work_base_dir)),
        format!("WORK_UPDATE={}", shell_single_quote(&work_update_dir)),
        "cleanup_nca() { rm -rf \"$WORK_BASE\" \"$WORK_UPDATE\"; }".to_string(),
        "trap cleanup_nca EXIT".to_string(),
        "".to_string(),
        "HACTOOL=\"\"".to_string(),
        "if command -v hactool >/dev/null 2>&1; then".to_string(),
        "  HACTOOL=\"$(command -v hactool)\"".to_string(),
        "elif [ -x \"$HOME/.local/share/hand-compiled/tools/bin/hactool\" ]; then".to_string(),
        "  HACTOOL=\"$HOME/.local/share/hand-compiled/tools/bin/hactool\"".to_string(),
        "elif [ -x \"$HOME/.local/bin/hactool\" ]; then".to_string(),
        "  HACTOOL=\"$HOME/.local/bin/hactool\"".to_string(),
        "elif [ -x \"/usr/local/bin/hactool\" ]; then".to_string(),
        "  HACTOOL=\"/usr/local/bin/hactool\"".to_string(),
        "elif [ -x \"$HOME/.local/share/hand-compiled/tools/hactool/hactool\" ]; then".to_string(),
        "  HACTOOL=\"$HOME/.local/share/hand-compiled/tools/hactool/hactool\"".to_string(),
        "else".to_string(),
        "  echo \"ERROR: hactool not found in PATH or ~/.local/share/hand-compiled/tools/bin. Click Install Tool on Switch2RECOMP first.\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "".to_string(),
        "if [ ! -f \"$BASE_NSP\" ]; then".to_string(),
        "  echo \"ERROR: Base NSP file not found: $BASE_NSP\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "if [ ! -f \"$KEYS\" ]; then".to_string(),
        "  echo \"ERROR: Switch prod.keys not found at $KEYS. Place prod.keys in ~/HandCompiled/keys/prod.keys or select it in the NSP extraction panel.\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "".to_string(),
        "find_nca_by_type() {".to_string(),
        "  dir=\"$1\"; want=\"$2\"; found=\"\"".to_string(),
        "  for f in \"$dir\"/*.nca; do".to_string(),
        "    [ -f \"$f\" ] || continue".to_string(),
        "    if \"$HACTOOL\" -k \"$KEYS\" \"$f\" 2>/dev/null | grep -qi \"Content Type:[[:space:]]*$want\"; then".to_string(),
        "      found=\"$f\"; break".to_string(),
        "    fi".to_string(),
        "  done".to_string(),
        "  if [ -z \"$found\" ] && [ \"$want\" = \"Program\" ]; then".to_string(),
        "    found=\"$(ls -S \"$dir\"/*.nca 2>/dev/null | head -n 1)\"".to_string(),
        "  fi".to_string(),
        "  printf '%s' \"$found\"".to_string(),
        "}".to_string(),
        "".to_string(),
        "find_titlekey() {".to_string(),
        "  dir=\"$1\"; nca=\"$2\"; keys_file=\"$3\"".to_string(),
        "  rights_id=\"$(\"$HACTOOL\" -k \"$keys_file\" \"$nca\" 2>/dev/null | awk '/Rights ID:/ {print toupper($3); exit}')\"".to_string(),
        "  [ -n \"$rights_id\" ] || return 0".to_string(),
        "  [ \"$rights_id\" = \"00000000000000000000000000000000\" ] && return 0".to_string(),
        "  if command -v python3 >/dev/null 2>&1; then".to_string(),
        "    python3 - \"$dir\" \"$rights_id\" \"$keys_file\" <<'PY'\nimport glob, os, struct, sys\ntik_dir, want_rid, keys_file = sys.argv[1], sys.argv[2].lower(), sys.argv[3]\nsig_sizes = {0x10000: 0x240, 0x10001: 0x140, 0x10002: 0x80, 0x10003: 0x240, 0x10004: 0x140, 0x10005: 0x80}\nfor p in glob.glob(os.path.join(tik_dir, '*.tik')):\n    try:\n        with open(p, 'rb') as f:\n            data = f.read()\n        if len(data) < 0x2B0:\n            continue\n        sig = struct.unpack_from('<I', data, 0)[0]\n        base = sig_sizes.get(sig, 0x140)\n        if len(data) < base + 0x170:\n            continue\n        rid = data[base + 0x160:base + 0x170].hex().lower()\n        if rid == want_rid:\n            tk = data[base + 0x40:base + 0x50].hex().lower()\n            if tk != '0' * 32:\n                sys.stdout.write(tk)\n                sys.exit(0)\n    except Exception:\n        pass\ntitle_keys_candidates = [\n    os.path.join(os.path.dirname(keys_file), 'title.keys'),\n    os.path.expanduser('~/.switch/title.keys'),\n]\nfor tkp in title_keys_candidates:\n    if not os.path.isfile(tkp):\n        continue\n    try:\n        with open(tkp, 'r', encoding='utf-8', errors='ignore') as f:\n            for line in f:\n                if '=' not in line:\n                    continue\n                k, v = line.split('=', 1)\n                if k.strip().lower() == want_rid:\n                    val = v.strip().lower()\n                    if len(val) == 32:\n                        sys.stdout.write(val)\n                        sys.exit(0)\n    except Exception:\n        pass\nPY".to_string(),
        "  fi".to_string(),
        "}".to_string(),
        "".to_string(),
        "rm -rf \"$EXTRACTED_DIR/exefs\" \"$EXTRACTED_DIR/romfs\" \"$EXTRACTED_DIR/control\" \"$WORK_BASE\" \"$WORK_UPDATE\"".to_string(),
        "mkdir -p \"$EXTRACTED_DIR/exefs\" \"$EXTRACTED_DIR/romfs\" \"$WORK_BASE\"".to_string(),
        "echo \"[Hand Compiled] Unpacking base NSP with hactool...\"".to_string(),
        "\"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_BASE\" \"$BASE_NSP\" >/dev/null 2>&1 || \"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_BASE\" \"$BASE_NSP\" >/dev/null".to_string(),
        "BASE_PROG=\"$(find_nca_by_type \"$WORK_BASE\" Program)\"".to_string(),
        "if [ -z \"$BASE_PROG\" ] || [ ! -f \"$BASE_PROG\" ]; then".to_string(),
        "  echo \"ERROR: Could not locate a Program NCA inside base NSP.\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "CTRL_NCA=\"$(find_nca_by_type \"$WORK_BASE\" Control)\"".to_string(),
    ];

    if let Some(upd) = update_expanded {
        lines.extend(vec![
            format!("UPDATE_NSP={}", shell_single_quote(&upd)),
            "if [ ! -f \"$UPDATE_NSP\" ]; then".to_string(),
            "  echo \"ERROR: Update NSP file not found: $UPDATE_NSP\" >&2".to_string(),
            "  exit 1".to_string(),
            "fi".to_string(),
            "mkdir -p \"$WORK_UPDATE\"".to_string(),
            "echo \"[Hand Compiled] Unpacking update NSP with hactool...\"".to_string(),
            "\"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_UPDATE\" \"$UPDATE_NSP\" >/dev/null 2>&1 || \"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_UPDATE\" \"$UPDATE_NSP\" >/dev/null".to_string(),
            "UPDATE_PROG=\"$(find_nca_by_type \"$WORK_UPDATE\" Program)\"".to_string(),
            "if [ -z \"$UPDATE_PROG\" ] || [ ! -f \"$UPDATE_PROG\" ]; then".to_string(),
            "  echo \"ERROR: Could not locate a Program NCA inside update NSP.\" >&2".to_string(),
            "  exit 1".to_string(),
            "fi".to_string(),
            "UPDATE_CTRL=\"$(find_nca_by_type \"$WORK_UPDATE\" Control)\"".to_string(),
            "if [ -n \"$UPDATE_CTRL\" ] && [ -f \"$UPDATE_CTRL\" ]; then CTRL_NCA=\"$UPDATE_CTRL\"; fi".to_string(),
            "UPDATE_TK=\"$(find_titlekey \"$WORK_UPDATE\" \"$UPDATE_PROG\" \"$KEYS\")\"".to_string(),
            "echo \"[Hand Compiled] Extracting merged base + update ExeFS and RomFS...\"".to_string(),
            "if [ -n \"$UPDATE_TK\" ]; then".to_string(),
            "  echo \"[Hand Compiled] Found titlekey in NSP ticket / title.keys.\"".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --titlekey=\"$UPDATE_TK\" --basenca=\"$BASE_PROG\" --exefsdir=\"$EXTRACTED_DIR/exefs\" --romfsdir=\"$EXTRACTED_DIR/romfs\" \"$UPDATE_PROG\" >/dev/null".to_string(),
            "else".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --basenca=\"$BASE_PROG\" --exefsdir=\"$EXTRACTED_DIR/exefs\" --romfsdir=\"$EXTRACTED_DIR/romfs\" \"$UPDATE_PROG\" >/dev/null".to_string(),
            "fi".to_string(),
        ]);
    } else {
        lines.extend(vec![
            "BASE_TK=\"$(find_titlekey \"$WORK_BASE\" \"$BASE_PROG\" \"$KEYS\")\"".to_string(),
            "echo \"[Hand Compiled] Extracting base ExeFS and RomFS...\"".to_string(),
            "if [ -n \"$BASE_TK\" ]; then".to_string(),
            "  echo \"[Hand Compiled] Found titlekey in NSP ticket / title.keys.\"".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --titlekey=\"$BASE_TK\" --exefsdir=\"$EXTRACTED_DIR/exefs\" --romfsdir=\"$EXTRACTED_DIR/romfs\" \"$BASE_PROG\" >/dev/null".to_string(),
            "else".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --exefsdir=\"$EXTRACTED_DIR/exefs\" --romfsdir=\"$EXTRACTED_DIR/romfs\" \"$BASE_PROG\" >/dev/null".to_string(),
            "fi".to_string(),
        ]);
    }

    lines.extend(vec![
        "if [ ! -f \"$EXTRACTED_DIR/exefs/main\" ]; then".to_string(),
        "  echo \"ERROR: hactool finished but exefs/main was not extracted. Ensure the NSP contains a valid .tik ticket (or place title.keys next to prod.keys) and that prod.keys matches the game's firmware revision.\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "if [ -n \"$CTRL_NCA\" ] && [ -f \"$CTRL_NCA\" ]; then".to_string(),
        "  mkdir -p \"$EXTRACTED_DIR/control\"".to_string(),
        "  CTRL_TK=\"$(find_titlekey \"$WORK_BASE\" \"$CTRL_NCA\" \"$KEYS\")\"".to_string(),
        "  if [ -n \"$CTRL_TK\" ]; then".to_string(),
        "    \"$HACTOOL\" -k \"$KEYS\" --titlekey=\"$CTRL_TK\" --romfsdir=\"$EXTRACTED_DIR/control\" \"$CTRL_NCA\" >/dev/null 2>&1 || true".to_string(),
        "  else".to_string(),
        "    \"$HACTOOL\" -k \"$KEYS\" --romfsdir=\"$EXTRACTED_DIR/control\" \"$CTRL_NCA\" >/dev/null 2>&1 || true".to_string(),
        "  fi".to_string(),
        "fi".to_string(),
        "find \"$EXTRACTED_DIR\" -name '._*' -delete 2>/dev/null || true".to_string(),
        "cleanup_nca".to_string(),
        "echo \"[Hand Compiled] NSP extraction complete -> $EXTRACTED_DIR. Launching recompiler...\"".to_string(),
        exec_line,
    ]);

    lines.join("\n")
}

/// Builds a standalone POSIX shell script (no `exec`) that extracts a Switch base `.nsp`
/// (and optional update `.nsp` merged via `--basenca`) into `<extracted_dir>/{exefs,romfs,control}`
/// for Switch `github_release` ports such as **Savage Wind** that require pre-extracted folders.
pub fn build_switch_extracted_dir_script(
    base_nsp: &str,
    update_nsp: Option<&str>,
    prod_keys: &str,
    extracted_dir: &Path,
) -> String {
    let raw = build_nsp_extract_and_recomp_script(
        base_nsp,
        update_nsp,
        prod_keys,
        extracted_dir,
        "true",
        &[],
        base_nsp,
    );
    let mut lines: Vec<String> = raw.lines().map(ToString::to_string).collect();
    if let Some(last) = lines.last_mut() {
        if last.starts_with("exec ") {
            *last = "echo \"[Hand Compiled] Ready! Select $EXTRACTED_DIR in the port's setup screen.\""
                .to_string();
        }
    }
    lines.join("\n")
}

/// Builds a POSIX shell snippet (without `exec`) that extracts a Switch base `.nsp`
/// (and optional update `.nsp`) into `<extracted_dir>/{base-romfs,update-exefs,update-romfs}`
/// for Switch `build_recipe` ports such as `smm2recomp`.
/// Reuses the same `hactool` lookup and silent `.tik` / `title.keys` resolution as Switch2RECOMP.
pub fn build_port_nsp_extract_script(
    base_nsp: &str,
    update_nsp: Option<&str>,
    prod_keys: &str,
    extracted_dir: &Path,
) -> String {
    let base_nsp_expanded = shellexpand::tilde(base_nsp.trim()).into_owned();
    let keys_expanded = shellexpand::tilde(prod_keys.trim()).into_owned();
    let update_expanded = update_nsp
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| shellexpand::tilde(s).into_owned());

    let extracted_str = extracted_dir.to_string_lossy().to_string();
    let work_base_dir = format!("{extracted_str}/_nca_base");
    let work_update_dir = format!("{extracted_str}/_nca_update");

    let mut lines: Vec<String> = vec![
        format!("BASE_NSP={}", shell_single_quote(&base_nsp_expanded)),
        format!("KEYS={}", shell_single_quote(&keys_expanded)),
        format!("EXTRACTED_DIR={}", shell_single_quote(&extracted_str)),
        format!("WORK_BASE={}", shell_single_quote(&work_base_dir)),
        format!("WORK_UPDATE={}", shell_single_quote(&work_update_dir)),
        "cleanup_nca() { rm -rf \"$WORK_BASE\" \"$WORK_UPDATE\"; }".to_string(),
        "trap cleanup_nca EXIT".to_string(),
        "".to_string(),
        "HACTOOL=\"\"".to_string(),
        "if command -v hactool >/dev/null 2>&1; then".to_string(),
        "  HACTOOL=\"$(command -v hactool)\"".to_string(),
        "elif [ -x \"$HOME/.local/share/hand-compiled/tools/bin/hactool\" ]; then".to_string(),
        "  HACTOOL=\"$HOME/.local/share/hand-compiled/tools/bin/hactool\"".to_string(),
        "elif [ -x \"$HOME/.local/bin/hactool\" ]; then".to_string(),
        "  HACTOOL=\"$HOME/.local/bin/hactool\"".to_string(),
        "elif [ -x \"/usr/local/bin/hactool\" ]; then".to_string(),
        "  HACTOOL=\"/usr/local/bin/hactool\"".to_string(),
        "elif [ -x \"$HOME/.local/share/hand-compiled/tools/hactool/hactool\" ]; then".to_string(),
        "  HACTOOL=\"$HOME/.local/share/hand-compiled/tools/hactool/hactool\"".to_string(),
        "else".to_string(),
        "  echo \"ERROR: hactool not found in PATH or ~/.local/share/hand-compiled/tools/bin.\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "if [ ! -f \"$BASE_NSP\" ]; then echo \"ERROR: Base NSP file not found: $BASE_NSP\" >&2; exit 1; fi".to_string(),
        "if [ ! -f \"$KEYS\" ]; then echo \"ERROR: Switch prod.keys not found: $KEYS\" >&2; exit 1; fi".to_string(),
        "find_nca_by_type() {".to_string(),
        "  dir=\"$1\"; want=\"$2\"; found=\"\"".to_string(),
        "  for f in \"$dir\"/*.nca; do".to_string(),
        "    [ -f \"$f\" ] || continue".to_string(),
        "    if \"$HACTOOL\" -k \"$KEYS\" \"$f\" 2>/dev/null | grep -qi \"Content Type:[[:space:]]*$want\"; then found=\"$f\"; break; fi".to_string(),
        "  done".to_string(),
        "  if [ -z \"$found\" ] && [ \"$want\" = \"Program\" ]; then found=\"$(ls -S \"$dir\"/*.nca 2>/dev/null | head -n 1)\"; fi".to_string(),
        "  printf '%s' \"$found\"".to_string(),
        "}".to_string(),
        "find_titlekey() {".to_string(),
        "  dir=\"$1\"; nca=\"$2\"; keys_file=\"$3\"".to_string(),
        "  rights_id=\"$(\"$HACTOOL\" -k \"$keys_file\" \"$nca\" 2>/dev/null | awk '/Rights ID:/ {print toupper($3); exit}')\"".to_string(),
        "  [ -n \"$rights_id\" ] || return 0".to_string(),
        "  [ \"$rights_id\" = \"00000000000000000000000000000000\" ] && return 0".to_string(),
        "  if command -v python3 >/dev/null 2>&1; then".to_string(),
        "    python3 - \"$dir\" \"$rights_id\" \"$keys_file\" <<'PY'\nimport glob, os, struct, sys\ntik_dir, want_rid, keys_file = sys.argv[1], sys.argv[2].lower(), sys.argv[3]\nsig_sizes = {0x10000: 0x240, 0x10001: 0x140, 0x10002: 0x80, 0x10003: 0x240, 0x10004: 0x140, 0x10005: 0x80}\nfor p in glob.glob(os.path.join(tik_dir, '*.tik')):\n    try:\n        with open(p, 'rb') as f:\n            data = f.read()\n        if len(data) < 0x2B0:\n            continue\n        sig = struct.unpack_from('<I', data, 0)[0]\n        base = sig_sizes.get(sig, 0x140)\n        if len(data) < base + 0x170:\n            continue\n        rid = data[base + 0x160:base + 0x170].hex().lower()\n        if rid == want_rid:\n            tk = data[base + 0x40:base + 0x50].hex().lower()\n            if tk != '0' * 32:\n                sys.stdout.write(tk)\n                sys.exit(0)\n    except Exception:\n        pass\nfor tkp in [os.path.join(os.path.dirname(keys_file), 'title.keys'), os.path.expanduser('~/.switch/title.keys')]:\n    if not os.path.isfile(tkp):\n        continue\n    try:\n        with open(tkp, 'r', encoding='utf-8', errors='ignore') as f:\n            for line in f:\n                if '=' not in line:\n                    continue\n                k, v = line.split('=', 1)\n                if k.strip().lower() == want_rid:\n                    val = v.strip().lower()\n                    if len(val) == 32:\n                        sys.stdout.write(val)\n                        sys.exit(0)\n    except Exception:\n        pass\nPY".to_string(),
        "  fi".to_string(),
        "}".to_string(),
        "rm -rf \"$EXTRACTED_DIR/base-romfs\" \"$EXTRACTED_DIR/update-exefs\" \"$EXTRACTED_DIR/update-romfs\" \"$WORK_BASE\" \"$WORK_UPDATE\"".to_string(),
        "mkdir -p \"$EXTRACTED_DIR/base-romfs\" \"$EXTRACTED_DIR/update-exefs\" \"$EXTRACTED_DIR/update-romfs\" \"$WORK_BASE\"".to_string(),
        "echo \"[Hand Compiled] Unpacking base NSP with hactool...\"".to_string(),
        "\"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_BASE\" \"$BASE_NSP\" >/dev/null 2>&1 || \"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_BASE\" \"$BASE_NSP\" >/dev/null".to_string(),
        "BASE_PROG=\"$(find_nca_by_type \"$WORK_BASE\" Program)\"".to_string(),
        "if [ -z \"$BASE_PROG\" ] || [ ! -f \"$BASE_PROG\" ]; then echo \"ERROR: Could not locate a Program NCA inside base NSP.\" >&2; exit 1; fi".to_string(),
        "BASE_TK=\"$(find_titlekey \"$WORK_BASE\" \"$BASE_PROG\" \"$KEYS\")\"".to_string(),
        "echo \"[Hand Compiled] Extracting base RomFS...\"".to_string(),
        "if [ -n \"$BASE_TK\" ]; then".to_string(),
        "  \"$HACTOOL\" -k \"$KEYS\" --titlekey=\"$BASE_TK\" --romfsdir=\"$EXTRACTED_DIR/base-romfs\" \"$BASE_PROG\" >/dev/null".to_string(),
        "else".to_string(),
        "  \"$HACTOOL\" -k \"$KEYS\" --romfsdir=\"$EXTRACTED_DIR/base-romfs\" \"$BASE_PROG\" >/dev/null".to_string(),
        "fi".to_string(),
    ];

    if let Some(upd) = update_expanded {
        lines.extend(vec![
            format!("UPDATE_NSP={}", shell_single_quote(&upd)),
            "if [ ! -f \"$UPDATE_NSP\" ]; then echo \"ERROR: Update NSP file not found: $UPDATE_NSP\" >&2; exit 1; fi".to_string(),
            "mkdir -p \"$WORK_UPDATE\"".to_string(),
            "echo \"[Hand Compiled] Unpacking update NSP with hactool...\"".to_string(),
            "\"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_UPDATE\" \"$UPDATE_NSP\" >/dev/null 2>&1 || \"$HACTOOL\" -k \"$KEYS\" -t pfs0 --outdir=\"$WORK_UPDATE\" \"$UPDATE_NSP\" >/dev/null".to_string(),
            "UPDATE_PROG=\"$(find_nca_by_type \"$WORK_UPDATE\" Program)\"".to_string(),
            "if [ -z \"$UPDATE_PROG\" ] || [ ! -f \"$UPDATE_PROG\" ]; then echo \"ERROR: Could not locate a Program NCA inside update NSP.\" >&2; exit 1; fi".to_string(),
            "UPDATE_TK=\"$(find_titlekey \"$WORK_UPDATE\" \"$UPDATE_PROG\" \"$KEYS\")\"".to_string(),
            "echo \"[Hand Compiled] Extracting update ExeFS and merged RomFS...\"".to_string(),
            "if [ -n \"$UPDATE_TK\" ]; then".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --titlekey=\"$UPDATE_TK\" --basenca=\"$BASE_PROG\" --exefsdir=\"$EXTRACTED_DIR/update-exefs\" --romfsdir=\"$EXTRACTED_DIR/update-romfs\" \"$UPDATE_PROG\" >/dev/null".to_string(),
            "else".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --basenca=\"$BASE_PROG\" --exefsdir=\"$EXTRACTED_DIR/update-exefs\" --romfsdir=\"$EXTRACTED_DIR/update-romfs\" \"$UPDATE_PROG\" >/dev/null".to_string(),
            "fi".to_string(),
        ]);
    } else {
        lines.extend(vec![
            "echo \"[Hand Compiled] Extracting base ExeFS...\"".to_string(),
            "if [ -n \"$BASE_TK\" ]; then".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --titlekey=\"$BASE_TK\" --exefsdir=\"$EXTRACTED_DIR/update-exefs\" \"$BASE_PROG\" >/dev/null".to_string(),
            "else".to_string(),
            "  \"$HACTOOL\" -k \"$KEYS\" --exefsdir=\"$EXTRACTED_DIR/update-exefs\" \"$BASE_PROG\" >/dev/null".to_string(),
            "fi".to_string(),
            "rm -rf \"$EXTRACTED_DIR/update-romfs\" && cp -al \"$EXTRACTED_DIR/base-romfs\" \"$EXTRACTED_DIR/update-romfs\" 2>/dev/null || cp -a \"$EXTRACTED_DIR/base-romfs\" \"$EXTRACTED_DIR/update-romfs\"".to_string(),
        ]);
    }

    lines.extend(vec![
        "if [ ! -f \"$EXTRACTED_DIR/update-exefs/main\" ]; then".to_string(),
        "  echo \"ERROR: hactool finished but update-exefs/main was not extracted. Ensure the NSP includes a valid .tik ticket (or title.keys beside prod.keys) and matching prod.keys.\" >&2".to_string(),
        "  exit 1".to_string(),
        "fi".to_string(),
        "find \"$EXTRACTED_DIR\" -name '._*' -delete 2>/dev/null || true".to_string(),
        "cleanup_nca".to_string(),
        "echo \"[Hand Compiled] Switch NSP extraction complete -> $EXTRACTED_DIR\"".to_string(),
    ]);

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn detects_nsp_paths_case_insensitively() {
        assert!(is_nsp_path("/home/deck/HandCompiled/roms/switch/Game.nsp"));
        assert!(is_nsp_path("  ~/Games/TITLE.NSP  "));
        assert!(!is_nsp_path("/home/deck/HandCompiled/roms/switch/ExtractedDir"));
        assert!(!is_nsp_path("/home/deck/HandCompiled/roms/switch/homebrew.nro"));
    }

    #[test]
    fn escapes_shell_paths_with_spaces_and_apostrophes() {
        assert_eq!(
            shell_single_quote("/home/deck/Link's Awakening (USA).nsp"),
            "'/home/deck/Link'\\''s Awakening (USA).nsp'"
        );
    }

    #[test]
    fn builds_base_nsp_extract_and_recomp_script() {
        let script = build_nsp_extract_and_recomp_script(
            "/home/deck/HandCompiled/roms/switch/My Game.nsp",
            None,
            "/home/deck/HandCompiled/keys/prod.keys",
            Path::new("/home/deck/.local/share/hand-compiled/compiled/my-game/.nsp_extracted"),
            "python3",
            &[
                "switchrecomp.py".to_string(),
                "/home/deck/HandCompiled/roms/switch/My Game.nsp".to_string(),
                "-o".to_string(),
                "/home/deck/.local/share/hand-compiled/compiled/my-game".to_string(),
            ],
            "/home/deck/HandCompiled/roms/switch/My Game.nsp",
        );

        assert!(script.contains("$HOME/.local/share/hand-compiled/tools/bin/hactool"));
        assert!(script.contains("-t pfs0 --outdir=\"$WORK_BASE\" \"$BASE_NSP\""));
        assert!(script.contains("find_titlekey"));
        assert!(script.contains("--titlekey=\"$BASE_TK\""));
        assert!(script.contains("[ ! -f \"$EXTRACTED_DIR/exefs/main\" ]"));
        assert!(script.contains("--exefsdir=\"$EXTRACTED_DIR/exefs\" --romfsdir=\"$EXTRACTED_DIR/romfs\" \"$BASE_PROG\""));
        assert!(!script.contains("--basenca="));
        assert!(script.contains("exec 'python3' 'switchrecomp.py' \"$EXTRACTED_DIR\" '-o' '/home/deck/.local/share/hand-compiled/compiled/my-game'"));
    }

    #[test]
    fn builds_merged_update_nsp_extract_and_recomp_script() {
        let script = build_nsp_extract_and_recomp_script(
            "/roms/base.nsp",
            Some("/roms/update.nsp"),
            "/keys/prod.keys",
            Path::new("/out/.nsp_extracted"),
            "python3",
            &[
                "switchrecomp.py".to_string(),
                "/roms/base.nsp".to_string(),
                "-o".to_string(),
                "/out".to_string(),
            ],
            "/roms/base.nsp",
        );

        assert!(script.contains("UPDATE_NSP='/roms/update.nsp'"));
        assert!(script.contains("--titlekey=\"$UPDATE_TK\""));
        assert!(script.contains("--basenca=\"$BASE_PROG\" --exefsdir=\"$EXTRACTED_DIR/exefs\" --romfsdir=\"$EXTRACTED_DIR/romfs\" \"$UPDATE_PROG\""));
        assert!(script.contains("cleanup_nca"));
    }

    #[test]
    fn detects_prod_keys_in_user_keys_dir() {
        let dir = tempdir().unwrap();
        let keys_dir = dir.path().join("keys");
        fs::create_dir_all(&keys_dir).unwrap();
        let prod_keys = keys_dir.join("prod.keys");
        fs::write(&prod_keys, b"dummy").unwrap();

        let found = detect_switch_prod_keys(dir.path().to_str().unwrap());
        assert_eq!(found.as_deref(), Some(prod_keys.to_str().unwrap()));
    }

    #[test]
    fn builds_switch_extracted_dir_script_without_exec() {
        let dir = PathBuf::from("/tmp/hc/extracted/savagewind");
        let script = build_switch_extracted_dir_script(
            "/roms/switch/botw.nsp",
            Some("/roms/switch/botw-1.9.0.nsp"),
            "/keys/prod.keys",
            &dir,
        );
        assert!(script.contains("--basenca"));
        assert!(script.contains("exefs/main"));
        assert!(!script.contains("\nexec "));
        assert!(script.contains("Ready! Select $EXTRACTED_DIR"));
    }

    #[test]
    fn builds_smm2_port_nsp_extract_script() {
        let script = build_port_nsp_extract_script(
            "/roms/switch/smm2_base.nsp",
            Some("/roms/switch/smm2_v303_update.nsp"),
            "/keys/prod.keys",
            Path::new("/builds/smm2recomp/.nsp_extracted"),
        );
        assert!(script.contains("base-romfs"));
        assert!(script.contains("update-exefs"));
        assert!(script.contains("update-romfs"));
        assert!(script.contains("find_titlekey"));
        assert!(script.contains("--basenca=\"$BASE_PROG\""));
        assert!(script.contains("update-exefs/main"));
    }
}
