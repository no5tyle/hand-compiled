import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  ArtworkFetchResult,
  ArtworkSearchResult,
  ArtworkSource,
  CatalogSyncResult,
  CompiledTargetMetadata,
  DependencyDefinition,
  DependencyPreflightReport,
  ExportedLogResult,
  GamePortRecipe,
  JobFinishedEvent,
  JobLogEvent,
  JobStartedEvent,
  LauncherConfig,
  LogDependencyHint,
  MmapApplyResult,
  MmapStatus,
  RecompManifest,
  ScaffoldedDirectories,
  ScaffoldedEntry,
  ScoresCatalog,
  SteamInjectResult,
  SteamShortcutRequest,
  SteamUserProfile,
  SystemEnvironment,
  ToolInstallStatus,
  UpdateChannelOption,
  UpdateCheckResult,
  UpdateInstallResult,
  UpdateProgressEvent,
} from "../types";

export const isTauriRuntime = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function resolveArtworkUrl(pathOrUrl?: string | null): string | null {
  if (!pathOrUrl) return null;
  if (
    pathOrUrl.startsWith("http://") ||
    pathOrUrl.startsWith("https://") ||
    pathOrUrl.startsWith("data:")
  ) {
    return pathOrUrl;
  }
  if (isTauriRuntime()) {
    return convertFileSrc(pathOrUrl);
  }
  return null;
}

let mockConfig: LauncherConfig = {
  theme: "light",
  show_advanced_settings: false,
  distrobox_container: "recomp-dev",
  force_distrobox: false,
  library_dirs: ["~/.local/share/hand-compiled/recomps"],
  default_output_dir: "~/.local/share/hand-compiled/compiled",
  user_data_root: "~/HandCompiled",
  steam_userdata_dir: null,
  preferred_steam_user_id: "102938475",
  steamgriddb_api_key: null,
  catalog_url:
    "https://raw.githubusercontent.com/no5tyle/hand-compiled-catalog/main/catalog.json",
  big_picture_fullscreen: false,
  check_updates_on_launch: true,
  update_channel: "main",
};

let mockMmapZero = false;

let mockLibrary: RecompManifest[] = [
  // --- CLI Recompilers (Top projects for handheld-targeted consoles) ---
  {
    schema_version: 1,
    id: "switch2recomp",
    name: "Switch2RECOMP",
    game_title: "Nintendo Switch / Switch 2 Static Recompiler",
    platform: "Switch",
    version: "0.4.0",
    description:
      "Translates Nintendo Switch AArch64 ExeFS modules and RomFS assets ahead-of-time into native C/C++ Linux binaries.",
    author: "SwitchRECOMP-Dev",
    repo_url: "https://github.com/SwitchRECOMP-Dev/Switch2RECOMP",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: true,
    tags: ["Switch", "AArch64"],
    artwork_source: {
      provider: "gametdb",
      label: "GameTDB (Nintendo Switch)",
      index_url: "https://www.gametdb.com/switchtdb.txt",
      image_template: "https://art.gametdb.com/switch/cover/{region}/{id}.jpg",
    },
    dependencies: {
      build: ["git", "python3", "python3-pip", "cmake", "ninja", "clang", "lld"],
      runtime: ["python3"],
      tools: ["hactool"],
    },
    recompiler: {
      command: "python3",
      args_template: [
        "switchrecomp.py",
        "{exefs_romfs_dir}",
        "-o",
        "{output_dir}",
        "{extra_args}",
      ],
      working_dir: "~/.local/share/hand-compiled/tools/switch2recomp",
      inputs: [
        {
          key: "exefs_romfs_dir",
          label: "ExeFS / RomFS Directory",
          kind: "directory",
          default_dir: "$ROMS/switch",
          placeholder: "/home/deck/HandCompiled/roms/switch/MyTitle",
          default_value: "",
          required: true,
          help_text: "Folder containing dumped exefs/ and romfs/ subdirectories.",
        },
        {
          key: "output_dir",
          label: "Output Directory",
          kind: "directory",
          placeholder: "~/.local/share/hand-compiled/compiled/switch-title",
          default_value: "~/.local/share/hand-compiled/compiled/switch-title",
          required: true,
          help_text: "Destination folder for generated source and compiled executable.",
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "--jobs 8 --optimize",
          default_value: "",
          required: false,
          help_text: "Optional arguments forwarded to switchrecomp.py.",
        },
      ],
      expected_output_binary: "{output_dir}/game_recomp",
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "psprecomp",
    name: "psprecomp",
    game_title: "PlayStation Portable (Allegrex MIPS) Recompiler",
    platform: "PSP",
    version: "0.2.0",
    description:
      "Statically recompiles PSP Allegrex MIPS PRX/ELF binaries into native C++ linked against a host GU/GE and kernel runtime.",
    author: "sp00nznet",
    repo_url: "https://github.com/sp00nznet/psprecomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: false,
    tags: ["PSP", "MIPS"],
    recompiler: {
      command: "./psprecomp",
      args_template: ["{psp_binary}", "-o", "{output_dir}", "{extra_args}"],
      working_dir: "~/recomp-tools/psprecomp/build",
      inputs: [
        {
          key: "psp_binary",
          label: "PSP EBOOT.BIN / ISO",
          kind: "file",
          placeholder: "/home/deck/Games/PSP/Game/EBOOT.BIN",
          default_value: "",
          required: true,
          help_text: "Decrypted PSP executable (EBOOT.BIN / PRX / ELF) or ISO image.",
        },
        {
          key: "output_dir",
          label: "Output Directory",
          kind: "directory",
          placeholder: "~/.local/share/hand-compiled/compiled/psp-title",
          default_value: "~/.local/share/hand-compiled/compiled/psp-title",
          required: true,
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "--build-native",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: "{output_dir}/psp_recomp",
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "psxrecomp",
    name: "psxrecomp",
    game_title: "PlayStation 1 (MIPS R3000A) Static Recompiler",
    platform: "PS1",
    version: "0.3.0",
    description:
      "RetroPortingToolKit static recompiler translating PS1 MIPS R3000A executables and disc overlays into native C++ applications.",
    author: "RetroPortingToolKit",
    repo_url: "https://github.com/RetroPortingToolKit/psxrecomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: false,
    tags: ["PS1", "MIPS"],
    recompiler: {
      command: "./psxrecomp",
      args_template: ["{psx_image}", "-o", "{output_dir}", "{extra_args}"],
      working_dir: "~/recomp-tools/psxrecomp/build",
      inputs: [
        {
          key: "psx_image",
          label: "PS1 Executable or Disc Image",
          kind: "file",
          placeholder: "/home/deck/Games/PS1/SLUS_000.00",
          default_value: "",
          required: true,
          help_text: "PS-EXE binary or CUE/BIN disc dump.",
        },
        {
          key: "output_dir",
          label: "Output Directory",
          kind: "directory",
          placeholder: "~/.local/share/hand-compiled/compiled/ps1-title",
          default_value: "~/.local/share/hand-compiled/compiled/ps1-title",
          required: true,
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "--overlays",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: "{output_dir}/psx_recomp",
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "ps2recomp",
    name: "PS2Recomp",
    game_title: "PlayStation 2 (Emotion Engine) Static Recompiler",
    platform: "PS2",
    version: "0.4.0",
    description:
      "Parses PlayStation 2 ELF executables, decodes Emotion Engine MIPS R5900 instructions, and emits native C++ source code.",
    author: "ran-j",
    repo_url: "https://github.com/ran-j/PS2Recomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: false,
    tags: ["PS2", "MIPS R5900"],
    recompiler: {
      command: "./ps2recomp",
      args_template: ["{config_toml}", "{extra_args}"],
      working_dir: "~/recomp-tools/PS2Recomp/build",
      inputs: [
        {
          key: "config_toml",
          label: "PS2Recomp Config (TOML)",
          kind: "file",
          placeholder: "/home/deck/Games/PS2/game_recomp.toml",
          default_value: "",
          required: true,
          help_text: "TOML specifying the PS2 ELF binary, output directory, and patches.",
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "--single-file",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: null,
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "ps3recomp",
    name: "ps3recomp",
    game_title: "PlayStation 3 (Cell PPU) Static Recompiler",
    platform: "PS3",
    version: "0.2.0",
    description:
      "PowerPC / Cell Broadband Engine static analysis and recompilation toolkit with native LV2/RSX runtime stubs.",
    author: "sp00nznet",
    repo_url: "https://github.com/sp00nznet/ps3recomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: true,
    tags: ["PS3", "Cell PPU"],
    recompiler: {
      command: "./ps3recomp",
      args_template: ["{eboot_elf}", "-o", "{output_dir}", "{extra_args}"],
      working_dir: "~/recomp-tools/ps3recomp/build",
      inputs: [
        {
          key: "eboot_elf",
          label: "Decrypted EBOOT.ELF",
          kind: "file",
          placeholder: "/home/deck/Games/PS3/USRDIR/EBOOT.ELF",
          default_value: "",
          required: true,
          help_text: "Decrypted PS3 PPU ELF extracted from EBOOT.BIN.",
        },
        {
          key: "output_dir",
          label: "Output Directory",
          kind: "directory",
          placeholder: "~/.local/share/hand-compiled/compiled/ps3-title",
          default_value: "~/.local/share/hand-compiled/compiled/ps3-title",
          required: true,
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "--ppu-only",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: "{output_dir}/ps3_recomp",
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "ps4recomp",
    name: "PS4Recomp",
    game_title: "PlayStation 4 Ahead-of-Time Recompiler",
    platform: "PS4",
    version: "0.1.0",
    description:
      "Experimental AOT recompiler translating PlayStation 4 x86-64 ELF modules into native executables with host runtime shims.",
    author: "wie-project",
    repo_url: "https://github.com/wie-project/PS4Recomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: true,
    tags: ["PS4", "Experimental"],
    recompiler: {
      command: "./ps4recomp",
      args_template: ["{eboot_bin}", "-o", "{output_dir}", "{extra_args}"],
      working_dir: "~/recomp-tools/PS4Recomp/build",
      inputs: [
        {
          key: "eboot_bin",
          label: "PS4 eboot.bin / ELF",
          kind: "file",
          placeholder: "/home/deck/Games/PS4/CUSA00000/eboot.bin",
          default_value: "",
          required: true,
          help_text: "Decrypted PS4 application ELF from a dumped package.",
        },
        {
          key: "output_dir",
          label: "Output Directory",
          kind: "directory",
          placeholder: "~/.local/share/hand-compiled/compiled/ps4-title",
          default_value: "~/.local/share/hand-compiled/compiled/ps4-title",
          required: true,
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "--target linux",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: "{output_dir}/ps4_recomp",
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "n64recomp",
    name: "N64Recomp",
    game_title: "Nintendo 64 (MIPS) Static Recompiler",
    platform: "N64",
    version: "1.1.0",
    description:
      "Statically recompiles Nintendo 64 MIPS ROMs into portable C code for native widescreen, high-framerate Linux builds.",
    author: "N64Recomp",
    repo_url: "https://github.com/N64Recomp/N64Recomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: false,
    tags: ["N64", "MIPS"],
    recompiler: {
      command: "./N64Recomp",
      args_template: ["{recomp_toml}", "{extra_args}"],
      working_dir: "~/recomp-tools/N64Recomp/build",
      inputs: [
        {
          key: "recomp_toml",
          label: "Recompiler Config (TOML)",
          kind: "file",
          placeholder: "/home/deck/recomp-tools/N64Recomp/game.toml",
          default_value: "",
          required: true,
          help_text: "TOML specifying the ROM, ELF symbols, and output C directory.",
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: null,
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "gekko-recomp",
    name: "GekkoRecomp",
    game_title: "GameCube / Wii (PowerPC Gekko) Recompiler",
    platform: "GameCube",
    version: "0.2.0",
    description:
      "Statically translates GameCube and Wii PowerPC .dol executables into native host code with hardware abstraction runtimes.",
    author: "Producdevity",
    repo_url: "https://github.com/Producdevity/gekko-recomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: false,
    tags: ["GameCube", "Wii", "PowerPC"],
    recompiler: {
      command: "./gekko-recomp",
      args_template: ["{dol_or_iso}", "-o", "{output_dir}", "{extra_args}"],
      working_dir: "~/recomp-tools/gekko-recomp/build",
      inputs: [
        {
          key: "dol_or_iso",
          label: "GameCube .DOL or .ISO",
          kind: "file",
          placeholder: "/home/deck/Games/GameCube/main.dol",
          default_value: "",
          required: true,
          help_text: "Extracted PowerPC .dol binary or GameCube disc image.",
        },
        {
          key: "output_dir",
          label: "Output Directory",
          kind: "directory",
          placeholder: "~/.local/share/hand-compiled/compiled/gc-title",
          default_value: "~/.local/share/hand-compiled/compiled/gc-title",
          required: true,
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: "{output_dir}/gekko_recomp",
      env: {},
      prefer_distrobox: true,
    },
  },
  {
    schema_version: 1,
    id: "xenon-recomp-cli",
    name: "XenonRecomp",
    game_title: "Xbox 360 (Xenon PowerPC) Static Recompiler",
    platform: "Xbox 360",
    version: "0.3.0",
    description:
      "Statically recompiles Xbox 360 PowerPC XEX executables into C++ source files (pairs with XenosRecomp for shaders).",
    author: "hedge-dev",
    repo_url: "https://github.com/hedge-dev/XenonRecomp",
    mode: "cli_recompiler",
    requires_mmap_min_addr_zero: true,
    tags: ["Xbox 360", "PowerPC"],
    recompiler: {
      command: "./XenonRecomp",
      args_template: ["{toml_config}", "{ppc_context_header}", "{extra_args}"],
      working_dir: "~/recomp-tools/XenonRecomp/build",
      inputs: [
        {
          key: "toml_config",
          label: "Recompiler TOML Config",
          kind: "file",
          placeholder: "/home/deck/Games/Xbox360/game_recomp.toml",
          default_value: "",
          required: true,
          help_text: "TOML describing the XEX path, output folder, and switch tables.",
        },
        {
          key: "ppc_context_header",
          label: "PPC Context Header",
          kind: "file",
          placeholder: "/home/deck/recomp-tools/XenonRecomp/ppc_context.h",
          default_value: "",
          required: true,
        },
        {
          key: "extra_args",
          label: "Extra CLI Flags",
          kind: "text",
          placeholder: "",
          default_value: "",
          required: false,
        },
      ],
      expected_output_binary: null,
      env: {},
      prefer_distrobox: true,
    },
  },
  // --- Example Standalone Pre-Built Recomps ---
  {
    schema_version: 1,
    id: "zelda64-recomp-sample",
    name: "Zelda 64: Recompiled",
    game_title: "Majora's Mask",
    platform: "N64",
    version: "1.2.1",
    description:
      "Standalone pre-built N64 static recompilation with native widescreen, high framerate, RT64 Vulkan renderer, and full controller support.",
    author: "Zelda64Recomp",
    cover_art:
      "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Legend%20of%20Zelda%2C%20The%20-%20Majora%27s%20Mask%20%28USA%29.png",
    mode: "standalone",
    requires_mmap_min_addr_zero: false,
    tags: ["N64", "Standalone"],
    standalone: {
      binary_path: "~/.local/share/hand-compiled/recomps/Zelda64Recomp/Zelda64Recompiled",
      working_dir: "~/.local/share/hand-compiled/recomps/Zelda64Recomp",
      launch_args: [],
      env: {},
      build_args: [],
    },
  },
  {
    schema_version: 1,
    id: "unleashed-recomp-sample",
    name: "Unleashed Recompiled",
    game_title: "Sonic Unleashed",
    platform: "Xbox 360",
    version: "1.0.3",
    description:
      "Pre-built Xbox 360 static recompilation. Requires vm.mmap_min_addr=0 on Linux to map low console virtual addresses.",
    author: "hedge-dev",
    cover_art:
      "https://raw.githubusercontent.com/xenia-manager/x360db/main/titles/53450812/artwork/boxart.jpg",
    mode: "standalone",
    requires_mmap_min_addr_zero: true,
    tags: ["Xbox 360", "Standalone"],
    standalone: {
      binary_path: "~/.local/share/hand-compiled/recomps/UnleashedRecomp/UnleashedRecomp",
      working_dir: "~/.local/share/hand-compiled/recomps/UnleashedRecomp",
      launch_args: [],
      env: {},
      build_args: [],
    },
  },
  {
    schema_version: 1,
    id: "starfox64-recomp-sample",
    name: "Starship",
    game_title: "Star Fox 64",
    platform: "N64",
    version: "1.0.0",
    description:
      "Native Linux desktop and handheld port loaded from a recomplauncher.json manifest with 60 FPS and analog controller support.",
    author: "HarbourMasters",
    cover_art:
      "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Star%20Fox%2064%20%28USA%29.png",
    mode: "standalone",
    requires_mmap_min_addr_zero: false,
    tags: ["N64", "Standalone"],
    standalone: {
      binary_path: "~/.local/share/hand-compiled/recomps/Starship/Starship.appimage",
      working_dir: "~/.local/share/hand-compiled/recomps/Starship",
      launch_args: [],
      env: {},
      build_args: [],
    },
  },
];

type MockListeners = {
  started: ((ev: JobStartedEvent) => void)[];
  log: ((ev: JobLogEvent) => void)[];
  finished: ((ev: JobFinishedEvent) => void)[];
  libraryUpdated: ((entries: RecompManifest[]) => void)[];
};

const mockListeners: MockListeners = {
  started: [],
  log: [],
  finished: [],
  libraryUpdated: [],
};

const mockInstalledTools = new Set<string>(["switch2recomp"]);

const mockPorts: GamePortRecipe[] = [
  {
    schema_version: 1,
    id: "banjo-recompiled",
    name: "Banjo: Recompiled",
    game_title: "Banjo-Kazooie",
    platform: "N64",
    author: "BanjoRecomp",
    description:
      "Static recompilation of Banjo-Kazooie with RT64 Vulkan rendering, native widescreen, high framerate, and Steam Deck controller support.",
    repo_url: "https://github.com/BanjoRecomp/BanjoRecomp",
    cover_art:
      "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Banjo-Kazooie%20%28USA%29.png",
    requires_mmap_min_addr_zero: false,
    tags: ["N64", "Recomp", "Vulkan"],
    dependencies: {
      build: [],
      runtime: ["vulkan", "sdl2"],
      tools: [],
    },
    required_files: [
      {
        id: "game_rom",
        label: "Banjo-Kazooie US 1.0 ROM (.z64) — Optional (or select in-app)",
        kind: "file",
        default_dir: "$ROMS/n64",
        extensions: ["z64", "n64", "v64"],
        required: false,
        help_text:
          "Supply your legally dumped Banjo-Kazooie ROM here or inside the port's first-run prompt.",
      },
    ],
    install: {
      strategy: "github_release",
      asset_pattern: "Linux-X64\\.tar\\.gz$",
      binary_hint: "BanjoRecompiled",
      build_steps: [],
      launch_args: [],
    },
  },
  {
    schema_version: 1,
    id: "zelda64-recompiled",
    name: "Zelda 64: Recompiled",
    game_title: "The Legend of Zelda: Majora's Mask",
    platform: "N64",
    author: "Zelda64Recomp",
    description:
      "Static recompilation of Majora's Mask using N64Recomp and RT64 with native widescreen, high framerate, dual-analog camera, and mod support.",
    repo_url: "https://github.com/Zelda64Recomp/Zelda64Recomp",
    cover_art:
      "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Legend%20of%20Zelda%2C%20The%20-%20Majora%27s%20Mask%20%28USA%29.png",
    requires_mmap_min_addr_zero: false,
    tags: ["N64", "Recomp", "Vulkan"],
    dependencies: {
      build: [],
      runtime: ["vulkan", "sdl2"],
      tools: [],
    },
    required_files: [
      {
        id: "game_rom",
        label: "Majora's Mask US 1.0 ROM (.z64) — Optional",
        kind: "file",
        default_dir: "$ROMS/n64",
        extensions: ["z64", "n64", "v64"],
        required: false,
        help_text:
          "Select your legally dumped US 1.0 ROM now or via Zelda 64: Recompiled's first-run prompt.",
      },
    ],
    install: {
      strategy: "github_release",
      asset_pattern: "Linux-X64\\.zip$",
      binary_hint: "Zelda64Recompiled",
      build_steps: [],
      launch_args: [],
    },
  },
  {
    schema_version: 1,
    id: "unleashed-recompiled",
    name: "Unleashed Recompiled",
    game_title: "Sonic Unleashed",
    platform: "Xbox 360",
    author: "hedge-dev",
    description:
      "Xbox 360 static recompilation of Sonic Unleashed built with XenonRecomp & XenosRecomp. Distributed officially on Linux as a Flatpak bundle.",
    repo_url: "https://github.com/hedge-dev/UnleashedRecomp",
    cover_art:
      "https://raw.githubusercontent.com/xenia-manager/x360db/main/titles/53450812/artwork/boxart.jpg",
    requires_mmap_min_addr_zero: true,
    tags: ["Xbox 360", "Recomp", "Flatpak"],
    dependencies: {
      build: [],
      runtime: ["flatpak", "vulkan"],
      tools: [],
    },
    required_files: [
      {
        id: "game_dump",
        label: "Xbox 360 Game Dump Directory — Optional",
        kind: "directory",
        default_dir: "$ROMS/xbox360",
        extensions: [],
        required: false,
        help_text: "Unleashed Recompiled includes an interactive first-run setup wizard.",
      },
    ],
    install: {
      strategy: "github_release_flatpak",
      asset_pattern: "Flatpak\\.zip$",
      flatpak_app_id: "io.github.hedge_dev.unleashedrecomp",
      build_steps: [],
      launch_args: [],
    },
  },
  {
    schema_version: 1,
    id: "ship-of-harkinian",
    name: "Ship of Harkinian",
    game_title: "The Legend of Zelda: Ocarina of Time",
    platform: "N64",
    author: "HarbourMasters",
    description:
      "Native Linux AppImage port of Ocarina of Time with widescreen, 60+ FPS, gyro/dual-analog camera, and HD textures.",
    repo_url: "https://github.com/HarbourMasters/Shipwright",
    cover_art:
      "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Legend%20of%20Zelda%2C%20The%20-%20Ocarina%20of%20Time%20%28USA%29.png",
    requires_mmap_min_addr_zero: false,
    tags: ["N64", "Port", "AppImage"],
    dependencies: {
      build: [],
      runtime: ["sdl2", "opengl", "fuse2"],
      tools: [],
    },
    required_files: [
      {
        id: "game_rom",
        label: "Ocarina of Time ROM (.z64) — Optional",
        kind: "file",
        default_dir: "$ROMS/n64",
        extensions: ["z64", "n64", "v64"],
        required: false,
      },
    ],
    install: {
      strategy: "github_release",
      asset_pattern: "\\.appimage$",
      binary_hint: "soh.appimage",
      build_steps: [],
      launch_args: [],
    },
  },
];

export const api = {
  async getConfig(): Promise<LauncherConfig> {
    if (!isTauriRuntime()) return { ...mockConfig };
    return invoke<LauncherConfig>("get_config");
  },

  async updateConfig(newConfig: LauncherConfig): Promise<LauncherConfig> {
    if (!isTauriRuntime()) {
      mockConfig = { ...newConfig };
      return mockConfig;
    }
    return invoke<LauncherConfig>("update_config", { newConfig });
  },

  async getUserDirectories(): Promise<ScaffoldedDirectories> {
    if (!isTauriRuntime()) {
      const root = mockConfig.user_data_root || "~/HandCompiled";
      return {
        root,
        roms: `${root}/roms`,
        bios: `${root}/bios`,
        keys: `${root}/keys`,
        firmware: `${root}/firmware`,
        saves: `${root}/saves`,
        mods: `${root}/mods`,
        logs: `${root}/logs`,
        tokens: {
          $ROMS: `${root}/roms`,
          $ROM: `${root}/roms`,
          $BIOS: `${root}/bios`,
          $KEYS: `${root}/keys`,
          $FIRMWARE: `${root}/firmware`,
          $SAVES: `${root}/saves`,
          $MODS: `${root}/mods`,
        },
      };
    }
    return invoke<ScaffoldedDirectories>("get_user_directories");
  },

  async resolveUserFolderToken(tokenPath: string): Promise<string> {
    if (!isTauriRuntime()) {
      const dirs = await api.getUserDirectories();
      const [tok, ...rest] = tokenPath.split("/");
      const base = dirs.tokens[tok] || dirs.root;
      return rest.length > 0 ? `${base}/${rest.join("/")}` : base;
    }
    return invoke<string>("resolve_user_folder_token", { tokenPath });
  },

  async detectPortRequiredFiles(portId: string): Promise<Record<string, string>> {
    if (!isTauriRuntime()) {
      return {};
    }
    return invoke<Record<string, string>>("detect_port_required_files", { portId });
  },

  async detectSwitchKeys(): Promise<string | null> {
    if (!isTauriRuntime()) {
      return "~/HandCompiled/keys/prod.keys";
    }
    return invoke<string | null>("detect_switch_keys");
  },

  async getSystemEnvironment(): Promise<SystemEnvironment> {
    if (!isTauriRuntime()) {
      return {
        os_family: "linux",
        distro_name: "Bazzite 41",
        distro_id: "bazzite",
        variant_id: "bazzite-deck",
        hardware_profile: "Steam Deck OLED",
        is_immutable: true,
        immutable_reasons: [
          "Detected /run/ostree-booted (rpm-ostree / bootc immutable image)",
          "os-release ID matches immutable distro 'bazzite'",
        ],
        has_distrobox: true,
        distrobox_containers: [
          {
            id: "a1b2c3d4e5f6",
            name: "recomp-dev",
            status: "Up 2 hours",
            image: "ghcr.io/ublue-os/arch-distrobox:latest",
          },
          {
            id: "998877665544",
            name: "ubuntu-clang",
            status: "Exited (0) 2 days ago",
            image: "docker.io/library/ubuntu:24.04",
          },
        ],
        configured_container: mockConfig.distrobox_container,
        is_steam_gaming_mode: false,
      };
    }
    return invoke<SystemEnvironment>("get_system_environment");
  },

  async getLibrary(): Promise<RecompManifest[]> {
    if (!isTauriRuntime()) return [...mockLibrary];
    return invoke<RecompManifest[]>("get_library");
  },

  async syncRecompilerCatalog(): Promise<CatalogSyncResult> {
    if (!isTauriRuntime()) {
      return {
        source_url: mockConfig.catalog_url,
        recompiler_count: mockLibrary.filter((m) => m.mode === "cli_recompiler")
          .length,
        port_count: mockPorts.length,
        updated_library: [...mockLibrary],
        updated_ports: [...mockPorts],
        updated_scores: await api.getPortScores(),
      };
    }
    return invoke<CatalogSyncResult>("sync_recompiler_catalog");
  },

  async getGamePorts(): Promise<GamePortRecipe[]> {
    if (!isTauriRuntime()) return [...mockPorts];
    return invoke<GamePortRecipe[]>("get_game_ports");
  },

  async getPortScores(): Promise<ScoresCatalog> {
    if (!isTauriRuntime()) {
      return {
        scores_version: 1,
        portal_url: "https://no5tyle.github.io/hand-compiled-catalog/",
        ports: {},
      };
    }
    return invoke<ScoresCatalog>("get_port_scores");
  },

  async getDependencyRegistry(): Promise<Record<string, DependencyDefinition>> {
    if (!isTauriRuntime()) {
      return {};
    }
    return invoke<Record<string, DependencyDefinition>>("get_dependency_registry");
  },

  async checkEntryDependencies(
    targetKind: "port" | "recompiler",
    entryId: string
  ): Promise<DependencyPreflightReport> {
    if (!isTauriRuntime()) {
      return {
        distro_family: "fedora",
        distro_pretty: "Bazzite 41 (Preview)",
        via_distrobox: targetKind === "recompiler",
        container: targetKind === "recompiler" ? mockConfig.distrobox_container : null,
        all_satisfied: true,
        missing_packages: [],
        missing_tools: [],
        install_command: null,
        items: [],
      };
    }
    return invoke<DependencyPreflightReport>("check_entry_dependencies", {
      targetKind,
      entryId,
    });
  },

  async diagnoseBuildLogs(lines: string[]): Promise<LogDependencyHint[]> {
    if (!isTauriRuntime()) {
      return [];
    }
    return invoke<LogDependencyHint[]>("diagnose_build_logs", { lines });
  },

  async exportJobLog(request: {
    manifest_id: string;
    title: string;
    command_preview: string;
    via_distrobox: boolean;
    container?: string | null;
    exit_code?: number | null;
    duration_ms?: number | null;
    lines: string[];
  }): Promise<ExportedLogResult> {
    if (!isTauriRuntime()) {
      return {
        file_path: `${mockConfig.user_data_root || "~/HandCompiled"}/logs/${request.manifest_id}-preview.log`,
        line_count: request.lines.length,
      };
    }
    return invoke<ExportedLogResult>("export_job_log", { request });
  },

  async updateInstalledRecomp(manifestId: string): Promise<string> {
    if (!isTauriRuntime()) {
      const game = mockLibrary.find((m) => m.id === manifestId);
      const jobId = `update-${Date.now()}`;
      mockListeners.started.forEach((cb) =>
        cb({
          job_id: jobId,
          manifest_id: manifestId,
          title: `Update: ${game?.name ?? manifestId}`,
          command_preview: `in-place update -> ${game?.standalone?.binary_path ?? "binary"}`,
          via_distrobox: false,
          container: null,
          started_at: new Date().toISOString(),
        })
      );
      setTimeout(() => {
        mockListeners.log.forEach((cb) =>
          cb({
            job_id: jobId,
            stream: "stdout",
            line: `Replaced binary in place for ${game?.name ?? manifestId} (web preview).`,
            timestamp: new Date().toISOString(),
          })
        );
        mockListeners.finished.forEach((cb) =>
          cb({
            job_id: jobId,
            manifest_id: manifestId,
            exit_code: 0,
            success: true,
            cancelled: false,
            duration_ms: 480,
            output_binary: game?.standalone?.binary_path ?? null,
            registered_manifest: game ?? null,
          })
        );
      }, 450);
      return jobId;
    }
    return invoke<string>("update_recomp_entry", { manifestId });
  },

  async installPortRecipe(
    portId: string,
    userAssetPath?: string | null,
    userFiles?: Record<string, string>,
    moveFiles?: boolean
  ): Promise<string> {
    if (!isTauriRuntime()) {
      const recipe = mockPorts.find((p) => p.id === portId);
      const jobId = `port-${Date.now()}`;
      mockListeners.started.forEach((cb) =>
        cb({
          job_id: jobId,
          manifest_id: portId,
          title: `Install Port: ${recipe?.name ?? portId}`,
          command_preview: `${recipe?.repo_url ?? ""} (github_release)`,
          via_distrobox: false,
          container: null,
          started_at: new Date().toISOString(),
        })
      );
      setTimeout(() => {
        mockListeners.log.forEach((cb) =>
          cb({
            job_id: jobId,
            stream: "stdout",
            line: `Downloaded latest Linux release for ${recipe?.name ?? portId} (web preview).`,
            timestamp: new Date().toISOString(),
          })
        );
        mockListeners.finished.forEach((cb) =>
          cb({
            job_id: jobId,
            manifest_id: portId,
            exit_code: 0,
            success: true,
            cancelled: false,
            duration_ms: 900,
            output_binary: `~/.local/share/hand-compiled/recomps/${portId}/${recipe?.install.binary_hint ?? portId}`,
            registered_manifest: null,
          })
        );
      }, 450);
      return jobId;
    }
    return invoke<string>("install_port_recipe", {
      portId,
      userAssetPath: userAssetPath ?? null,
      userFiles: userFiles ?? {},
      moveFiles: Boolean(moveFiles),
    });
  },

  async getToolStatuses(): Promise<Record<string, ToolInstallStatus>> {
    if (!isTauriRuntime()) {
      const map: Record<string, ToolInstallStatus> = {};
      for (const m of mockLibrary) {
        if (m.mode === "cli_recompiler") {
          const installed = mockInstalledTools.has(m.id);
          map[m.id] = {
            manifest_id: m.id,
            installed,
            install_dir: `~/.local/share/hand-compiled/tools/${m.id}`,
            binary_path: installed
              ? `~/.local/share/hand-compiled/tools/${m.id}/${m.recompiler?.command ?? m.id}`
              : null,
            git_revision: installed ? "a4f9c21" : null,
            repo_url: m.repo_url ?? null,
          };
        }
      }
      return map;
    }
    return invoke<Record<string, ToolInstallStatus>>("get_tool_statuses");
  },

  async installRecompilerTool(manifestId: string): Promise<string> {
    if (!isTauriRuntime()) {
      const jobId = `install-${Date.now()}`;
      const manifest = mockLibrary.find((m) => m.id === manifestId);
      const repo = manifest?.repo_url ?? "https://github.com/example/recomp";
      const cmdPreview = `distrobox enter --no-tty ${mockConfig.distrobox_container} -- sh -c 'git clone ${repo} ...'`;
      mockListeners.started.forEach((cb) =>
        cb({
          job_id: jobId,
          manifest_id: manifestId,
          title: `Install / Update: ${manifest?.name ?? manifestId}`,
          command_preview: cmdPreview,
          via_distrobox: true,
          container: mockConfig.distrobox_container,
          started_at: new Date().toISOString(),
        })
      );
      const steps: Array<["system" | "stdout", string]> = [
        ["system", `Delegating installation to Distrobox container '${mockConfig.distrobox_container}'`],
        ["stdout", `==> Cloning ${repo}...`],
        ["stdout", "==> Building native tool with CMake + Ninja..."],
        ["stdout", `==> ${manifest?.name ?? manifestId} ready.`],
      ];
      steps.forEach(([stream, line], idx) => {
        setTimeout(() => {
          mockListeners.log.forEach((cb) =>
            cb({ job_id: jobId, stream, line, timestamp: new Date().toISOString() })
          );
          if (idx === steps.length - 1) {
            mockInstalledTools.add(manifestId);
            mockListeners.finished.forEach((cb) =>
              cb({
                job_id: jobId,
                manifest_id: manifestId,
                exit_code: 0,
                success: true,
                cancelled: false,
                duration_ms: 1600,
                output_binary: null,
                registered_manifest: null,
              })
            );
          }
        }, (idx + 1) * 320);
      });
      return jobId;
    }
    return invoke<string>("install_recompiler_tool", { manifestId });
  },

  async fetchGameArtwork(
    manifestId: string,
    searchTitle?: string,
    alsoInjectSteamGrid = true
  ): Promise<ArtworkFetchResult> {
    if (!isTauriRuntime()) {
      if (!mockConfig.steamgriddb_api_key?.trim()) {
        throw new Error(
          "SteamGridDB API key is not configured. Add a free API key in Settings -> Steam."
        );
      }
      const game = mockLibrary.find((m) => m.id === manifestId);
      return {
        game_name: searchTitle || game?.game_title || game?.name || manifestId,
        steamgriddb_id: 5255410,
        local_cover_path: `~/.local/share/hand-compiled/artwork/${manifestId}/cover.png`,
        local_hero_path: `~/.local/share/hand-compiled/artwork/${manifestId}/hero.png`,
        local_logo_path: `~/.local/share/hand-compiled/artwork/${manifestId}/logo.png`,
        local_icon_path: `~/.local/share/hand-compiled/artwork/${manifestId}/icon.png`,
        steam_grid_files_written: alsoInjectSteamGrid
          ? [
              "/home/deck/.local/share/Steam/userdata/102938475/config/grid/2847192011p.png",
              "/home/deck/.local/share/Steam/userdata/102938475/config/grid/2847192011_hero.png",
            ]
          : [],
      };
    }
    return invoke<ArtworkFetchResult>("fetch_game_artwork", {
      manifestId,
      searchTitle: searchTitle ?? null,
      alsoInjectSteamGrid,
    });
  },

  async importManifestFile(path: string): Promise<RecompManifest[]> {
    if (!isTauriRuntime()) return [...mockLibrary];
    return invoke<RecompManifest[]>("import_manifest_file", { path });
  },

  async saveManifestEntry(manifest: RecompManifest): Promise<RecompManifest[]> {
    if (!isTauriRuntime()) {
      const idx = mockLibrary.findIndex((m) => m.id === manifest.id);
      if (idx >= 0) mockLibrary[idx] = manifest;
      else mockLibrary = [...mockLibrary, manifest];
      return [...mockLibrary];
    }
    return invoke<RecompManifest[]>("save_manifest_entry", { manifest });
  },

  async removeManifestEntry(id: string): Promise<RecompManifest[]> {
    if (!isTauriRuntime()) {
      mockLibrary = mockLibrary.filter((m) => m.id !== id);
      return [...mockLibrary];
    }
    return invoke<RecompManifest[]>("remove_manifest_entry", { id });
  },

  async runRecompiler(
    manifestId: string,
    inputs: Record<string, string>,
    targetGame?: CompiledTargetMetadata | null
  ): Promise<string> {
    if (!isTauriRuntime()) {
      const jobId = `job-${Date.now()}`;
      const manifest = mockLibrary.find((m) => m.id === manifestId);
      const outDir = inputs.output_dir || "~/.local/share/hand-compiled/compiled/out";
      const dumpDir = inputs.exefs_romfs_dir || "/home/deck/Games/Switch/SampleTitle";
      const cmdPreview = `distrobox enter --no-tty ${mockConfig.distrobox_container} -- python3 switchrecomp.py ${dumpDir} -o ${outDir}`;
      mockListeners.started.forEach((cb) =>
        cb({
          job_id: jobId,
          manifest_id: manifestId,
          title: `Compile: ${manifest?.name ?? manifestId}`,
          command_preview: cmdPreview,
          via_distrobox: true,
          container: mockConfig.distrobox_container,
          started_at: new Date().toISOString(),
        })
      );
      const demoLines: Array<["system" | "stdout" | "stderr", string]> = [
        ["system", `Delegating compilation to Distrobox container '${mockConfig.distrobox_container}'`],
        ["system", `$ ${cmdPreview}`],
        ["stdout", "[Switch2RECOMP] Parsing NSO headers from exefs/main..."],
        ["stdout", "[Switch2RECOMP] Lifting 14,820 AArch64 functions to C++ IR..."],
        ["stdout", "[Switch2RECOMP] Compiling with clang++ -O3 -march=native..."],
        ["stdout", `[Switch2RECOMP] Linked binary -> ${outDir}/game_recomp`],
      ];
      demoLines.forEach(([stream, line], idx) => {
        setTimeout(() => {
          mockListeners.log.forEach((cb) =>
            cb({ job_id: jobId, stream, line, timestamp: new Date().toISOString() })
          );
          if (idx === demoLines.length - 1) {
            const autoRegistered: RecompManifest = {
              schema_version: 1,
              id: `compiled-${manifestId}-${Date.now()}`,
              name: targetGame?.game_name?.trim() || "Switch Title",
              game_title:
                targetGame?.game_name?.trim() ||
                `Compiled with ${manifest?.name ?? manifestId}`,
              platform: manifest?.platform ?? "Switch",
              version: "1.0.0",
              description: `Automatically registered static recompilation built using ${manifest?.name ?? manifestId}.`,
              author: manifest?.name ?? null,
              cover_art: targetGame?.cover_art ?? null,
              hero_art: targetGame?.hero_art ?? null,
              logo_art: targetGame?.logo_art ?? null,
              icon: targetGame?.icon ?? null,
              mode: "standalone",
              requires_mmap_min_addr_zero: Boolean(manifest?.requires_mmap_min_addr_zero),
              tags: [manifest?.platform ?? "Switch", "Recomp"],
              standalone: {
                binary_path: `${outDir}/game_recomp`,
                working_dir: outDir,
                launch_args: [],
                env: {},
                build_args: [],
              },
              manifest_path: `${outDir}/recomplauncher.json`,
            };
            mockLibrary = [...mockLibrary, autoRegistered];
            mockListeners.libraryUpdated.forEach((cb) => cb([...mockLibrary]));
            mockListeners.finished.forEach((cb) =>
              cb({
                job_id: jobId,
                manifest_id: manifestId,
                exit_code: 0,
                success: true,
                cancelled: false,
                duration_ms: 2450,
                output_binary: `${outDir}/game_recomp`,
                registered_manifest: autoRegistered,
              })
            );
          }
        }, (idx + 1) * 350);
      });
      return jobId;
    }
    return invoke<string>("run_recompiler", {
      manifestId,
      inputs,
      targetGame: targetGame ?? null,
    });
  },

  async launchStandalone(
    manifestId: string,
    extraArgs?: string[]
  ): Promise<string> {
    if (!isTauriRuntime()) {
      const jobId = `launch-${Date.now()}`;
      const manifest = mockLibrary.find((m) => m.id === manifestId);
      mockListeners.started.forEach((cb) =>
        cb({
          job_id: jobId,
          manifest_id: manifestId,
          title: `Launch: ${manifest?.name ?? manifestId}`,
          command_preview: manifest?.standalone?.binary_path ?? "./game",
          via_distrobox: false,
          container: null,
          started_at: new Date().toISOString(),
        })
      );
      setTimeout(() => {
        mockListeners.log.forEach((cb) =>
          cb({
            job_id: jobId,
            stream: "stdout",
            line: `Launched ${manifest?.name} (web preview mode).`,
            timestamp: new Date().toISOString(),
          })
        );
        mockListeners.finished.forEach((cb) =>
          cb({
            job_id: jobId,
            manifest_id: manifestId,
            exit_code: 0,
            success: true,
            cancelled: false,
            duration_ms: 420,
            output_binary: manifest?.standalone?.binary_path ?? null,
          })
        );
      }, 350);
      return jobId;
    }
    return invoke<string>("launch_standalone", { manifestId, extraArgs });
  },

  async cancelJob(jobId: string): Promise<boolean> {
    if (!isTauriRuntime()) return true;
    return invoke<boolean>("cancel_job", { jobId });
  },

  async getMmapStatus(): Promise<MmapStatus> {
    if (!isTauriRuntime()) {
      return {
        current_value: mockMmapZero ? 0 : 65536,
        is_zero: mockMmapZero,
        persisted: mockMmapZero,
        sysctl_file: "/etc/sysctl.d/99-recomp-mmap.conf",
        recommended_command:
          "printf 'vm.mmap_min_addr = 0\\n' | sudo tee /etc/sysctl.d/99-recomp-mmap.conf && sudo sysctl --system && sudo sysctl -w vm.mmap_min_addr=0",
        pkexec_available: true,
        status_message: mockMmapZero
          ? "Low-address memory mapping is enabled (0) and persisted across reboots."
          : "Currently set to 65536. Some Switch, PS3, PS4, and Xbox 360 recomps require 0.",
      };
    }
    return invoke<MmapStatus>("get_mmap_status");
  },

  async fixMmapMinAddr(): Promise<MmapApplyResult> {
    if (!isTauriRuntime()) {
      mockMmapZero = true;
      const updated = await api.getMmapStatus();
      return {
        success: true,
        stdout: "vm.mmap_min_addr = 0\n",
        stderr: "",
        updated_status: updated,
      };
    }
    return invoke<MmapApplyResult>("fix_mmap_min_addr");
  },

  async getSteamProfiles(): Promise<SteamUserProfile[]> {
    if (!isTauriRuntime()) {
      return [
        {
          user_id: "102938475",
          shortcuts_vdf_path:
            "/home/deck/.local/share/Steam/userdata/102938475/config/shortcuts.vdf",
          shortcuts_exists: true,
          steam_root: "/home/deck/.local/share/Steam/userdata",
        },
      ];
    }
    return invoke<SteamUserProfile[]>("get_steam_profiles");
  },

  async listScaffoldedEntries(
    defaultDir: string,
    kind: "file" | "directory" | "any",
    extensions?: string[]
  ): Promise<ScaffoldedEntry[]> {
    if (!isTauriRuntime()) {
      return [];
    }
    return invoke<ScaffoldedEntry[]>("list_scaffolded_entries_cmd", {
      defaultDir,
      kind,
      extensions: extensions ?? [],
    });
  },

  async getSelfAppPath(): Promise<string> {
    if (!isTauriRuntime()) {
      return "/opt/Hand-Compiled.AppImage";
    }
    return invoke<string>("get_self_app_path");
  },

  async injectSteamShortcut(
    request: SteamShortcutRequest
  ): Promise<SteamInjectResult> {
    if (!isTauriRuntime()) {
      return {
        steam_user_id: request.steam_user_id || "102938475",
        shortcuts_vdf_path:
          "/home/deck/.local/share/Steam/userdata/102938475/config/shortcuts.vdf",
        backup_path:
          "/home/deck/.local/share/Steam/userdata/102938475/config/shortcuts.vdf.bak",
        app_id: 2847192011,
        updated_existing: false,
        total_shortcuts: 4,
        grid_artwork_written: request.cover_art_path
          ? ["/home/deck/.local/share/Steam/userdata/102938475/config/grid/2847192011p.png"]
          : [],
      };
    }
    return invoke<SteamInjectResult>("inject_steam_shortcut", { request });
  },

  async searchRecompilerArtwork(
    source: ArtworkSource,
    query: string,
    limit = 18
  ): Promise<ArtworkSearchResult[]> {
    if (!isTauriRuntime()) {
      const q = query.trim();
      if (q.length < 2) return [];
      return [
        {
          id: "mock-1",
          title: q,
          subtitle: "USA",
          cover_url:
            "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/Banjo-Kazooie%20%28USA%29.png",
          source_label: source.label,
        },
      ];
    }
    return invoke<ArtworkSearchResult[]>("search_recompiler_artwork", {
      source,
      query,
      limit,
    });
  },

  async getAppVersion(): Promise<string> {
    if (!isTauriRuntime()) {
      return "v0.1.0";
    }
    return invoke<string>("get_app_version");
  },

  async listAppUpdateChannels(): Promise<UpdateChannelOption[]> {
    if (!isTauriRuntime()) {
      return [
        {
          id: "main",
          label: "main — Stable (v0.1.32)",
          tag_name: "v0.1.32",
          is_prerelease: false,
          commit_sha: "2735d39",
          published_at: new Date().toISOString(),
        },
      ];
    }
    return invoke<UpdateChannelOption[]>("list_app_update_channels");
  },

  async checkAppUpdate(channel?: string | null): Promise<UpdateCheckResult> {
    if (!isTauriRuntime()) {
      const ch = channel?.trim() || mockConfig.update_channel || "main";
      return {
        current_version: "v0.1.0",
        current_branch: "main",
        current_commit: null,
        channel: ch,
        latest_version: ch === "main" ? "v0.1.0" : `${ch}@abc1234`,
        target_commit: null,
        is_prerelease: ch !== "main",
        update_available: ch !== "main",
        release_name: ch === "main" ? "Hand Compiled v0.1.0" : `Branch: ${ch}`,
        release_notes: "",
        release_url: "https://github.com/no5tyle/hand-compiled/releases/latest",
        published_at: new Date().toISOString(),
        asset_name: "Hand-Compiled-v0.1.0-amd64.AppImage",
        asset_url: null,
        asset_size: null,
        checksums_url: null,
        can_self_update: false,
        appimage_path: null,
      };
    }
    return invoke<UpdateCheckResult>("check_app_update", {
      channel: channel ?? null,
    });
  },

  async installAppUpdate(info: UpdateCheckResult): Promise<UpdateInstallResult> {
    if (!isTauriRuntime()) {
      throw new Error("Self-update is only available when running from the Linux AppImage.");
    }
    return invoke<UpdateInstallResult>("install_app_update", { info });
  },

  async relaunchApp(): Promise<void> {
    if (!isTauriRuntime()) {
      window.location.reload();
      return;
    }
    return invoke<void>("relaunch_app");
  },

  async subscribeUpdateProgress(
    onProgress: (ev: UpdateProgressEvent) => void
  ): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => {};
    }
    const unlisten = await listen<UpdateProgressEvent>("updater:progress", (e) =>
      onProgress(e.payload)
    );
    return () => unlisten();
  },

  async pickPath(options: {
    directory?: boolean;
    title?: string;
    defaultPath?: string | null;
    filters?: Array<{ name: string; extensions: string[] }>;
  }): Promise<string | null> {
    if (!isTauriRuntime()) {
      return (
        window.prompt(
          options.title || "Enter path:",
          options.defaultPath || ""
        ) || null
      );
    }
    const result = await open({
      directory: options.directory ?? false,
      multiple: false,
      title: options.title,
      defaultPath: options.defaultPath || undefined,
      filters: options.filters,
    });
    if (typeof result === "string") return result;
    return null;
  },

  async toggleFullscreen(): Promise<boolean> {
    if (!isTauriRuntime()) {
      if (!document.fullscreenElement) {
        await document.documentElement.requestFullscreen().catch(() => {});
        return true;
      } else {
        await document.exitFullscreen().catch(() => {});
        return false;
      }
    }
    const win = getCurrentWindow();
    const current = await win.isFullscreen();
    await win.setFullscreen(!current);
    return !current;
  },

  async subscribeJobEvents(handlers: {
    onStarted: (ev: JobStartedEvent) => void;
    onLog: (ev: JobLogEvent) => void;
    onFinished: (ev: JobFinishedEvent) => void;
    onLibraryUpdated?: (entries: RecompManifest[]) => void;
  }): Promise<() => void> {
    if (!isTauriRuntime()) {
      mockListeners.started.push(handlers.onStarted);
      mockListeners.log.push(handlers.onLog);
      mockListeners.finished.push(handlers.onFinished);
      if (handlers.onLibraryUpdated) {
        mockListeners.libraryUpdated.push(handlers.onLibraryUpdated);
      }
      return () => {
        mockListeners.started = mockListeners.started.filter(
          (cb) => cb !== handlers.onStarted
        );
        mockListeners.log = mockListeners.log.filter((cb) => cb !== handlers.onLog);
        mockListeners.finished = mockListeners.finished.filter(
          (cb) => cb !== handlers.onFinished
        );
        if (handlers.onLibraryUpdated) {
          mockListeners.libraryUpdated = mockListeners.libraryUpdated.filter(
            (cb) => cb !== handlers.onLibraryUpdated
          );
        }
      };
    }

    const unlisteners: UnlistenFn[] = [];
    unlisteners.push(
      await listen<JobStartedEvent>("recomp:job-started", (e) =>
        handlers.onStarted(e.payload)
      )
    );
    unlisteners.push(
      await listen<JobLogEvent>("recomp:log", (e) => handlers.onLog(e.payload))
    );
    unlisteners.push(
      await listen<JobFinishedEvent>("recomp:job-finished", (e) =>
        handlers.onFinished(e.payload)
      )
    );
    if (handlers.onLibraryUpdated) {
      const cb = handlers.onLibraryUpdated;
      unlisteners.push(
        await listen<RecompManifest[]>("recomp:library-updated", (e) =>
          cb(e.payload)
        )
      );
    }

    return () => {
      unlisteners.forEach((u) => u());
    };
  },
};
