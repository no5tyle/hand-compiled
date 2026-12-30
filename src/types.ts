export type RecompMode = "standalone" | "cli_recompiler";
export type InputFieldKind = "directory" | "file" | "text";
export type ThemePreference = "system" | "light" | "dark";
export type ToolInstallMethod =
  | "git_python"
  | "git_cmake"
  | "git_cargo"
  | "git_clone_only";

export interface ToolInstallSpec {
  method: ToolInstallMethod;
  install_dir: string;
  check_binary: string;
  post_install_commands: string[];
}

export interface ToolInstallStatus {
  manifest_id: string;
  installed: boolean;
  install_dir: string;
  binary_path?: string | null;
  git_revision?: string | null;
  repo_url?: string | null;
}

export interface RecompilerInputField {
  key: string;
  label: string;
  kind: InputFieldKind;
  default_dir?: string | null;
  placeholder: string;
  default_value: string;
  required: boolean;
  help_text?: string | null;
}

export interface StandaloneConfig {
  binary_path: string;
  working_dir?: string | null;
  launch_args: string[];
  env: Record<string, string>;
  build_command?: string | null;
  build_args: string[];
}

export type RecompUpdateStrategy =
  | "github_release"
  | "github_release_flatpak"
  | "build_recipe"
  | "recompiler_command";

export interface RecompUpdateSpec {
  strategy: RecompUpdateStrategy;
  repo_url?: string | null;
  asset_pattern?: string | null;
  binary_hint?: string | null;
  flatpak_app_id?: string | null;
  build_steps?: string[];
  command?: string | null;
  args_template?: string[];
  working_dir?: string | null;
  replace_in_place?: boolean;
  preserve_files?: string[];
}

export interface CliRecompilerConfig {
  command: string;
  args_template: string[];
  working_dir?: string | null;
  inputs: RecompilerInputField[];
  expected_output_binary?: string | null;
  env: Record<string, string>;
  prefer_distrobox: boolean;
  install?: ToolInstallSpec | null;
  update?: RecompUpdateSpec | null;
}

export interface DistroPackages {
  fedora: string[];
  arch: string[];
  debian: string[];
}

export interface SystemDataRequirement {
  id: string;
  source: string;
  title_id?: string | null;
  output_file?: string | null;
  extractor?: string | null;
  required: boolean;
}

export interface EntryDependencies {
  build: string[];
  runtime: string[];
  tools: string[];
  min_container_base?: Record<string, string>;
  system_data?: SystemDataRequirement[];
}

export interface DependencyDefinition {
  label: string;
  kind: "system_package" | "source_tool";
  packages?: DistroPackages | null;
  min_container_base?: Record<string, string>;
  diagnostic_patterns?: string[];
}

export interface DependencyPreflightItem {
  id: string;
  spec: string;
  label: string;
  kind: "system_package" | "source_tool";
  scope: "build" | "runtime" | "tool" | string;
  satisfied: boolean;
  detail: string;
  packages_for_distro: string[];
}

export interface DependencyPreflightReport {
  distro_family: "fedora" | "arch" | "debian" | "unknown";
  distro_pretty: string;
  via_distrobox: boolean;
  container?: string | null;
  all_satisfied: boolean;
  missing_packages: string[];
  missing_tools: string[];
  install_command?: string | null;
  items: DependencyPreflightItem[];
}

export interface LogDependencyHint {
  dep_id: string;
  label: string;
  matched_pattern: string;
  packages_hint?: DistroPackages | null;
}

export type ArtworkSourceProvider =
  | "libretro_thumbnails"
  | "gametdb"
  | "x360db"
  | "ps_store"
  | "titledb"
  | "steamgriddb";

export interface ArtworkSource {
  provider: ArtworkSourceProvider;
  label: string;
  index_url?: string | null;
  base_url?: string | null;
  image_template?: string | null;
  search_url?: string | null;
}

export interface ArtworkSearchResult {
  id: string;
  title: string;
  subtitle?: string | null;
  cover_url: string;
  wide_url?: string | null;
  hero_url?: string | null;
  logo_url?: string | null;
  icon_url?: string | null;
  source_label: string;
}

export interface CompiledTargetMetadata {
  game_name?: string | null;
  cover_art?: string | null;
  wide_art?: string | null;
  hero_art?: string | null;
  logo_art?: string | null;
  icon?: string | null;
}

export interface RecompManifest {
  schema_version: number;
  id: string;
  name: string;
  game_title?: string | null;
  platform: string;
  version: string;
  description: string;
  author?: string | null;
  repo_url?: string | null;
  cover_art?: string | null;
  hero_art?: string | null;
  logo_art?: string | null;
  icon?: string | null;
  mode: RecompMode;
  requires_mmap_min_addr_zero: boolean;
  tags: string[];
  artwork_source?: ArtworkSource | null;
  update?: RecompUpdateSpec | null;
  dependencies?: EntryDependencies;
  standalone?: StandaloneConfig | null;
  recompiler?: CliRecompilerConfig | null;
  manifest_path?: string | null;
}

export interface ScaffoldedEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size_bytes: number;
}

export interface ScaffoldedDirectories {
  root: string;
  roms: string;
  bios: string;
  keys: string;
  firmware: string;
  saves: string;
  mods: string;
  logs: string;
  tokens: Record<string, string>;
}

export interface ExportedLogResult {
  file_path: string;
  line_count: number;
}

export interface LauncherConfig {
  theme: ThemePreference;
  show_advanced_settings: boolean;
  distrobox_container: string;
  force_distrobox: boolean;
  library_dirs: string[];
  default_output_dir: string;
  user_data_root: string;
  steam_userdata_dir?: string | null;
  preferred_steam_user_id?: string | null;
  preferred_steam_user_ids?: string[];
  steamgriddb_api_key?: string | null;
  catalog_url: string;
  big_picture_fullscreen: boolean;
  check_updates_on_launch: boolean;
  update_channel: string;
}

export interface UpdateChannelOption {
  id: string;
  label: string;
  tag_name: string;
  is_prerelease: boolean;
  commit_sha?: string | null;
  published_at?: string | null;
}

export interface UpdateCheckResult {
  current_version: string;
  current_branch?: string;
  current_commit?: string | null;
  channel?: string;
  latest_version: string;
  target_commit?: string | null;
  is_prerelease?: boolean;
  update_available: boolean;
  release_name: string;
  release_notes: string;
  release_url: string;
  published_at?: string | null;
  asset_name?: string | null;
  asset_url?: string | null;
  asset_size?: number | null;
  checksums_url?: string | null;
  can_self_update: boolean;
  appimage_path?: string | null;
}

export interface UpdateProgressEvent {
  stage: "downloading" | "verifying" | "installing" | "ready" | "error" | string;
  downloaded_bytes: number;
  total_bytes?: number | null;
  percent?: number | null;
  message: string;
}

export interface UpdateInstallResult {
  installed_version: string;
  appimage_path: string;
  sha256: string;
  checksum_verified: boolean;
}

export interface DistroboxContainer {
  id: string;
  name: string;
  status: string;
  image: string;
}

export interface SystemEnvironment {
  os_family: string;
  distro_name: string;
  distro_id: string;
  variant_id?: string | null;
  hardware_profile: string;
  is_immutable: boolean;
  immutable_reasons: string[];
  has_distrobox: boolean;
  distrobox_containers: DistroboxContainer[];
  configured_container: string;
  is_steam_gaming_mode: boolean;
}

export interface MmapStatus {
  current_value: number | null;
  is_zero: boolean;
  persisted: boolean;
  sysctl_file: string;
  recommended_command: string;
  pkexec_available: boolean;
  status_message: string;
}

export interface MmapApplyResult {
  success: boolean;
  stdout: string;
  stderr: string;
  updated_status: MmapStatus;
}

export interface SteamUserProfile {
  user_id: string;
  persona_name?: string | null;
  account_name?: string | null;
  shortcuts_vdf_path: string;
  shortcuts_exists: boolean;
  steam_root: string;
}

export interface SteamShortcutRequest {
  app_name: string;
  exe_path: string;
  start_dir?: string | null;
  icon_path?: string | null;
  cover_art_path?: string | null;
  wide_art_path?: string | null;
  hero_art_path?: string | null;
  logo_art_path?: string | null;
  launch_options?: string | null;
  tags: string[];
  steam_user_id?: string | null;
}

export interface SteamInjectResult {
  steam_user_id: string;
  shortcuts_vdf_path: string;
  backup_path?: string | null;
  app_id: number;
  updated_existing: boolean;
  total_shortcuts: number;
  grid_artwork_written: string[];
}

export interface ArtworkFetchResult {
  game_name: string;
  steamgriddb_id?: number | null;
  local_cover_path?: string | null;
  local_hero_path?: string | null;
  local_logo_path?: string | null;
  local_icon_path?: string | null;
  steam_grid_files_written: string[];
}

export type PortInstallStrategy =
  | "github_release"
  | "github_release_flatpak"
  | "windows_proton"
  | "build_recipe";

export interface PortRequiredFile {
  id: string;
  label: string;
  kind: "file" | "directory";
  default_dir: string;
  extensions: string[];
  target_filename?: string | null;
  required: boolean;
  help_text?: string | null;
}

export interface PortAssetPrompt {
  label: string;
  kind: "file" | "directory";
  extensions: string[];
  target_filename?: string | null;
  required: boolean;
  help_text?: string | null;
}

export interface PortInstallSpec {
  strategy: PortInstallStrategy;
  asset_pattern?: string | null;
  binary_hint?: string | null;
  flatpak_app_id?: string | null;
  build_steps: string[];
  launch_args: string[];
  prepare_args?: string[];
  self_unpacks?: boolean;
}

export interface GamePortRecipe {
  schema_version: number;
  id: string;
  name: string;
  game_title: string;
  platform: string;
  author?: string | null;
  description: string;
  repo_url: string;
  cover_art?: string | null;
  requires_mmap_min_addr_zero: boolean;
  tags: string[];
  dependencies?: EntryDependencies;
  required_files?: PortRequiredFile[];
  asset_prompt?: PortAssetPrompt | null;
  install: PortInstallSpec;
  update?: RecompUpdateSpec | null;
}

export interface PerformanceReport {
  hardware: string;
  os: string;
  gpu?: string | null;
  rating: string;
  fps_avg?: number | null;
  resolution?: string | null;
  tdp_watts?: number | null;
  notes?: string | null;
  verified_version?: string | null;
  date?: string | null;
}

export interface HardwareScoreSummary {
  tier: string;
  score: number;
  report_count: number;
  avg_fps?: number | null;
  avg_tdp_watts?: number | null;
}

export interface PortScoreSummary {
  port_id: string;
  tier: string;
  score: number;
  report_count: number;
  avg_fps?: number | null;
  avg_tdp_watts?: number | null;
  by_hardware: Record<string, HardwareScoreSummary>;
  reports: PerformanceReport[];
}

export interface ScoresCatalog {
  scores_version: number;
  portal_url?: string | null;
  ports: Record<string, PortScoreSummary>;
}

export interface CatalogSyncResult {
  source_url: string;
  recompiler_count: number;
  port_count: number;
  updated_library: RecompManifest[];
  updated_ports: GamePortRecipe[];
  updated_scores: ScoresCatalog;
  updated_dependencies?: Record<string, DependencyDefinition>;
}

export interface JobStartedEvent {
  job_id: string;
  manifest_id: string;
  title: string;
  command_preview: string;
  via_distrobox: boolean;
  container?: string | null;
  started_at: string;
}

export interface JobLogEvent {
  job_id: string;
  stream: "stdout" | "stderr" | "system";
  line: string;
  timestamp: string;
}

export interface JobFinishedEvent {
  job_id: string;
  manifest_id: string;
  exit_code: number | null;
  success: boolean;
  cancelled: boolean;
  duration_ms: number;
  output_binary?: string | null;
  registered_manifest?: RecompManifest | null;
}

export type ActiveTab = "library" | "ports" | "recompilers" | "console" | "settings";
export type SettingsSection = "general" | "steam" | "system" | "advanced";
