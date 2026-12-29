import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  Download,
  FolderSearch,
  Play,
  RefreshCw,
} from "lucide-react";
import type { GamePortRecipe, MmapStatus, RecompManifest } from "../types";

interface PortsViewProps {
  ports: GamePortRecipe[];
  installedGames: RecompManifest[];
  mmapStatus: MmapStatus | null;
  focusedIndex: number;
  onFocusIndex: (idx: number) => void;
  selectedPlatform: string;
  onSelectPlatform: (platform: string) => void;
  syncingCatalog: boolean;
  onSyncCatalog: () => void;
  onInstallPort: (recipe: GamePortRecipe, userAssetPath?: string) => void;
  onOpenInstalledGame: (manifestId: string) => void;
  onGoToLinuxSettings: () => void;
  onPickAsset: (options: {
    directory: boolean;
    title: string;
    extensions?: string[];
  }) => Promise<string | null>;
}

const STRATEGY_LABEL: Record<GamePortRecipe["install"]["strategy"], string> = {
  github_release: "Official Linux Release",
  github_release_flatpak: "Official Flatpak Bundle",
  build_recipe: "Source Build Recipe",
};

export const PortsView: React.FC<PortsViewProps> = ({
  ports,
  installedGames,
  mmapStatus,
  focusedIndex,
  onFocusIndex,
  selectedPlatform,
  onSelectPlatform,
  syncingCatalog,
  onSyncCatalog,
  onInstallPort,
  onOpenInstalledGame,
  onGoToLinuxSettings,
  onPickAsset,
}) => {
  const [assetPaths, setAssetPaths] = useState<Record<string, string>>({});
  const listRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const availablePlatforms = useMemo(() => {
    const uniq = Array.from(new Set(ports.map((p) => p.platform)));
    return ["All", ...uniq];
  }, [ports]);

  const filteredPorts = useMemo(
    () =>
      selectedPlatform === "All"
        ? ports
        : ports.filter((p) => p.platform === selectedPlatform),
    [ports, selectedPlatform]
  );

  const safeIndex = Math.min(focusedIndex, Math.max(0, filteredPorts.length - 1));
  const activePort = filteredPorts[safeIndex] ?? null;

  useEffect(() => {
    const el = listRefs.current[safeIndex];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  }, [safeIndex]);

  const installedById = useMemo(() => {
    const map = new Map<string, RecompManifest>();
    for (const g of installedGames) {
      map.set(g.id, g);
    }
    return map;
  }, [installedGames]);

  const activeInstalled = activePort ? installedById.get(activePort.id) : undefined;
  const currentAssetPath = activePort ? assetPaths[activePort.id] ?? "" : "";

  return (
    <div className="flex h-full flex-col gap-4 overflow-hidden">
      {/* Filter & Catalog Sync Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5">
          {availablePlatforms.map((platform) => {
            const active = selectedPlatform === platform;
            return (
              <button
                key={platform}
                type="button"
                onClick={() => {
                  onSelectPlatform(platform);
                  onFocusIndex(0);
                }}
                className={`rounded-md px-2.5 py-1 text-xs font-medium transition ${
                  active
                    ? "bg-neutral-900 text-white dark:bg-neutral-100 dark:text-neutral-900"
                    : "bg-neutral-200/70 text-neutral-700 hover:bg-neutral-200 dark:bg-neutral-800 dark:text-neutral-300 dark:hover:bg-neutral-700"
                }`}
              >
                {platform}
              </button>
            );
          })}
        </div>

        <button
          type="button"
          disabled={syncingCatalog}
          onClick={onSyncCatalog}
          className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-[#16181d] dark:text-neutral-200 dark:hover:bg-neutral-800"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${syncingCatalog ? "animate-spin" : ""}`} />
          {syncingCatalog ? "Syncing..." : "Refresh Catalog"}
        </button>
      </div>

      {/* Master-Detail Layout */}
      <div className="grid min-h-0 flex-1 grid-cols-1 gap-5 lg:grid-cols-12">
        {/* Left List */}
        <div className="bp-scroll -m-1 flex flex-col gap-2 overflow-y-auto p-1 lg:col-span-4">
          {filteredPorts.map((port, idx) => {
            const focused = idx === safeIndex;
            const isInstalled = installedById.has(port.id);
            return (
              <button
                key={port.id}
                ref={(el) => {
                  listRefs.current[idx] = el;
                }}
                type="button"
                onClick={() => onFocusIndex(idx)}
                className={`w-full rounded-xl border px-4 py-3 text-left transition ${
                  focused
                    ? "bp-focus border-blue-600 bg-white dark:border-blue-500 dark:bg-[#1b1e24]"
                    : "border-neutral-200 bg-white hover:border-neutral-300 dark:border-neutral-800 dark:bg-[#16181d] dark:hover:border-neutral-700"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2">
                    <span
                      className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        isInstalled
                          ? "bg-emerald-600 dark:bg-emerald-500"
                          : "bg-neutral-300 dark:bg-neutral-600"
                      }`}
                    />
                    <span className="truncate text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                      {port.name}
                    </span>
                  </div>
                  <span className="shrink-0 rounded bg-neutral-100 px-2 py-0.5 text-[11px] font-medium text-neutral-600 dark:bg-neutral-800 dark:text-neutral-300">
                    {port.platform}
                  </span>
                </div>
                <p className="mt-1 truncate text-xs text-neutral-500 dark:text-neutral-400">
                  {port.game_title}
                </p>
              </button>
            );
          })}
        </div>

        {/* Right Detail Panel */}
        <div className="bp-scroll flex flex-col overflow-y-auto rounded-xl border border-neutral-200 bg-white p-6 dark:border-neutral-800 dark:bg-[#16181d] lg:col-span-8">
          {activePort ? (
            <div className="flex flex-1 flex-col gap-5">
              <div className="border-b border-neutral-200 pb-4 dark:border-neutral-800">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <h2 className="text-xl font-semibold text-neutral-900 dark:text-neutral-50">
                      {activePort.name}
                    </h2>
                    <span className="rounded bg-neutral-100 px-2 py-0.5 text-xs font-medium text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
                      {activePort.platform}
                    </span>
                    <span className="rounded bg-neutral-100 px-2 py-0.5 text-xs text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                      {STRATEGY_LABEL[activePort.install.strategy]}
                    </span>
                  </div>
                  {activePort.author && (
                    <span className="text-xs text-neutral-500 dark:text-neutral-400">
                      by {activePort.author}
                    </span>
                  )}
                </div>

                <p className="mt-1 text-xs font-medium text-neutral-500 dark:text-neutral-400">
                  {activePort.game_title}
                </p>
                <p className="mt-2 text-sm leading-relaxed text-neutral-600 dark:text-neutral-400">
                  {activePort.description}
                </p>
              </div>

              {activePort.requires_mmap_min_addr_zero &&
                mmapStatus &&
                !mmapStatus.is_zero && (
                  <div className="flex items-center justify-between gap-3 rounded-lg border border-amber-300 bg-amber-50 px-3.5 py-2.5 text-xs text-amber-900 dark:border-amber-900/70 dark:bg-amber-950/40 dark:text-amber-200">
                    <span className="inline-flex items-center gap-2">
                      <AlertCircle className="h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400" />
                      This port requires low-address memory mapping (vm.mmap_min_addr = 0).
                    </span>
                    <button
                      type="button"
                      onClick={onGoToLinuxSettings}
                      className="shrink-0 font-semibold underline underline-offset-2"
                    >
                      Configure
                    </button>
                  </div>
                )}

              {/* User ROM / Game Dump Picker */}
              {activePort.asset_prompt && (
                <div className="space-y-1.5">
                  <label
                    htmlFor={`port-asset-${activePort.id}`}
                    className="block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    {activePort.asset_prompt.label}
                    {activePort.asset_prompt.required && (
                      <span className="ml-0.5 text-red-600 dark:text-red-400">*</span>
                    )}
                  </label>
                  <div className="flex gap-2">
                    <input
                      id={`port-asset-${activePort.id}`}
                      value={currentAssetPath}
                      onChange={(e) =>
                        setAssetPaths((prev) => ({
                          ...prev,
                          [activePort.id]: e.target.value,
                        }))
                      }
                      placeholder={
                        activePort.asset_prompt.kind === "directory"
                          ? "/home/deck/Games/DumpFolder"
                          : "/home/deck/Games/game.z64"
                      }
                      className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                    />
                    <button
                      type="button"
                      onClick={async () => {
                        const picked = await onPickAsset({
                          directory: activePort.asset_prompt!.kind === "directory",
                          title: `Select ${activePort.asset_prompt!.label}`,
                          extensions: activePort.asset_prompt!.extensions,
                        });
                        if (picked) {
                          setAssetPaths((prev) => ({
                            ...prev,
                            [activePort.id]: picked,
                          }));
                        }
                      }}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                    >
                      <FolderSearch className="h-3.5 w-3.5" />
                      Browse
                    </button>
                  </div>
                  {activePort.asset_prompt.help_text && (
                    <p className="text-xs text-neutral-500 dark:text-neutral-400">
                      {activePort.asset_prompt.help_text}
                    </p>
                  )}
                </div>
              )}

              <div className="rounded-lg border border-neutral-200 bg-neutral-50 p-3.5 text-xs text-neutral-600 dark:border-neutral-800 dark:bg-neutral-900/50 dark:text-neutral-400">
                Hand Compiled downloads the official upstream Linux release directly from{" "}
                <span className="font-mono text-neutral-800 dark:text-neutral-200">
                  {activePort.repo_url.replace("https://github.com/", "")}
                </span>
                , generates <code className="font-mono">recomplauncher.json</code>, and registers it in your Library. You supply your own legally dumped game files.
              </div>

              <div className="mt-auto flex flex-wrap items-center gap-2.5 pt-2">
                <button
                  type="button"
                  onClick={() =>
                    onInstallPort(activePort, currentAssetPath.trim() || undefined)
                  }
                  className="inline-flex items-center gap-2 rounded-lg bg-blue-600 px-5 py-2.5 text-sm font-medium text-white transition hover:bg-blue-700 active:bg-blue-800"
                >
                  <Download className="h-4 w-4" />
                  {activeInstalled ? "Update / Reinstall" : "Install Game Port"}
                </button>

                {activeInstalled && (
                  <button
                    type="button"
                    onClick={() => onOpenInstalledGame(activeInstalled.id)}
                    className="inline-flex items-center gap-2 rounded-lg border border-neutral-300 bg-white px-4 py-2.5 text-sm font-medium text-neutral-800 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
                  >
                    <Play className="h-4 w-4 fill-current" />
                    Open in Library
                  </button>
                )}
              </div>
            </div>
          ) : (
            <div className="flex flex-1 items-center justify-center text-sm text-neutral-500">
              Select a playable game port to install.
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
