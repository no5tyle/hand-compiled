import React, { useState } from "react";
import {
  Check,
  Copy,
  Download,
  ExternalLink,
  FolderSearch,
  Gamepad2,
  GitBranch,
  HardDrive,
  Monitor,
  Moon,
  PlusSquare,
  RefreshCw,
  RotateCcw,
  SlidersHorizontal,
  Sun,
  Wrench,
} from "lucide-react";
import type {
  LauncherConfig,
  MmapStatus,
  ScaffoldedDirectories,
  SettingsSection,
  SteamUserProfile,
  SystemEnvironment,
  ThemePreference,
  UpdateChannelOption,
  UpdateCheckResult,
  UpdateProgressEvent,
} from "../types";

interface SettingsViewProps {
  section: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
  contentContainerRef?: React.RefObject<HTMLDivElement | null>;
  contentFocused?: boolean;
  onFocusContent?: () => void;
  onFocusNav?: () => void;
  env: SystemEnvironment | null;
  mmap: MmapStatus | null;
  config: LauncherConfig | null;
  userDirs: ScaffoldedDirectories | null;
  steamProfiles: SteamUserProfile[];
  fixingMmap: boolean;
  onFixMmap: () => void;
  onRefreshSystem: () => void;
  onUpdateConfig: (next: LauncherConfig) => Promise<void>;
  onPickUserDataRoot: () => Promise<string | null>;
  onRescaffoldUserDirs: () => Promise<void>;
  onAddSelfToSteam: () => Promise<void>;
  appVersion: string;
  updateChannels: UpdateChannelOption[];
  loadingChannels: boolean;
  updateInfo: UpdateCheckResult | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  updateProgress: UpdateProgressEvent | null;
  updateReadyToRestart: boolean;
  onRefreshChannels: () => Promise<void>;
  onSelectUpdateChannel: (channel: string) => Promise<void>;
  onCheckForUpdates: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
  onRelaunchApp: () => Promise<void>;
}

function Switch({
  checked,
  onChange,
  label,
  description,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="flex w-full items-center justify-between gap-4 py-3 text-left"
    >
      <div>
        <div className="text-sm font-medium text-neutral-900 dark:text-neutral-100">
          {label}
        </div>
        {description && (
          <div className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
            {description}
          </div>
        )}
      </div>
      <span
        className={`inline-flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition ${
          checked
            ? "bg-blue-600"
            : "bg-neutral-300 dark:bg-neutral-700"
        }`}
      >
        <span
          className={`h-4 w-4 rounded-full bg-white shadow-sm transition-transform ${
            checked ? "translate-x-4" : "translate-x-0"
          }`}
        />
      </span>
    </button>
  );
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  section,
  onSelectSection,
  contentContainerRef,
  contentFocused = false,
  onFocusContent,
  onFocusNav,
  env,
  mmap,
  config,
  userDirs,
  steamProfiles,
  fixingMmap,
  onFixMmap,
  onRefreshSystem,
  onUpdateConfig,
  onPickUserDataRoot,
  onRescaffoldUserDirs,
  onAddSelfToSteam,
  appVersion,
  updateChannels,
  loadingChannels,
  updateInfo,
  checkingUpdate,
  installingUpdate,
  updateProgress,
  updateReadyToRestart,
  onRefreshChannels,
  onSelectUpdateChannel,
  onCheckForUpdates,
  onInstallUpdate,
  onRelaunchApp,
}) => {
  const [copied, setCopied] = useState(false);
  const [rescaffolding, setRescaffolding] = useState(false);
  const showAdvanced = Boolean(config?.show_advanced_settings);

  const navItems: Array<{
    id: SettingsSection;
    label: string;
    icon: React.ReactNode;
  }> = [
    {
      id: "general",
      label: "General",
      icon: <SlidersHorizontal className="h-4 w-4" />,
    },
    {
      id: "steam",
      label: "Steam",
      icon: <Gamepad2 className="h-4 w-4" />,
    },
    {
      id: "system",
      label: "Linux System",
      icon: <HardDrive className="h-4 w-4" />,
    },
    ...(showAdvanced
      ? [
          {
            id: "advanced" as SettingsSection,
            label: "Advanced",
            icon: <Wrench className="h-4 w-4" />,
          },
        ]
      : []),
  ];

  const effectiveSection: SettingsSection =
    section === "advanced" && !showAdvanced ? "general" : section;

  const handleCopyCommand = async () => {
    if (!mmap?.recommended_command) return;
    await navigator.clipboard.writeText(mmap.recommended_command).catch(() => {});
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  const setTheme = (theme: ThemePreference) => {
    if (!config) return;
    onUpdateConfig({ ...config, theme });
  };

  return (
    <div className="grid h-full grid-cols-1 gap-6 overflow-hidden lg:grid-cols-12">
      {/* Settings Sidebar */}
      <aside
        onMouseDown={() => onFocusNav?.()}
        className={`flex min-h-0 flex-col justify-between rounded-xl border bg-white p-3 dark:bg-[#16181d] lg:col-span-3 ${
          !contentFocused
            ? "border-blue-600/60 dark:border-blue-500/60"
            : "border-neutral-200 dark:border-neutral-800"
        }`}
      >
        <nav className="space-y-1">
          {navItems.map((item) => {
            const active = effectiveSection === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => {
                  onSelectSection(item.id);
                  onFocusNav?.();
                }}
                className={`flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-sm font-medium transition ${
                  active
                    ? "bg-neutral-900 text-white dark:bg-neutral-100 dark:text-neutral-900"
                    : "text-neutral-600 hover:bg-neutral-100 hover:text-neutral-900 dark:text-neutral-400 dark:hover:bg-neutral-800 dark:hover:text-neutral-100"
                }`}
              >
                {item.icon}
                {item.label}
              </button>
            );
          })}
        </nav>

        {config && (
          <div className="mt-4 border-t border-neutral-200 pt-3 dark:border-neutral-800">
            <button
              type="button"
              role="switch"
              aria-checked={showAdvanced}
              onClick={() => {
                const next = !showAdvanced;
                onUpdateConfig({ ...config, show_advanced_settings: next });
                if (!next && section === "advanced") {
                  onSelectSection("general");
                }
              }}
              className="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-xs font-medium text-neutral-600 hover:bg-neutral-100 dark:text-neutral-400 dark:hover:bg-neutral-800"
            >
              <span>Show advanced settings</span>
              <span
                className={`inline-flex h-4 w-7 items-center rounded-full p-0.5 transition ${
                  showAdvanced
                    ? "bg-blue-600"
                    : "bg-neutral-300 dark:bg-neutral-700"
                }`}
              >
                <span
                  className={`h-3 w-3 rounded-full bg-white transition-transform ${
                    showAdvanced ? "translate-x-3" : "translate-x-0"
                  }`}
                />
              </span>
            </button>
          </div>
        )}
      </aside>

      {/* Active Settings Pane */}
      <div
        ref={contentContainerRef}
        onMouseDown={() => onFocusContent?.()}
        className={`bp-scroll min-h-0 overflow-y-auto rounded-xl border bg-white p-6 dark:bg-[#16181d] lg:col-span-9 ${
          contentFocused
            ? "border-blue-600/60 dark:border-blue-500/60"
            : "border-neutral-200 dark:border-neutral-800"
        }`}
      >
        {effectiveSection === "general" && config && (
          <div className="max-w-2xl space-y-6">
            <div>
              <h2 className="text-lg font-semibold text-neutral-900 dark:text-neutral-100">
                General
              </h2>
              <p className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
                Appearance, display behavior, and library storage locations.
              </p>
            </div>

            {/* Theme Selector */}
            <div className="space-y-2 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <div className="text-sm font-medium text-neutral-900 dark:text-neutral-100">
                Appearance
              </div>
              <p className="text-xs text-neutral-500 dark:text-neutral-400">
                Choose a clean light or dark interface, or follow your desktop environment.
              </p>
              <div className="mt-2 inline-grid grid-cols-3 gap-1 rounded-lg border border-neutral-200 bg-neutral-100 p-1 dark:border-neutral-800 dark:bg-neutral-900">
                {(
                  [
                    { id: "light", label: "Light", icon: <Sun className="h-3.5 w-3.5" /> },
                    { id: "dark", label: "Dark", icon: <Moon className="h-3.5 w-3.5" /> },
                    {
                      id: "system",
                      label: "System",
                      icon: <Monitor className="h-3.5 w-3.5" />,
                    },
                  ] as const
                ).map((opt) => {
                  const active = config.theme === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => setTheme(opt.id)}
                      className={`inline-flex items-center justify-center gap-1.5 rounded-md px-3.5 py-1.5 text-xs font-medium transition ${
                        active
                          ? "bg-white text-neutral-900 shadow-xs dark:bg-neutral-800 dark:text-neutral-100"
                          : "text-neutral-600 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-neutral-200"
                      }`}
                    >
                      {opt.icon}
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="divide-y divide-neutral-200 border-t border-neutral-200 pt-2 dark:divide-neutral-800 dark:border-neutral-800">
              <Switch
                checked={config.big_picture_fullscreen}
                onChange={(next) =>
                  onUpdateConfig({ ...config, big_picture_fullscreen: next })
                }
                label="Launch in fullscreen"
                description="Start directly in fullscreen mode for handhelds and TV displays."
              />
              <Switch
                checked={config.check_updates_on_launch ?? true}
                onChange={(next) =>
                  onUpdateConfig({ ...config, check_updates_on_launch: next })
                }
                label="Check for updates on launch"
                description="Automatically check GitHub Releases for a newer Hand Compiled AppImage at startup."
              />
            </div>

            {/* Application Updates */}
            <div className="space-y-3 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div className="text-sm font-medium text-neutral-900 dark:text-neutral-100">
                    Application Updates
                  </div>
                  <p className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
                    Installed version:{" "}
                    <code className="font-mono text-neutral-800 dark:text-neutral-200">
                      {updateInfo?.current_version || appVersion}
                    </code>
                    {updateInfo?.current_branch &&
                      updateInfo.current_branch !== "main" && (
                        <span className="ml-1.5 inline-flex items-center gap-1 rounded bg-amber-100 px-1.5 py-0.5 font-mono text-[10px] font-medium text-amber-900 dark:bg-amber-950/60 dark:text-amber-200">
                          <GitBranch className="h-2.5 w-2.5" />
                          {updateInfo.current_branch}
                          {updateInfo.current_commit
                            ? `@${updateInfo.current_commit}`
                            : ""}
                        </span>
                      )}
                    {updateInfo?.appimage_path && (
                      <span>
                        {" "}
                        · AppImage:{" "}
                        <code className="font-mono text-neutral-700 dark:text-neutral-300">
                          {updateInfo.appimage_path}
                        </code>
                      </span>
                    )}
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={checkingUpdate || installingUpdate}
                    onClick={() => onCheckForUpdates()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                  >
                    <RefreshCw
                      className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`}
                    />
                    {checkingUpdate ? "Checking..." : "Check for Updates"}
                  </button>

                  {updateReadyToRestart ? (
                    <button
                      type="button"
                      onClick={() => onRelaunchApp()}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-emerald-700"
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      Restart to Apply
                    </button>
                  ) : updateInfo?.update_available && updateInfo.can_self_update ? (
                    <button
                      type="button"
                      disabled={installingUpdate}
                      onClick={() => onInstallUpdate()}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-blue-700 disabled:opacity-50"
                    >
                      <Download className="h-3.5 w-3.5" />
                      {installingUpdate
                        ? updateProgress?.percent != null
                          ? `Updating (${updateProgress.percent}%)...`
                          : "Updating..."
                        : `Install ${updateInfo.latest_version}`}
                    </button>
                  ) : updateInfo?.update_available ? (
                    <a
                      href={updateInfo.release_url}
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-blue-700"
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                      Download {updateInfo.latest_version}
                    </a>
                  ) : null}
                </div>
              </div>

              {/* Release Branch / Channel Selector */}
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <label
                    htmlFor="settings-update-channel"
                    className="inline-flex items-center gap-1.5 text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    <GitBranch className="h-3.5 w-3.5 text-neutral-500" />
                    Release branch
                  </label>
                  <span className="text-[11px] text-neutral-500 dark:text-neutral-400">
                    Switch to a non-main branch to test PR pre-releases
                  </span>
                </div>
                <div className="flex gap-2">
                  <select
                    id="settings-update-channel"
                    value={config.update_channel || "main"}
                    disabled={checkingUpdate || installingUpdate}
                    onChange={(e) => onSelectUpdateChannel(e.target.value)}
                    className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 text-xs text-neutral-900 focus:border-blue-600 focus:outline-none disabled:opacity-50 dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  >
                    {updateChannels.length === 0 && (
                      <option value="main">main — Stable</option>
                    )}
                    {updateChannels.map((ch) => (
                      <option key={ch.id} value={ch.id}>
                        {ch.is_prerelease ? `[PR / Test] ${ch.label}` : ch.label}
                      </option>
                    ))}
                    {config.update_channel &&
                      config.update_channel !== "main" &&
                      !updateChannels.some((c) => c.id === config.update_channel) && (
                        <option value={config.update_channel}>
                          [PR / Test] {config.update_channel}
                        </option>
                      )}
                  </select>
                  <button
                    type="button"
                    disabled={loadingChannels || installingUpdate}
                    onClick={() => onRefreshChannels()}
                    title="Refresh available branch pre-releases from GitHub"
                    className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                  >
                    <RefreshCw
                      className={`h-3.5 w-3.5 ${loadingChannels ? "animate-spin" : ""}`}
                    />
                    Refresh
                  </button>
                </div>
              </div>

              {updateProgress && installingUpdate && (
                <div className="space-y-1.5 rounded-lg border border-neutral-200 bg-neutral-50 p-3 dark:border-neutral-800 dark:bg-neutral-900/60">
                  <div className="flex items-center justify-between text-xs text-neutral-700 dark:text-neutral-300">
                    <span>{updateProgress.message}</span>
                    {updateProgress.percent != null && (
                      <span className="font-mono">{updateProgress.percent}%</span>
                    )}
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-neutral-200 dark:bg-neutral-800">
                    <div
                      className="h-full bg-blue-600 transition-all"
                      style={{ width: `${updateProgress.percent ?? 100}%` }}
                    />
                  </div>
                </div>
              )}

              {updateInfo && !installingUpdate && (
                <div
                  className={`rounded-lg border px-3.5 py-2.5 text-xs ${
                    updateReadyToRestart
                      ? "border-emerald-300 bg-emerald-50/70 text-emerald-900 dark:border-emerald-800 dark:bg-emerald-950/30 dark:text-emerald-200"
                      : updateInfo.update_available
                      ? "border-blue-300 bg-blue-50/70 text-blue-900 dark:border-blue-800 dark:bg-blue-950/30 dark:text-blue-200"
                      : "border-neutral-200 bg-neutral-50 text-neutral-600 dark:border-neutral-800 dark:bg-neutral-900/50 dark:text-neutral-400"
                  }`}
                >
                  {updateReadyToRestart ? (
                    <span>
                      Updated AppImage to <strong>{updateInfo.latest_version}</strong> (SHA-256 verified). Click <strong>Restart to Apply</strong> to launch the new version.
                    </span>
                  ) : updateInfo.update_available ? (
                    <div className="space-y-1">
                      <div>
                        New release available: <strong>{updateInfo.release_name}</strong> ({updateInfo.latest_version}).
                        {!updateInfo.can_self_update &&
                          " Self-update is available when running from a writable Linux AppImage."}
                      </div>
                      {updateInfo.release_notes.trim() && (
                        <details className="pt-1">
                          <summary className="cursor-pointer font-medium">
                            View release notes
                          </summary>
                          <pre className="mt-1.5 whitespace-pre-wrap font-sans text-[11px] opacity-90">
                            {updateInfo.release_notes.trim()}
                          </pre>
                        </details>
                      )}
                    </div>
                  ) : (
                    <span>
                      You are on the latest release (<strong>{updateInfo.current_version}</strong>).
                    </span>
                  )}
                </div>
              )}
            </div>

            <div className="space-y-4 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <div className="space-y-2">
                <label
                  htmlFor="settings-user-data-root"
                  className="block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  User game files root folder (scaffolded automatically)
                </label>
                <div className="flex gap-2">
                  <input
                    id="settings-user-data-root"
                    value={config.user_data_root}
                    onChange={(e) =>
                      onUpdateConfig({
                        ...config,
                        user_data_root: e.target.value,
                      })
                    }
                    className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                  <button
                    type="button"
                    onClick={async () => {
                      const picked = await onPickUserDataRoot();
                      if (picked) {
                        onUpdateConfig({ ...config, user_data_root: picked });
                      }
                    }}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                  >
                    <FolderSearch className="h-3.5 w-3.5" />
                    Browse
                  </button>
                  <button
                    type="button"
                    disabled={rescaffolding}
                    title="Recreate any missing roms, bios, keys, firmware, saves, or mods subfolders without removing existing files"
                    onClick={async () => {
                      setRescaffolding(true);
                      try {
                        await onRescaffoldUserDirs();
                      } finally {
                        setRescaffolding(false);
                      }
                    }}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-[#16181d] dark:text-neutral-200 dark:hover:bg-neutral-800"
                  >
                    <RefreshCw
                      className={`h-3.5 w-3.5 ${rescaffolding ? "animate-spin" : ""}`}
                    />
                    {rescaffolding ? "Scaffolding..." : "Re-scaffold"}
                  </button>
                </div>
                {userDirs && (
                  <div className="grid grid-cols-1 gap-1.5 pt-1 sm:grid-cols-2">
                    {(
                      [
                        ["$ROMS", userDirs.roms],
                        ["$BIOS", userDirs.bios],
                        ["$KEYS", userDirs.keys],
                        ["$FIRMWARE", userDirs.firmware],
                        ["$SAVES", userDirs.saves],
                        ["$MODS", userDirs.mods],
                      ] as const
                    ).map(([token, dirPath]) => (
                      <div
                        key={token}
                        className="flex items-center justify-between gap-2 rounded-md border border-neutral-200 bg-neutral-50 px-2.5 py-1.5 text-[11px] dark:border-neutral-800 dark:bg-neutral-900/60"
                      >
                        <span className="font-mono font-semibold text-neutral-800 dark:text-neutral-200">
                          {token}
                        </span>
                        <span className="truncate font-mono text-[10px] text-neutral-500 dark:text-neutral-400">
                          {dirPath}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div>
                <label
                  htmlFor="settings-default-out"
                  className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  Default compiled output folder
                </label>
                <input
                  id="settings-default-out"
                  value={config.default_output_dir}
                  onChange={(e) =>
                    onUpdateConfig({
                      ...config,
                      default_output_dir: e.target.value,
                    })
                  }
                  className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                />
              </div>

              <div>
                <label
                  htmlFor="settings-lib-dir"
                  className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  Library scan directory (recomplauncher.json)
                </label>
                <input
                  id="settings-lib-dir"
                  value={config.library_dirs[0] ?? ""}
                  onChange={(e) =>
                    onUpdateConfig({
                      ...config,
                      library_dirs: e.target.value.trim()
                        ? [e.target.value]
                        : [],
                    })
                  }
                  className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                />
              </div>
            </div>
          </div>
        )}

        {effectiveSection === "steam" && config && (
          <div className="max-w-2xl space-y-6">
            <div className="flex items-start justify-between gap-4">
              <div>
                <h2 className="text-lg font-semibold text-neutral-900 dark:text-neutral-100">
                  Steam Gaming Mode
                </h2>
                <p className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
                  Choose which Steam account receives non-Steam shortcuts via shortcuts.vdf.
                </p>
              </div>
              <button
                type="button"
                onClick={onRefreshSystem}
                className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:text-neutral-300 dark:hover:bg-neutral-800"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                Rescan
              </button>
            </div>

            <div className="space-y-2.5 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <div className="flex items-center justify-between gap-2">
                <div className="text-xs font-medium text-neutral-700 dark:text-neutral-300">
                  Detected Steam accounts (select one or more)
                </div>
                {steamProfiles.length > 1 && (
                  <button
                    type="button"
                    onClick={() => {
                      const allIds = steamProfiles.map((p) => p.user_id);
                      onUpdateConfig({
                        ...config,
                        preferred_steam_user_id: allIds[0] ?? null,
                        preferred_steam_user_ids: allIds,
                      });
                    }}
                    className="text-xs font-medium text-blue-600 hover:text-blue-700 dark:text-blue-400 dark:hover:text-blue-300"
                  >
                    Select all
                  </button>
                )}
              </div>
              {steamProfiles.length > 0 ? (
                <div className="space-y-2">
                  {steamProfiles.map((profile) => {
                    const activeIds =
                      config.preferred_steam_user_ids &&
                      config.preferred_steam_user_ids.length > 0
                        ? config.preferred_steam_user_ids
                        : config.preferred_steam_user_id
                        ? [config.preferred_steam_user_id]
                        : steamProfiles[0]
                        ? [steamProfiles[0].user_id]
                        : [];
                    const selected = activeIds.includes(profile.user_id);
                    const displayName =
                      profile.persona_name?.trim() ||
                      profile.account_name?.trim() ||
                      `Account ${profile.user_id}`;
                    const showLoginName =
                      Boolean(profile.account_name?.trim()) &&
                      profile.account_name?.trim() !== displayName;
                    return (
                      <button
                        key={profile.user_id}
                        type="button"
                        onClick={() => {
                          const nextIds = selected
                            ? activeIds.filter((id) => id !== profile.user_id)
                            : [...activeIds, profile.user_id];
                          const finalIds =
                            nextIds.length > 0 ? nextIds : [profile.user_id];
                          onUpdateConfig({
                            ...config,
                            preferred_steam_user_id: finalIds[0] ?? null,
                            preferred_steam_user_ids: finalIds,
                          });
                        }}
                        className={`flex w-full items-center justify-between gap-3 rounded-lg border px-4 py-3 text-left transition ${
                          selected
                            ? "border-blue-600 bg-blue-50/60 dark:border-blue-500 dark:bg-blue-950/20"
                            : "border-neutral-200 bg-white hover:border-neutral-300 dark:border-neutral-800 dark:bg-neutral-900/50 dark:hover:border-neutral-700"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-3">
                          <span
                            className={`flex h-4 w-4 shrink-0 items-center justify-center rounded border text-[10px] font-bold ${
                              selected
                                ? "border-blue-600 bg-blue-600 text-white dark:border-blue-500 dark:bg-blue-500"
                                : "border-neutral-300 bg-white dark:border-neutral-600 dark:bg-neutral-900"
                            }`}
                          >
                            {selected ? "✓" : ""}
                          </span>
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2 text-sm font-medium text-neutral-900 dark:text-neutral-100">
                              <span className="truncate">{displayName}</span>
                              {showLoginName && (
                                <span className="rounded bg-neutral-200/70 px-1.5 py-0.5 font-mono text-[10px] text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
                                  @{profile.account_name}
                                </span>
                              )}
                              <span className="font-mono text-[11px] font-normal text-neutral-500 dark:text-neutral-400">
                                ID {profile.user_id}
                              </span>
                            </div>
                            <div className="mt-0.5 truncate font-mono text-xs text-neutral-500 dark:text-neutral-400">
                              {profile.shortcuts_vdf_path}
                            </div>
                          </div>
                        </div>
                        {selected && (
                          <Check className="h-4 w-4 shrink-0 text-blue-600 dark:text-blue-400" />
                        )}
                      </button>
                    );
                  })}
                </div>
              ) : (
                <div className="rounded-lg border border-dashed border-neutral-300 p-4 text-xs text-neutral-500 dark:border-neutral-700 dark:text-neutral-400">
                  No Steam userdata directory was found automatically. Enable Advanced settings to set a custom path.
                </div>
              )}

              <p className="pt-1 text-xs text-neutral-500 dark:text-neutral-400">
                A backup copy (<code className="font-mono">shortcuts.vdf.bak</code>) is saved automatically before updating. Restart Steam or return to Gaming Mode after adding a title.
              </p>

              <div className="pt-2">
                <button
                  type="button"
                  onClick={onAddSelfToSteam}
                  className="inline-flex items-center gap-2 rounded-lg border border-neutral-300 bg-white px-3.5 py-2 text-xs font-medium text-neutral-800 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
                >
                  <PlusSquare className="h-3.5 w-3.5" />
                  Add Hand Compiled to Steam
                </button>
              </div>
            </div>

            {/* SteamGridDB Artwork Integration */}
            <div className="space-y-2 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <label
                htmlFor="steamgriddb-api-key"
                className="block text-sm font-medium text-neutral-900 dark:text-neutral-100"
              >
                SteamGridDB API Key (Optional)
              </label>
              <p className="text-xs text-neutral-500 dark:text-neutral-400">
                Used to automatically download vertical cover, hero banner, logo, and icon artwork into both your Library and Steam&apos;s <code className="font-mono">config/grid/</code> directory.
              </p>
              <input
                id="steamgriddb-api-key"
                type="password"
                value={config.steamgriddb_api_key ?? ""}
                onChange={(e) =>
                  onUpdateConfig({
                    ...config,
                    steamgriddb_api_key: e.target.value.trim() || null,
                  })
                }
                placeholder="Paste your free SteamGridDB API key"
                className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
              />
            </div>
          </div>
        )}

        {effectiveSection === "system" && (
          <div className="max-w-2xl space-y-6">
            <div className="flex items-start justify-between gap-4">
              <div>
                <h2 className="text-lg font-semibold text-neutral-900 dark:text-neutral-100">
                  Linux System
                </h2>
                <p className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
                  Host operating system environment and kernel memory compatibility.
                </p>
              </div>
              <button
                type="button"
                onClick={onRefreshSystem}
                className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:text-neutral-300 dark:hover:bg-neutral-800"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                Recheck
              </button>
            </div>

            {/* Host Summary */}
            <div className="grid grid-cols-1 gap-3 border-t border-neutral-200 pt-5 sm:grid-cols-2 dark:border-neutral-800">
              <div className="rounded-lg border border-neutral-200 bg-neutral-50 p-4 dark:border-neutral-800 dark:bg-neutral-900/60">
                <div className="text-xs text-neutral-500 dark:text-neutral-400">
                  Distribution
                </div>
                <div className="mt-1 text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                  {env?.distro_name || "Linux"}
                </div>
                <div className="mt-1 text-xs text-neutral-500 dark:text-neutral-400">
                  {env?.is_immutable
                    ? "Immutable OS — builds use Distrobox automatically"
                    : "Standard Linux host"}
                </div>
              </div>

              <div className="rounded-lg border border-neutral-200 bg-neutral-50 p-4 dark:border-neutral-800 dark:bg-neutral-900/60">
                <div className="text-xs text-neutral-500 dark:text-neutral-400">
                  Compilation Runner
                </div>
                <div className="mt-1 text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                  {env?.is_immutable || config?.force_distrobox
                    ? `Distrobox (${config?.distrobox_container || "recomp-dev"})`
                    : "Native host toolchain"}
                </div>
                <div className="mt-1 text-xs text-neutral-500 dark:text-neutral-400">
                  {env?.has_distrobox
                    ? `${env.distrobox_containers.length} container${
                        env.distrobox_containers.length === 1 ? "" : "s"
                      } available`
                    : "Distrobox not detected"}
                </div>
              </div>
            </div>

            {/* Kernel vm.mmap_min_addr Section */}
            <div className="space-y-4 rounded-xl border border-neutral-200 p-5 dark:border-neutral-800">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <h3 className="text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                    Low-Address Memory Mapping (vm.mmap_min_addr)
                  </h3>
                  <p className="mt-1 text-xs text-neutral-500 dark:text-neutral-400">
                    {mmap?.status_message ||
                      "Required by Switch, PS3, PS4, and Xbox 360 recompilations that map low virtual addresses."}
                  </p>
                </div>
                <span
                  className={`rounded-md px-2.5 py-1 font-mono text-xs font-semibold ${
                    mmap?.is_zero
                      ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-300"
                      : "bg-amber-100 text-amber-800 dark:bg-amber-950/60 dark:text-amber-300"
                  }`}
                >
                  {mmap?.current_value !== null && mmap?.current_value !== undefined
                    ? `Current: ${mmap.current_value}`
                    : "Unavailable"}
                </span>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-neutral-200 pt-4 dark:border-neutral-800">
                <div className="text-xs text-neutral-500 dark:text-neutral-400">
                  Persistence:{" "}
                  <span className="font-medium text-neutral-800 dark:text-neutral-200">
                    {mmap?.persisted
                      ? "Persisted in /etc/sysctl.d/"
                      : "Not persisted"}
                  </span>
                </div>

                <button
                  type="button"
                  disabled={fixingMmap}
                  onClick={onFixMmap}
                  className="inline-flex items-center gap-2 rounded-lg bg-blue-600 px-4 py-2 text-xs font-medium text-white transition hover:bg-blue-700 disabled:opacity-60"
                >
                  {fixingMmap
                    ? "Applying via PolicyKit..."
                    : mmap?.is_zero && mmap?.persisted
                    ? "Re-apply vm.mmap_min_addr = 0"
                    : "Enable & Persist vm.mmap_min_addr = 0"}
                </button>
              </div>
            </div>
          </div>
        )}

        {effectiveSection === "advanced" && showAdvanced && config && (
          <div className="max-w-2xl space-y-6">
            <div>
              <h2 className="text-lg font-semibold text-neutral-900 dark:text-neutral-100">
                Advanced
              </h2>
              <p className="mt-0.5 text-xs text-neutral-500 dark:text-neutral-400">
                Distrobox container overrides, manual sysctl commands, and custom Steam paths.
              </p>
            </div>

            {/* Distrobox Container Controls */}
            <div className="space-y-4 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <h3 className="text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                Distrobox Compilation Container
              </h3>

              <div className="flex gap-2">
                <input
                  id="adv-distrobox-name"
                  aria-label="Distrobox container name"
                  value={config.distrobox_container}
                  onChange={(e) =>
                    onUpdateConfig({
                      ...config,
                      distrobox_container: e.target.value,
                    })
                  }
                  placeholder="recomp-dev"
                  className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                />
                {env && env.distrobox_containers.length > 0 && (
                  <select
                    aria-label="Select detected Distrobox container"
                    value={config.distrobox_container}
                    onChange={(e) =>
                      onUpdateConfig({
                        ...config,
                        distrobox_container: e.target.value,
                      })
                    }
                    className="rounded-lg border border-neutral-300 bg-white px-3 py-2 text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  >
                    {env.distrobox_containers.map((c) => (
                      <option key={c.id} value={c.name}>
                        {c.name} ({c.status})
                      </option>
                    ))}
                  </select>
                )}
              </div>

              <Switch
                checked={config.force_distrobox}
                onChange={(next) =>
                  onUpdateConfig({ ...config, force_distrobox: next })
                }
                label="Always delegate CLI recompilers to Distrobox"
                description="Use Distrobox even on traditional mutable Linux distributions."
              />

              {env && env.immutable_reasons.length > 0 && (
                <div className="rounded-lg border border-neutral-200 bg-neutral-50 p-3 text-xs text-neutral-600 dark:border-neutral-800 dark:bg-neutral-900/60 dark:text-neutral-400">
                  <div className="mb-1 font-medium text-neutral-800 dark:text-neutral-200">
                    Immutability detection signals
                  </div>
                  <ul className="list-disc space-y-0.5 pl-4">
                    {env.immutable_reasons.map((r, i) => (
                      <li key={i}>{r}</li>
                    ))}
                  </ul>
                </div>
              )}
            </div>

            {/* Manual Sysctl Command */}
            {mmap?.recommended_command && (
              <div className="space-y-2 border-t border-neutral-200 pt-5 dark:border-neutral-800">
                <div className="flex items-center justify-between">
                  <h3 className="text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                    Manual sysctl Persistence Command
                  </h3>
                  <button
                    type="button"
                    onClick={handleCopyCommand}
                    className="inline-flex items-center gap-1 text-xs font-medium text-blue-600 hover:underline dark:text-blue-400"
                  >
                    <Copy className="h-3.5 w-3.5" />
                    {copied ? "Copied" : "Copy"}
                  </button>
                </div>
                <pre className="whitespace-pre-wrap break-all rounded-lg border border-neutral-200 bg-neutral-50 p-3 font-mono text-xs text-neutral-800 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-200">
                  {mmap.recommended_command}
                </pre>
              </div>
            )}

            {/* Custom Steam Userdata Path */}
            <div className="space-y-2 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <label
                htmlFor="adv-steam-dir"
                className="block text-sm font-semibold text-neutral-900 dark:text-neutral-100"
              >
                Custom Steam userdata Directory Override
              </label>
              <input
                id="adv-steam-dir"
                value={config.steam_userdata_dir ?? ""}
                onChange={(e) =>
                  onUpdateConfig({
                    ...config,
                    steam_userdata_dir: e.target.value.trim() || null,
                  })
                }
                placeholder="~/.local/share/Steam/userdata"
                className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
              />
            </div>

            {/* Remote Recompiler Catalog URL */}
            <div className="space-y-2 border-t border-neutral-200 pt-5 dark:border-neutral-800">
              <div className="flex items-center justify-between">
                <label
                  htmlFor="adv-catalog-url"
                  className="block text-sm font-semibold text-neutral-900 dark:text-neutral-100"
                >
                  Recompiler Catalog URL
                </label>
                <button
                  type="button"
                  onClick={() =>
                    onUpdateConfig({
                      ...config,
                      catalog_url:
                        "https://raw.githubusercontent.com/no5tyle/hand-compiled-catalog/main/catalog.json",
                    })
                  }
                  className="text-xs font-medium text-blue-600 hover:underline dark:text-blue-400"
                >
                  Reset default
                </button>
              </div>
              <input
                id="adv-catalog-url"
                value={config.catalog_url}
                onChange={(e) =>
                  onUpdateConfig({
                    ...config,
                    catalog_url: e.target.value,
                  })
                }
                className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
              />
              <p className="text-xs text-neutral-500 dark:text-neutral-400">
                Points to a community or forked <code className="font-mono">catalog.json</code> registry. Cached locally for offline use.
              </p>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
