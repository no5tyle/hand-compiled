# Hand Compiled — Cross-Distro Linux Game Recomp Launcher

A Tauri 2 (Rust + React/TypeScript + Tailwind CSS) desktop & handheld launcher built for Linux (SteamOS, Bazzite, Arch, Fedora, Ubuntu) and packaged as a portable **AppImage**.

## Features

1. **Controller-Navigable Big Picture UI (Web Gamepad API)**
   - Polls `navigator.getGamepads()` via `requestAnimationFrame` with left-stick deadzone + D-Pad auto-repeat.
   - `LB / RB` switches views (`Library`, `Recompilers`, `Build Console`, `System`), `A` launches/confirms, `X` injects into Steam Gaming Mode (`shortcuts.vdf`), `Y` jumps to System Preflight, and `Start` toggles fullscreen.
   - Keyboard navigation (`Arrows`/`WASD`, `Enter`, `Q`/`E`, `X`, `Y`, `F11`) mirrors gamepad bindings seamlessly.

2. **Standalone Game Recomps (`recomplauncher.json`) & Community Recompiler Catalog**
   - Auto-scans configured library directories for `**/recomplauncher.json` manifests and supports one-click JSON import.
   - Syncs community CLI recompiler definitions (Switch, PSP, PS1–PS4, N64, GameCube/Wii, Xbox 360) from [no5tyle/hand-compiled-catalog](https://github.com/no5tyle/hand-compiled-catalog) with local caching and a bundled offline fallback. Open a PR in the catalog repo to add or update recompilers without waiting for a launcher release.

3. **Immutable Distro Detection & Distrobox Runner**
   - Inspects `/etc/os-release`, `/run/ostree-booted`, `/etc/steamos-release`, `rpm-ostree`, `steamos-readonly`, and `/proc/mounts` to detect immutable Linux distributions (Bazzite, SteamOS, Fedora Silverblue/Kinoite, ChimeraOS, NixOS).
   - Automatically delegates CLI compilation jobs through `distrobox enter --no-tty <container> -- <command> <args...>` while streaming `stdout` and `stderr` line-by-line to the Build Console via Tauri events, with live job cancellation.
   - Includes `packaging/distrobox-recomp.ini` to provision a `recomp-dev` toolchain container via `distrobox assemble create --file packaging/distrobox-recomp.ini`.

4. **`/proc/sys/vm/mmap_min_addr` Guard & One-Click Persistence**
   - Reads `/proc/sys/vm/mmap_min_addr` and inspects `/etc/sysctl.d/*.conf` for persisted `vm.mmap_min_addr = 0`.
   - Offers a one-click button invoking PolicyKit (`pkexec`) to write `/etc/sysctl.d/99-recomp-mmap.conf`, reload `sysctl --system`, and set `vm.mmap_min_addr=0` immediately (plus a copy-command fallback).

5. **Steam Gaming Mode `shortcuts.vdf` Binary Injector**
   - Pure-Rust Binary VDF parser & writer (`src-tauri/src/steam_vdf.rs`) that computes Steam's exact `CRC32(exe + appname) | 0x80000000` AppID.
   - Auto-discovers native Linux, SteamOS, and Flatpak Steam `userdata/<id>/config/shortcuts.vdf` profiles.
   - Performs idempotent upserts (no duplicate shortcuts), writes a `.bak` backup before every modification, and replaces `shortcuts.vdf` atomically.

## Development & AppImage Packaging

### Prerequisites (Linux)
Install Tauri 2 system libraries (`webkit2gtk-4.1`, `gtk3`, `librsvg`, `patchelf`, `fuse2` or `APPIMAGE_EXTRACT_AND_RUN=1`), Node.js 20+, and Rust stable.

```bash
# Install dependencies
npm install

# Run React UI + Tauri desktop shell in dev mode
npm run tauri:dev

# Run Rust unit tests (VDF binary roundtrip, immutable distro detection, Distrobox plan, sysctl & manifest tests)
cd src-tauri && cargo test

# Build portable Linux AppImage
chmod +x scripts/build-appimage.sh
./scripts/build-appimage.sh
```

## License

Licensed under the [MIT License](LICENSE). Hand Compiled does not bundle third-party recompilers, BIOS files, or game assets; external recompiler tools remain subject to their respective upstream licenses.

