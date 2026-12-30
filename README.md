<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/branding/readme-banner-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/branding/readme-banner-light.png">
  <img alt="Hand Compiled — Cross-distro Linux & handheld launcher for static game recompilations" src="assets/branding/readme-banner-dark.png" width="100%">
</picture>

<br />
<br />

<p>
  <a href="https://github.com/no5tyle/hand-compiled/actions/workflows/build-appimage.yml">
    <img alt="Linux AppImage CI" src="https://img.shields.io/github/actions/workflow/status/no5tyle/hand-compiled/build-appimage.yml?branch=main&label=Linux%20AppImage&style=flat-square&color=10b981">
  </a>
  <a href="https://no5tyle.github.io/hand-compiled-catalog/">
    <img alt="Compatibility DB" src="https://img.shields.io/badge/Website-Hand%20Compiled%20DB-2563eb?style=flat-square">
  </a>
  <a href="https://discord.gg/7kH6V2SfUG">
    <img alt="Discord Community" src="https://img.shields.io/badge/Discord-Join%20Server-5865F2?style=flat-square">
  </a>
  <a href="https://github.com/no5tyle/hand-compiled-catalog#playable-game-ports">
    <img alt="Ports count" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2Fno5tyle%2Fhand-compiled-catalog%2Fmain%2Fcatalog.json&query=%24.ports.length&label=Ports&style=flat-square&color=171717">
  </a>
  <a href="https://github.com/no5tyle/hand-compiled-catalog#generic-cli-recompilers">
    <img alt="Recompilers count" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2Fno5tyle%2Fhand-compiled-catalog%2Fmain%2Fcatalog.json&query=%24.recompilers.length&label=Recompilers&style=flat-square&color=171717">
  </a>
  <img alt="Tauri 2 + Rust" src="https://img.shields.io/badge/Stack-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-171717?style=flat-square">
  <a href="LICENSE">
    <img alt="MIT License" src="https://img.shields.io/badge/License-MIT-525252?style=flat-square">
  </a>
</p>

<p>
  <strong>A cross-distro Linux desktop &amp; handheld launcher for static game recompilations and native console ports.</strong><br />
  Built for Steam Deck, ROG Ally, Legion Go, Bazzite, SteamOS, CachyOS, and Linux desktops — packaged as a portable <code>.AppImage</code>.
</p>

<p>
  <a href="#features">Features</a> &nbsp;·&nbsp;
  <a href="#playable-ports--recompilers">Ports &amp; Recompilers</a> &nbsp;·&nbsp;
  <a href="#user-file-folders">User Folders</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick Start</a> &nbsp;·&nbsp;
  <a href="#steam-deck--handheld-setup">Handheld Setup</a> &nbsp;·&nbsp;
  <a href="#manifest-format">Manifest Format</a>
</p>

</div>

---

<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/ports-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/ports-light.png">
    <img alt="Hand Compiled Playable Ports view" src="assets/screenshots/ports-dark.png" width="92%">
  </picture>
  <p><sub>Light &amp; Dark Big Picture interface built for 1280×800 handheld displays and full controller navigation.</sub></p>
</div>

<table>
  <tr>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/recompilers-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/recompilers-light.png">
        <img alt="CLI Recompilers with NSP extraction and artwork search" src="assets/screenshots/recompilers-dark.png" width="100%">
      </picture>
      <sub><strong>CLI Recompilers</strong> — Dependency preflight, <code>.NSP</code> auto-extraction, and Steam artwork search</sub>
    </td>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/library-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/library-light.png">
        <img alt="Installed standalone game library" src="assets/screenshots/library-dark.png" width="100%">
      </picture>
      <sub><strong>Library</strong> — Installed ports and recompilations with one-click Steam Grid injection</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/ports-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/ports-light.png">
        <img alt="Playable Game Ports catalog" src="assets/screenshots/ports-dark.png" width="100%">
      </picture>
      <sub><strong>Playable Ports</strong> — Upstream release installer with cover art and <code>$ROMS</code> folder pickers</sub>
    </td>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/settings-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/settings-light.png">
        <img alt="Settings with AppImage self-updater and scaffolded folders" src="assets/screenshots/settings-dark.png" width="100%">
      </picture>
      <sub><strong>Settings</strong> — Built-in AppImage self-updater and <code>~/HandCompiled</code> folder scaffolding</sub>
    </td>
  </tr>
</table>

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Controller-First Big Picture UI</h3>
      <p>Full <strong>Web Gamepad API</strong> navigation (Steam Deck, Xbox, DualSense, generic Linux controllers) with analog deadzone, D-Pad repeat, and mirrored keyboard shortcuts across Light, Dark, and System themes.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Playable Game Ports</h3>
      <p>Install native Linux ports and static recompilations (SMM2 Recomp, Zelda 64, Banjo, Star Fox 64, Sonic Unleashed, Ship of Harkinian, OpenGOAL, and more) directly from official upstream releases, Flatpak bundles, or source build recipes.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Immutable Distro &amp; Distrobox Runner</h3>
      <p>Detects <strong>Bazzite, SteamOS, Fedora Atomic, ChimeraOS, and NixOS</strong> and delegates builds to a configured Distrobox container while streaming <code>stdout</code>/<code>stderr</code> live to the console.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Cross-Distro Dependency Preflight</h3>
      <p>Resolves declarative capabilities (<code>sdl3</code>, <code>vma</code>, <code>shaderc</code>, <code>lld</code>, <code>hactool</code>, <code>system-fonts</code>) for Fedora, Arch, and Debian, runs preflight checks, applies distro shims, and flags likely missing packages on build failures.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Standardized User File Folders</h3>
      <p>Automatically scaffolds <code>~/HandCompiled/</code> (<code>roms/</code>, <code>bios/</code>, <code>keys/</code>, <code>firmware/</code>, <code>saves/</code>, <code>mods/</code>) on launch. File pickers open directly to the expected folder while letting you browse anywhere else.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Steam Gaming Mode &amp; Artwork</h3>
      <p>Pure-Rust binary <code>shortcuts.vdf</code> injector with CRC32 AppID calculation, <code>.bak</code> backups, atomic writes, and optional <strong>SteamGridDB</strong> artwork sync into <code>config/grid/</code>.</p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Kernel <code>vm.mmap_min_addr</code> Guard</h3>
      <p>Checks <code>/proc/sys/vm/mmap_min_addr</code> and offers a one-click PolicyKit (<code>pkexec</code>) action to persist <code>vm.mmap_min_addr = 0</code> in <code>/etc/sysctl.d/99-recomp-mmap.conf</code> for low-address console recomps.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Live Community Catalog &amp; Benchmarks</h3>
      <p>Syncs new ports, CLI recompilers, dependencies, and hardware/OS performance scores from <a href="https://github.com/no5tyle/hand-compiled-catalog">hand-compiled-catalog</a> with local offline caching.</p>
    </td>
  </tr>
</table>

---

## Playable Ports & Recompilers

Hand Compiled syncs its catalog from **[no5tyle/hand-compiled-catalog](https://github.com/no5tyle/hand-compiled-catalog)** and ships an offline fallback. Pull requests to add new tools, ports, or dependencies go directly to the catalog repository.

| Category | Highlights |
| :--- | :--- |
| **Playable Game Ports (`Ports`)** | **Switch:** SMM2 Recomp &nbsp;·&nbsp; **N64:** Zelda 64: Recompiled, Banjo: Recompiled, Star Fox 64: Recompiled, Mario Kart 64: Recompiled, Goemon 64: Recompiled, Dinosaur Planet: Recompiled, Perfect Dark, sm64coopdx, Ship of Harkinian, 2Ship2Harkinian, Starship, SpaghettiKart &nbsp;·&nbsp; **PS2:** OpenGOAL &nbsp;·&nbsp; **PS1:** REDRIVER2, Severed Chains, TRX, DevilutionX &nbsp;·&nbsp; **Xbox 360:** Unleashed Recompiled &nbsp;·&nbsp; **Multi:** Sonic Mania, Sonic 3 A.I.R. — [full live list](https://github.com/no5tyle/hand-compiled-catalog#playable-game-ports) |
| **Performance DB (`scores.json`)** | Hardware-aware community ratings (`Platinum`–`Borked`), avg FPS, and TDP synced inside **Ports** and browsable at **[no5tyle.github.io/hand-compiled-catalog](https://no5tyle.github.io/hand-compiled-catalog/)** |
| **CLI Recompilers (`Recompilers`)** | **Switch:** Switch2RECOMP &nbsp;·&nbsp; **PSP:** psprecomp &nbsp;·&nbsp; **PS1:** psxrecomp &nbsp;·&nbsp; **PS2:** PS2Recomp &nbsp;·&nbsp; **PS3:** ps3recomp &nbsp;·&nbsp; **PS4:** PS4Recomp &nbsp;·&nbsp; **N64:** N64Recomp &nbsp;·&nbsp; **GameCube/Wii:** GekkoRecomp &nbsp;·&nbsp; **Xbox 360:** XenonRecomp — [full live list](https://github.com/no5tyle/hand-compiled-catalog#generic-cli-recompilers) |

> [!NOTE]
> Hand Compiled never bundles copyrighted ROMs, BIOS files, encryption keys, firmware, or third-party recompiler binaries. You supply your own legally dumped game files; tools and port binaries are fetched from their official upstream repositories.

---

## User File Folders

On first launch, Hand Compiled scaffolds a default user folder structure at `~/HandCompiled/` (customizable in **Settings → General**, with a **Re-scaffold** button to recreate any missing subdirectories):

| Token | Default Path | Purpose |
| :--- | :--- | :--- |
| `$ROMS` / `$ROM` | `~/HandCompiled/roms/<console>/` | Game ROMs, ISOs, and extracted dumps (`switch/`, `n64/`, `ps1/`, `ps2/`, `ps3/`, `ps4/`, `psp/`, `gamecube/`, `wii/`, `xbox360/`, `multi/`) |
| `$BIOS` | `~/HandCompiled/bios/` | Console BIOS images |
| `$KEYS` | `~/HandCompiled/keys/` | Encryption keys (e.g. `prod.keys`) |
| `$FIRMWARE` | `~/HandCompiled/firmware/` | Console firmware dumps (e.g. `firmware/switch/` for Switch NCAs) |
| `$SAVES` | `~/HandCompiled/saves/` | Shared save data and exports |
| `$MODS` | `~/HandCompiled/mods/` | Texture packs and LayeredFS mods |

When installing a port or configuring a recompiler, file pickers open directly to the matching folder token and auto-detect known filenames (such as `prod.keys` in `$KEYS`), while still letting you navigate to any other directory or external drive.

---

## Quick Start

### Download Portable AppImage

Grab the latest **Linux `.AppImage`** from [GitHub Releases](https://github.com/no5tyle/hand-compiled/releases/latest):

```bash
chmod +x Hand*.AppImage
./Hand*.AppImage
```

> [!TIP]
> On Arch / CachyOS without FUSE 2 installed, either run `sudo pacman -S fuse2` or launch with `APPIMAGE_EXTRACT_AND_RUN=1 ./Hand*.AppImage`.

### Distro Compatibility

| Distribution | Execution Mode | Notes |
| :--- | :--- | :--- |
| **SteamOS / Bazzite / ChimeraOS** | Immutable → Auto **Distrobox** | Provision a build container via `distrobox assemble create --file packaging/distrobox-recomp.ini` |
| **CachyOS / Arch Linux** | Mutable → Native Host | Optional Distrobox delegation available under **Settings → Advanced** |
| **Fedora / Ubuntu / Pop!_OS** | Mutable → Native Host | Full AppImage & native Steam / Flatpak Steam profile detection |

---

## Steam Deck & Handheld Setup

1. Add the `.AppImage` to Steam from Desktop Mode (**Right-click → Add to Steam**).
2. Switch to **Gaming Mode** and launch — Hand Compiled detects Gamescope (`GAMESCOPE_WAYLAND_DISPLAY`) and applies WebKitGTK DMA-BUF mitigations automatically with no manual Launch Options required.
3. Navigate with standard gamepad controls:

| Input | Action |
| :--- | :--- |
| **LB / RB** *(or `Q` / `E`)* | Switch between Library, Ports, Recompilers, Console, Settings |
| **D-Pad / Left Stick** *(or `WASD` / Arrows)* | Navigate games, ports, and tools |
| **A** *(or `Enter`)* | Launch game / Install port / Compile |
| **X** | Inject selected binary + artwork into Steam `shortcuts.vdf` |
| **Start** *(or `F11`)* | Toggle fullscreen |

---

## Manifest Format

Drop any standalone recompilation folder containing a `recomplauncher.json` into `~/.local/share/hand-compiled/recomps/` (or import it from an SD card) for automatic discovery.

<details>
<summary><strong>Example <code>recomplauncher.json</code></strong></summary>

```json
{
  "schema_version": 1,
  "id": "zelda64-recompiled",
  "name": "Zelda 64: Recompiled",
  "game_title": "The Legend of Zelda: Majora's Mask",
  "platform": "N64",
  "version": "1.2.2",
  "mode": "standalone",
  "requires_mmap_min_addr_zero": false,
  "standalone": {
    "binary_path": "./Zelda64Recompiled",
    "working_dir": ".",
    "launch_args": []
  }
}
```

</details>

<details>
<summary><strong>Build from Source (Linux)</strong></summary>

Install Tauri 2 system libraries (`webkit2gtk-4.1`, `gtk3`, `librsvg`, `patchelf`, Node.js 20+, Rust stable):

```bash
git clone https://github.com/no5tyle/hand-compiled.git
cd hand-compiled
npm ci

# Development mode
npm run tauri:dev

# Run Rust unit tests (31 tests)
cd src-tauri && cargo test

# Package portable Linux AppImage
./scripts/build-appimage.sh
```

</details>

---

## Branding

Vector `.svg` sources and ready-to-upload `.png` assets for Discord and documentation live in [`assets/branding/`](assets/branding/):

| Asset | Dimensions | Usage |
| :--- | :--- | :--- |
| [`icon-512.png`](assets/branding/icon-512.png) / [`icon.svg`](assets/branding/icon.svg) | `512×512` | Discord Server Icon, GitHub Avatar, AppImage Icon |
| [`discord-banner-1600x900.png`](assets/branding/discord-banner-1600x900.png) | `1600×900` | Discord Server Banner & Invite Background |
| [`readme-banner-dark.png`](assets/branding/readme-banner-dark.png) / [`readme-banner-light.png`](assets/branding/readme-banner-light.png) | `1280×340` | Adaptive GitHub README Headers |

---

## License

Licensed under the **[MIT License](LICENSE)**. External recompilers and community ports remain subject to their respective upstream licenses.
