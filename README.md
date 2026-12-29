<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/branding/readme-banner-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/branding/readme-banner-light.png">
    <img alt="Hand Compiled — Cross-distro Linux & handheld launcher for static game recompilations" src="assets/branding/readme-banner-dark.png" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/no5tyle/hand-compiled/actions/workflows/build-appimage.yml">
    <img alt="Build Linux AppImage" src="https://img.shields.io/github/actions/workflow/status/no5tyle/hand-compiled/build-appimage.yml?branch=main&label=Linux%20AppImage&style=flat-square">
  </a>
  <a href="https://github.com/no5tyle/hand-compiled-catalog">
    <img alt="Community Catalog" src="https://img.shields.io/badge/catalog-hand--compiled--catalog-2563eb?style=flat-square">
  </a>
  <a href="LICENSE">
    <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-171717?style=flat-square">
  </a>
</p>

**Hand Compiled** is a cross-distro Linux desktop and handheld launcher for static game recompilations and native console ports, built with **Tauri 2** (Rust + React/TypeScript + Tailwind CSS) and packaged as a portable **AppImage**.

---

## Features

1. **Controller-Navigable Big Picture UI (Web Gamepad API)**
   - Clean, flat Light & Dark interface designed for `1280×800` handhelds and desktops.
   - Polls `navigator.getGamepads()` via `requestAnimationFrame` with analog deadzone and D-Pad auto-repeat (`LB`/`RB` switches views, `A` launches/installs/compiles, `X` adds to Steam, `Start` toggles fullscreen), mirrored with keyboard controls.
   - Automatically applies `WEBKIT_DISABLE_DMABUF_RENDERER=1` inside Gamescope / Steam Gaming Mode and NVIDIA Linux sessions—no manual Steam Launch Options needed.

2. **Playable Game Port Recipes (`Ports`) & `recomplauncher.json` Discovery**
   - One-click installation of real community Linux ports (*Zelda 64: Recompiled*, *Banjo: Recompiled*, *Star Fox 64: Recompiled*, *Goemon 64: Recompiled*, *Unleashed Recompiled*, *Ship of Harkinian*, *2Ship2Harkinian*, *Starship*, *SpaghettiKart*) directly from official upstream GitHub Releases, Flatpak bundles, or source build recipes.
   - Automatically generates `recomplauncher.json` manifests, resolves relative paths, and scans library folders (`~/.local/share/hand-compiled/recomps/`) for drop-in standalone builds.

3. **Community Recompiler Catalog (`Recompilers`)**
   - Syncs generic CLI recompilers across **Switch, PSP, PS1, PS2, PS3, PS4, N64, GameCube/Wii, and Xbox 360** from [no5tyle/hand-compiled-catalog](https://github.com/no5tyle/hand-compiled-catalog) with local caching and a bundled offline fallback.
   - Built-in **Install Tool** / **Update Tool** pipeline plus post-compile ELF detection and Library auto-registration.

4. **Immutable Linux Detection & Distrobox Runner**
   - Inspects `/etc/os-release`, `/run/ostree-booted`, `/etc/steamos-release`, `rpm-ostree`, `steamos-readonly`, and `/proc/mounts` to detect immutable OSes (Bazzite, SteamOS, Fedora Atomic, ChimeraOS, NixOS).
   - Automatically delegates CLI builds through `distrobox enter --no-tty <container> -- <command> <args...>` while streaming `stdout`/`stderr` live to **Console**, with job cancellation.
   - Includes [packaging/distrobox-recomp.ini](packaging/distrobox-recomp.ini) to provision a `recomp-dev` build container (`distrobox assemble create --file packaging/distrobox-recomp.ini`).

5. **`/proc/sys/vm/mmap_min_addr` Guard**
   - Checks `/proc/sys/vm/mmap_min_addr` and `/etc/sysctl.d/*.conf` and offers a one-click PolicyKit (`pkexec`) action in **Settings → Linux System** to persist `vm.mmap_min_addr = 0` via `/etc/sysctl.d/99-recomp-mmap.conf`.

6. **Steam Gaming Mode `shortcuts.vdf` & SteamGridDB Artwork**
   - Pure-Rust Binary VDF parser/writer (`src-tauri/src/steam_vdf.rs`) with Steam's `CRC32(exe + appname) | 0x80000000` AppID calculation, native + Flatpak Steam profile discovery, `.bak` backups, and atomic writes.
   - Optional SteamGridDB API integration downloads vertical capsule, hero, logo, and icon artwork into both your Library and Steam's `userdata/<id>/config/grid/`.

---

## Quick Start (Linux / Steam Deck)

### Download AppImage
Grab the latest `Hand-Compiled-Linux-AppImage` artifact from [GitHub Actions](https://github.com/no5tyle/hand-compiled/actions/workflows/build-appimage.yml):

```bash
chmod +x Hand*.AppImage
./Hand*.AppImage
```

### Build from Source

Install Tauri 2 Linux dependencies (`webkit2gtk-4.1`, `gtk3`, `librsvg`, `patchelf`, Node.js 20+, Rust stable):

```bash
npm ci
npm run tauri:dev

# Run Rust unit tests
cd src-tauri && cargo test

# Build portable Linux AppImage
./scripts/build-appimage.sh
```

---

## Branding & Community Assets

Editable vector sources and rendered PNGs (512×512 icons, 1600×900 Discord server banner, and 1280×340 Light/Dark README headers) are included in [`assets/branding/`](assets/branding/).

## License

Licensed under the [MIT License](LICENSE). Hand Compiled does not bundle third-party recompilers, BIOS files, or game assets; external recompiler tools and community ports remain subject to their respective upstream licenses.
