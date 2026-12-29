#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Automatically mitigate known WebKitGTK DMA-BUF blank-window issues inside
/// Gamescope (Steam Gaming Mode on SteamOS/Bazzite/CachyOS) and NVIDIA Linux hosts
/// before GTK/WebKit initializes, unless the user explicitly overrides the env var.
#[cfg(target_os = "linux")]
fn apply_linux_webkit_workarounds() {
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_some() {
        return;
    }

    let in_gamescope = std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
        || std::env::var_os("SteamGamepadUI").is_some()
        || std::env::var_os("STEAM_DECK").is_some();
    let has_nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists();

    if in_gamescope || has_nvidia {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    apply_linux_webkit_workarounds();

    hand_compiled_lib::run()
}
