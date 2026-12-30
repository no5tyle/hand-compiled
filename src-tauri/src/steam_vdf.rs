use crc32fast::Hasher;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

const TYPE_MAP: u8 = 0x00;
const TYPE_STRING: u8 = 0x01;
const TYPE_INT32: u8 = 0x02;
const MAP_END: u8 = 0x08;

#[derive(Debug, Error)]
pub enum VdfError {
    #[error("Unexpected end of binary VDF stream at offset {0}")]
    UnexpectedEof(usize),
    #[error("Unsupported VDF value type 0x{0:02x} at offset {1}")]
    UnsupportedType(u8, usize),
    #[error("Invalid UTF-8 string in VDF at offset {0}")]
    InvalidUtf8(usize),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Steam userdata directory not found")]
    SteamNotFound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Map(VdfMap),
    String(String),
    Int32(u32),
}

pub type VdfMap = Vec<(String, VdfValue)>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamUserProfile {
    pub user_id: String,
    #[serde(default)]
    pub persona_name: Option<String>,
    #[serde(default)]
    pub account_name: Option<String>,
    pub shortcuts_vdf_path: String,
    pub shortcuts_exists: bool,
    pub steam_root: String,
}

const STEAM_ID64_BASE: u64 = 76561197960265728;

fn parse_text_vdf_kv(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('"') {
        return None;
    }
    let rest = &trimmed[1..];
    let key_end = rest.find('"')?;
    let key = &rest[..key_end];
    let after_key = rest[key_end + 1..].trim_start();
    if !after_key.starts_with('"') {
        return None;
    }
    let val_rest = &after_key[1..];
    let val_end = val_rest.find('"')?;
    Some((key, &val_rest[..val_end]))
}

/// Extracts `PersonaName` from a Steam user's `config/localconfig.vdf`.
fn read_localconfig_persona_name(localconfig_path: &Path) -> Option<String> {
    let raw = fs::read_to_string(localconfig_path).ok()?;
    for line in raw.lines() {
        if let Some((k, v)) = parse_text_vdf_kv(line) {
            if k.eq_ignore_ascii_case("PersonaName") && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Extracts `(account_name, persona_name)` for a numeric `user_id` from `<steam_base>/config/loginusers.vdf`.
fn read_loginusers_names(steam_base: &Path, user_id: &str) -> (Option<String>, Option<String>) {
    let Ok(uid_num) = user_id.parse::<u64>() else {
        return (None, None);
    };
    let target_steamid64 = (STEAM_ID64_BASE + uid_num).to_string();
    let loginusers_path = steam_base.join("config").join("loginusers.vdf");
    let Ok(raw) = fs::read_to_string(loginusers_path) else {
        return (None, None);
    };

    let mut depth = 0i32;
    let mut pending_key: Option<String> = None;
    let mut in_target = false;
    let mut target_depth = 0i32;
    let mut account_name: Option<String> = None;
    let mut persona_name: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "{" {
            depth += 1;
            if pending_key.as_deref() == Some(target_steamid64.as_str()) {
                in_target = true;
                target_depth = depth;
            }
            pending_key = None;
            continue;
        }
        if trimmed == "}" {
            if in_target && depth == target_depth {
                break;
            }
            depth -= 1;
            continue;
        }
        if let Some((k, v)) = parse_text_vdf_kv(trimmed) {
            if in_target && depth == target_depth {
                if k.eq_ignore_ascii_case("AccountName") && !v.trim().is_empty() {
                    account_name = Some(v.trim().to_string());
                } else if k.eq_ignore_ascii_case("PersonaName") && !v.trim().is_empty() {
                    persona_name = Some(v.trim().to_string());
                }
            }
            pending_key = None;
        } else if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
            pending_key = Some(trimmed[1..trimmed.len() - 1].to_string());
        }
    }

    (account_name, persona_name)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamShortcutRequest {
    pub app_name: String,
    pub exe_path: String,
    pub start_dir: Option<String>,
    pub icon_path: Option<String>,
    #[serde(default)]
    pub cover_art_path: Option<String>,
    #[serde(default)]
    pub wide_art_path: Option<String>,
    #[serde(default)]
    pub hero_art_path: Option<String>,
    #[serde(default)]
    pub logo_art_path: Option<String>,
    pub launch_options: Option<String>,
    pub tags: Vec<String>,
    /// Optional explicit Steam user ID; if None, uses preferred or first detected profile
    pub steam_user_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamInjectResult {
    pub steam_user_id: String,
    pub shortcuts_vdf_path: String,
    pub backup_path: Option<String>,
    pub app_id: u32,
    pub updated_existing: bool,
    pub total_shortcuts: usize,
    pub grid_artwork_written: Vec<String>,
}

/// Computes Steam's non-Steam shortcut AppID: `CRC32(exe + appname) | 0x80000000`.
pub fn compute_steam_shortcut_appid(exe: &str, app_name: &str) -> u32 {
    let mut hasher = Hasher::new();
    hasher.update(exe.as_bytes());
    hasher.update(app_name.as_bytes());
    hasher.finalize() | 0x8000_0000
}

fn quote_if_needed(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed.to_string()
    } else {
        format!("\"{trimmed}\"")
    }
}

pub fn parse_binary_vdf(data: &[u8]) -> Result<VdfMap, VdfError> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let mut pos = 0usize;
    let map = parse_map(data, &mut pos)?;
    Ok(map)
}

fn read_cstring(data: &[u8], pos: &mut usize) -> Result<String, VdfError> {
    let start = *pos;
    while *pos < data.len() && data[*pos] != 0x00 {
        *pos += 1;
    }
    if *pos >= data.len() {
        return Err(VdfError::UnexpectedEof(start));
    }
    let slice = &data[start..*pos];
    *pos += 1; // consume NUL
    String::from_utf8(slice.to_vec()).map_err(|_| VdfError::InvalidUtf8(start))
}

fn parse_map(data: &[u8], pos: &mut usize) -> Result<VdfMap, VdfError> {
    let mut entries = Vec::new();
    while *pos < data.len() {
        let tag = data[*pos];
        *pos += 1;
        if tag == MAP_END {
            return Ok(entries);
        }
        let key = read_cstring(data, pos)?;
        let value = match tag {
            TYPE_MAP => VdfValue::Map(parse_map(data, pos)?),
            TYPE_STRING => VdfValue::String(read_cstring(data, pos)?),
            TYPE_INT32 => {
                if *pos + 4 > data.len() {
                    return Err(VdfError::UnexpectedEof(*pos));
                }
                let val = u32::from_le_bytes([
                    data[*pos],
                    data[*pos + 1],
                    data[*pos + 2],
                    data[*pos + 3],
                ]);
                *pos += 4;
                VdfValue::Int32(val)
            }
            other => return Err(VdfError::UnsupportedType(other, *pos - 1)),
        };
        entries.push((key, value));
    }
    Ok(entries)
}

pub fn serialize_binary_vdf(root: &VdfMap) -> Vec<u8> {
    let mut buf = Vec::new();
    write_map(root, &mut buf);
    buf
}

fn write_cstring(s: &str, buf: &mut Vec<u8>) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0x00);
}

fn write_map(map: &VdfMap, buf: &mut Vec<u8>) {
    for (key, value) in map {
        match value {
            VdfValue::Map(children) => {
                buf.push(TYPE_MAP);
                write_cstring(key, buf);
                write_map(children, buf);
            }
            VdfValue::String(s) => {
                buf.push(TYPE_STRING);
                write_cstring(key, buf);
                write_cstring(s, buf);
            }
            VdfValue::Int32(n) => {
                buf.push(TYPE_INT32);
                write_cstring(key, buf);
                buf.extend_from_slice(&n.to_le_bytes());
            }
        }
    }
    buf.push(MAP_END);
}

fn get_map_string<'a>(map: &'a VdfMap, key: &str) -> Option<&'a str> {
    map.iter().find_map(|(k, v)| {
        if k.eq_ignore_ascii_case(key) {
            if let VdfValue::String(s) = v {
                return Some(s.as_str());
            }
        }
        None
    })
}

fn build_shortcut_entry(req: &SteamShortcutRequest) -> (u32, VdfMap) {
    let expanded_exe = shellexpand::tilde(&req.exe_path).into_owned();
    let quoted_exe = quote_if_needed(&expanded_exe);

    let derived_start_dir = req
        .start_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| shellexpand::tilde(s).into_owned())
        .unwrap_or_else(|| {
            Path::new(&expanded_exe)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        });
    let quoted_start_dir = quote_if_needed(&derived_start_dir);

    let app_id = compute_steam_shortcut_appid(&quoted_exe, &req.app_name);

    let mut tags_map = Vec::new();
    let mut final_tags = req.tags.clone();
    if !final_tags.iter().any(|t| t.eq_ignore_ascii_case("Recomp")) {
        final_tags.insert(0, "Recomp".to_string());
    }
    for (idx, tag) in final_tags.into_iter().enumerate() {
        tags_map.push((idx.to_string(), VdfValue::String(tag)));
    }

    let resolved_icon = req
        .icon_path
        .as_deref()
        .or(req.cover_art_path.as_deref())
        .filter(|p| {
            let trimmed = p.trim();
            !trimmed.is_empty()
                && !trimmed.starts_with("http://")
                && !trimmed.starts_with("https://")
        })
        .map(|p| shellexpand::tilde(p).into_owned())
        .unwrap_or_default();

    let entry = vec![
        ("appid".to_string(), VdfValue::Int32(app_id)),
        ("AppName".to_string(), VdfValue::String(req.app_name.clone())),
        ("Exe".to_string(), VdfValue::String(quoted_exe)),
        ("StartDir".to_string(), VdfValue::String(quoted_start_dir)),
        ("icon".to_string(), VdfValue::String(resolved_icon)),
        ("ShortcutPath".to_string(), VdfValue::String(String::new())),
        (
            "LaunchOptions".to_string(),
            VdfValue::String(req.launch_options.clone().unwrap_or_default()),
        ),
        ("IsHidden".to_string(), VdfValue::Int32(0)),
        ("AllowDesktopConfig".to_string(), VdfValue::Int32(1)),
        ("AllowOverlay".to_string(), VdfValue::Int32(1)),
        ("OpenVR".to_string(), VdfValue::Int32(0)),
        ("Devkit".to_string(), VdfValue::Int32(0)),
        ("DevkitGameID".to_string(), VdfValue::String(String::new())),
        ("DevkitOverrideAppID".to_string(), VdfValue::Int32(0)),
        ("LastPlayTime".to_string(), VdfValue::Int32(0)),
        ("FlatpakAppID".to_string(), VdfValue::String(String::new())),
        ("tags".to_string(), VdfValue::Map(tags_map)),
    ];

    (app_id, entry)
}

/// Discovers Steam user profiles across native Linux, SteamOS, and Flatpak Steam installations.
pub fn discover_steam_profiles(custom_userdata_dir: Option<&str>) -> Vec<SteamUserProfile> {
    let mut candidate_roots: Vec<PathBuf> = Vec::new();
    if let Some(custom) = custom_userdata_dir {
        if !custom.trim().is_empty() {
            candidate_roots.push(PathBuf::from(shellexpand::tilde(custom).into_owned()));
        }
    }

    if let Some(home) = dirs::home_dir() {
        candidate_roots.push(home.join(".local/share/Steam/userdata"));
        candidate_roots.push(home.join(".steam/steam/userdata"));
        candidate_roots.push(home.join(".steam/root/userdata"));
        candidate_roots.push(
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/userdata"),
        );
    }

    let mut seen_canonical = std::collections::HashSet::new();
    let mut profiles = Vec::new();

    for userdata_root in candidate_roots {
        if !userdata_root.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&userdata_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(user_id) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // Steam userdata account directories are numeric (skip "0" and "anonymous")
            if !user_id.chars().all(|c| c.is_ascii_digit()) || user_id == "0" {
                continue;
            }
            let config_dir = path.join("config");
            let vdf_path = config_dir.join("shortcuts.vdf");
            let canonical_key = fs::canonicalize(&path)
                .unwrap_or_else(|_| path.clone())
                .to_string_lossy()
                .to_string();
            if !seen_canonical.insert(canonical_key) {
                continue;
            }
            let (login_account, login_persona) = userdata_root
                .parent()
                .map(|steam_base| read_loginusers_names(steam_base, user_id))
                .unwrap_or((None, None));
            let persona_name = read_localconfig_persona_name(&config_dir.join("localconfig.vdf"))
                .or(login_persona);
            profiles.push(SteamUserProfile {
                user_id: user_id.to_string(),
                persona_name,
                account_name: login_account,
                shortcuts_vdf_path: vdf_path.to_string_lossy().to_string(),
                shortcuts_exists: vdf_path.exists(),
                steam_root: userdata_root.to_string_lossy().to_string(),
            });
        }
    }

    profiles
}

/// Upserts a non-Steam shortcut into `shortcuts.vdf` atomically with a `.bak` backup.
pub fn inject_shortcut_into_vdf(
    vdf_path: &Path,
    steam_user_id: &str,
    req: &SteamShortcutRequest,
) -> Result<SteamInjectResult, VdfError> {
    if let Some(parent) = vdf_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut backup_path = None;
    let mut root: VdfMap = if vdf_path.exists() {
        let existing_bytes = fs::read(vdf_path)?;
        let bak = vdf_path.with_extension("vdf.bak");
        fs::write(&bak, &existing_bytes)?;
        backup_path = Some(bak.to_string_lossy().to_string());
        if existing_bytes.is_empty() {
            Vec::new()
        } else {
            parse_binary_vdf(&existing_bytes)?
        }
    } else {
        Vec::new()
    };

    // Locate or create top-level "shortcuts" map
    let shortcuts_pos = root
        .iter()
        .position(|(k, _)| k.eq_ignore_ascii_case("shortcuts"));

    if shortcuts_pos.is_none() {
        root.push(("shortcuts".to_string(), VdfValue::Map(Vec::new())));
    }

    let shortcuts_idx = root
        .iter()
        .position(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
        .unwrap();

    let (app_id, new_entry) = build_shortcut_entry(req);
    let expanded_exe = quote_if_needed(&shellexpand::tilde(&req.exe_path).into_owned());

    let (updated_existing, total_shortcuts) = match &mut root[shortcuts_idx].1 {
        VdfValue::Map(shortcuts_map) => {
            let existing_idx = shortcuts_map.iter().position(|(_, val)| {
                if let VdfValue::Map(entry_map) = val {
                    let same_name = get_map_string(entry_map, "AppName")
                        .map(|n| n.eq_ignore_ascii_case(&req.app_name))
                        .unwrap_or(false);
                    let same_exe = get_map_string(entry_map, "Exe")
                        .map(|e| e == expanded_exe)
                        .unwrap_or(false);
                    same_name || same_exe
                } else {
                    false
                }
            });

            if let Some(idx) = existing_idx {
                shortcuts_map[idx].1 = VdfValue::Map(new_entry);
                (true, shortcuts_map.len())
            } else {
                let next_key = shortcuts_map.len().to_string();
                shortcuts_map.push((next_key, VdfValue::Map(new_entry)));
                (false, shortcuts_map.len())
            }
        }
        other => {
            *other = VdfValue::Map(vec![("0".to_string(), VdfValue::Map(new_entry))]);
            (false, 1)
        }
    };

    let bytes = serialize_binary_vdf(&root);
    let tmp_path = vdf_path.with_extension("vdf.tmp");
    fs::write(&tmp_path, &bytes)?;
    fs::rename(&tmp_path, vdf_path)?;

    let grid_artwork_written =
        if let Some(grid_dir) = crate::steam_grid::steam_grid_dir_from_vdf(vdf_path) {
            crate::steam_grid::inject_grid_artwork_files(
                &grid_dir,
                app_id,
                &crate::steam_grid::SteamGridArtwork {
                    vertical_capsule: req.cover_art_path.clone(),
                    wide_capsule: req
                        .wide_art_path
                        .clone()
                        .or_else(|| req.cover_art_path.clone()),
                    hero: req.hero_art_path.clone(),
                    logo: req.logo_art_path.clone(),
                    icon: req.icon_path.clone().or_else(|| req.cover_art_path.clone()),
                },
            )
            .unwrap_or_default()
        } else {
            Vec::new()
        };

    Ok(SteamInjectResult {
        steam_user_id: steam_user_id.to_string(),
        shortcuts_vdf_path: vdf_path.to_string_lossy().to_string(),
        backup_path,
        app_id,
        updated_existing,
        total_shortcuts,
        grid_artwork_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn steam_appid_has_high_bit_set_and_is_deterministic() {
        let id1 = compute_steam_shortcut_appid("\"/games/zelda\"", "Zelda 64 Recompiled");
        let id2 = compute_steam_shortcut_appid("\"/games/zelda\"", "Zelda 64 Recompiled");
        assert_eq!(id1, id2);
        assert_ne!(id1 & 0x8000_0000, 0);
    }

    #[test]
    fn binary_vdf_roundtrip_and_idempotent_upsert() {
        let dir = tempdir().unwrap();
        let vdf_path = dir.path().join("shortcuts.vdf");

        let req1 = SteamShortcutRequest {
            app_name: "Zelda 64: Recompiled".to_string(),
            exe_path: "/home/deck/recomps/zelda/Zelda64Recompiled".to_string(),
            start_dir: Some("/home/deck/recomps/zelda".to_string()),
            icon_path: None,
            cover_art_path: None,
            wide_art_path: None,
            hero_art_path: None,
            logo_art_path: None,
            launch_options: Some("MANGOHUD=1 %command%".to_string()),
            tags: vec!["N64".to_string()],
            steam_user_id: Some("123456".to_string()),
        };

        let res1 = inject_shortcut_into_vdf(&vdf_path, "123456", &req1).unwrap();
        assert!(!res1.updated_existing);
        assert_eq!(res1.total_shortcuts, 1);

        // Inject a second distinct game
        let req2 = SteamShortcutRequest {
            app_name: "Switch Recomp Game".to_string(),
            exe_path: "/home/deck/recomps/switch/game_recomp".to_string(),
            start_dir: None,
            icon_path: None,
            cover_art_path: None,
            wide_art_path: None,
            hero_art_path: None,
            logo_art_path: None,
            launch_options: None,
            tags: vec!["Switch".to_string()],
            steam_user_id: Some("123456".to_string()),
        };

        let res2 = inject_shortcut_into_vdf(&vdf_path, "123456", &req2).unwrap();
        assert!(!res2.updated_existing);
        assert_eq!(res2.total_shortcuts, 2);
        assert!(res2.backup_path.is_some());

        // Re-inject req1 with updated launch options -> should update in place, not duplicate
        let mut req1_updated = req1.clone();
        req1_updated.launch_options = Some("--fullscreen".to_string());
        let res3 = inject_shortcut_into_vdf(&vdf_path, "123456", &req1_updated).unwrap();
        assert!(res3.updated_existing);
        assert_eq!(res3.total_shortcuts, 2);

        // Parse written binary VDF and verify integrity
        let raw = fs::read(&vdf_path).unwrap();
        let parsed = parse_binary_vdf(&raw).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "shortcuts");
        if let VdfValue::Map(items) = &parsed[0].1 {
            assert_eq!(items.len(), 2);
            if let VdfValue::Map(first) = &items[0].1 {
                assert_eq!(get_map_string(first, "AppName"), Some("Zelda 64: Recompiled"));
                assert_eq!(get_map_string(first, "LaunchOptions"), Some("--fullscreen"));
            } else {
                panic!("Expected map for shortcut 0");
            }
        } else {
            panic!("Expected map for shortcuts root");
        }
    }

    #[test]
    fn injects_vertical_wide_and_icon_grid_art_from_cover_fallback() {
        let dir = tempdir().unwrap();
        let vdf_path = dir.path().join("config/shortcuts.vdf");
        let cover_path = dir.path().join("banjo-cover.png");
        fs::write(&cover_path, b"fake-png-bytes").unwrap();

        let req = SteamShortcutRequest {
            app_name: "Banjo: Recompiled".to_string(),
            exe_path: "/home/deck/.local/share/hand-compiled/recomps/banjo-recompiled/BanjoRecompiled"
                .to_string(),
            start_dir: Some(
                "/home/deck/.local/share/hand-compiled/recomps/banjo-recompiled".to_string(),
            ),
            icon_path: None,
            cover_art_path: Some(cover_path.to_string_lossy().to_string()),
            wide_art_path: None,
            hero_art_path: None,
            logo_art_path: None,
            launch_options: None,
            tags: vec!["N64".to_string()],
            steam_user_id: Some("123456".to_string()),
        };

        let res = inject_shortcut_into_vdf(&vdf_path, "123456", &req).unwrap();
        let grid_dir = dir.path().join("config/grid");
        assert_eq!(res.grid_artwork_written.len(), 3);
        assert!(grid_dir.join(format!("{}p.png", res.app_id)).exists());
        assert!(grid_dir.join(format!("{}.png", res.app_id)).exists());
        assert!(grid_dir.join(format!("{}_icon.png", res.app_id)).exists());

        let raw = fs::read(&vdf_path).unwrap();
        let parsed = parse_binary_vdf(&raw).unwrap();
        if let VdfValue::Map(items) = &parsed[0].1 {
            if let VdfValue::Map(entry) = &items[0].1 {
                assert_eq!(
                    get_map_string(entry, "icon"),
                    Some(cover_path.to_string_lossy().as_ref())
                );
            } else {
                panic!("Expected shortcut entry map");
            }
        } else {
            panic!("Expected shortcuts map");
        }
    }

    #[test]
    fn parses_steam_account_and_persona_names_from_vdf() {
        let dir = tempdir().unwrap();
        let uid = "123456";
        let steamid64 = STEAM_ID64_BASE + 123456u64;
        let cfg_dir = dir.path().join("config");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("loginusers.vdf"),
            format!(
                "\"users\"\n{{\n\t\"{steamid64}\"\n\t{{\n\t\t\"AccountName\"\t\t\"simonlogin\"\n\t\t\"PersonaName\"\t\t\"Simon\"\n\t}}\n}}\n"
            ),
        )
        .unwrap();

        let (acct, persona) = read_loginusers_names(dir.path(), uid);
        assert_eq!(acct.as_deref(), Some("simonlogin"));
        assert_eq!(persona.as_deref(), Some("Simon"));

        let lc_path = cfg_dir.join("localconfig.vdf");
        fs::write(
            &lc_path,
            "\"UserLocalConfigStore\"\n{\n\t\"friends\"\n\t{\n\t\t\"PersonaName\"\t\t\"Simon Deck\"\n\t}\n}\n",
        )
        .unwrap();
        assert_eq!(
            read_localconfig_persona_name(&lc_path).as_deref(),
            Some("Simon Deck")
        );
    }
}
