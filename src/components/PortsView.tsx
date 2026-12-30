import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  ArrowLeft,
  CheckCircle2,
  Download,
  ExternalLink,
  FileArchive,
  Folder,
  FolderSearch,
  KeyRound,
  Play,
  RefreshCw,
} from "lucide-react";
import { api } from "../lib/tauri";
import type {
  GamePortRecipe,
  MmapStatus,
  PortRequiredFile,
  RecompManifest,
  ScaffoldedEntry,
  ScoresCatalog,
  SystemEnvironment,
} from "../types";
import { DependencyPanel } from "./DependencyPanel";

interface PortsViewProps {
  ports: GamePortRecipe[];
  scores: ScoresCatalog | null;
  env: SystemEnvironment | null;
  installedGames: RecompManifest[];
  mmapStatus: MmapStatus | null;
  focusedIndex: number;
  onFocusIndex: (idx: number) => void;
  isCompact: boolean;
  showDetail: boolean;
  onSetShowDetail: (show: boolean) => void;
  detailContainerRef?: React.RefObject<HTMLDivElement | null>;
  selectedPlatform: string;
  onSelectPlatform: (platform: string) => void;
  syncingCatalog: boolean;
  onSyncCatalog: () => void;
  onInstallPort: (
    recipe: GamePortRecipe,
    userAssetPath?: string,
    userFiles?: Record<string, string>,
    moveFiles?: boolean
  ) => void;
  onOpenInstalledGame: (manifestId: string) => void;
  onGoToLinuxSettings: () => void;
  onPickAsset: (options: {
    directory: boolean;
    title: string;
    extensions?: string[];
    defaultDirToken?: string | null;
  }) => Promise<string | null>;
}

const STRATEGY_LABEL: Record<GamePortRecipe["install"]["strategy"], string> = {
  github_release: "Official Linux Release",
  github_release_flatpak: "Official Flatpak Bundle",
  windows_proton: "Windows Release (Proton)",
  build_recipe: "Source Build Recipe",
};

const TIER_STYLES: Record<string, string> = {
  platinum:
    "bg-blue-100 text-blue-800 dark:bg-blue-950/70 dark:text-blue-200",
  gold: "bg-amber-100 text-amber-800 dark:bg-amber-950/70 dark:text-amber-200",
  silver:
    "bg-neutral-200 text-neutral-800 dark:bg-neutral-800 dark:text-neutral-200",
  bronze:
    "bg-orange-100 text-orange-800 dark:bg-orange-950/70 dark:text-orange-200",
  borked: "bg-red-100 text-red-800 dark:bg-red-950/70 dark:text-red-200",
};

export const PortsView: React.FC<PortsViewProps> = ({
  ports,
  scores,
  env,
  installedGames,
  mmapStatus,
  focusedIndex,
  onFocusIndex,
  isCompact,
  showDetail,
  onSetShowDetail,
  detailContainerRef,
  selectedPlatform,
  onSelectPlatform,
  syncingCatalog,
  onSyncCatalog,
  onInstallPort,
  onOpenInstalledGame,
  onGoToLinuxSettings,
  onPickAsset,
}) => {
  const [portFiles, setPortFiles] = useState<
    Record<string, Record<string, string>>
  >({});
  const [autoDetectedByPort, setAutoDetectedByPort] = useState<
    Record<string, Record<string, boolean>>
  >({});
  const [missingRequiredError, setMissingRequiredError] = useState<string | null>(
    null
  );
  const [moveAssets, setMoveAssets] = useState<boolean>(false);
  const [suggestedByField, setSuggestedByField] = useState<
    Record<string, ScaffoldedEntry[]>
  >({});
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
  const activeScore = activePort ? scores?.ports[activePort.id] ?? null : null;
  const hwMatch =
    activeScore && env?.hardware_profile
      ? activeScore.by_hardware[env.hardware_profile] ?? null
      : null;

  const activeRequiredFiles: PortRequiredFile[] = useMemo(() => {
    if (!activePort) return [];
    if (activePort.required_files && activePort.required_files.length > 0) {
      return activePort.required_files;
    }
    if (activePort.asset_prompt) {
      const slug = activePort.platform.toLowerCase().replace(/\s+/g, "");
      return [
        {
          id: "primary_asset",
          label: activePort.asset_prompt.label,
          kind: activePort.asset_prompt.kind,
          default_dir: `$ROMS/${slug}`,
          extensions: activePort.asset_prompt.extensions,
          target_filename: activePort.asset_prompt.target_filename ?? null,
          required: activePort.asset_prompt.required,
          help_text: activePort.asset_prompt.help_text ?? null,
        },
      ];
    }
    return [];
  }, [activePort]);

  const activePortFiles = activePort ? portFiles[activePort.id] || {} : {};
  const activeAutoDetected = activePort
    ? autoDetectedByPort[activePort.id] || {}
    : {};

  useEffect(() => {
    setMissingRequiredError(null);
    if (!activePort) return;
    let active = true;
    api
      .detectPortRequiredFiles(activePort.id)
      .then((detected) => {
        if (!active || Object.keys(detected).length === 0) return;
        setPortFiles((prev) => {
          const existing = prev[activePort.id] || {};
          const merged = { ...existing };
          for (const [k, v] of Object.entries(detected)) {
            if (!merged[k]) merged[k] = v;
          }
          return { ...prev, [activePort.id]: merged };
        });
        setAutoDetectedByPort((prev) => {
          const flags: Record<string, boolean> = {};
          for (const k of Object.keys(detected)) flags[k] = true;
          return { ...prev, [activePort.id]: flags };
        });
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [activePort?.id]);

  // Populate inline selectable files/folders from scaffolded directories (no OS file browser needed)
  useEffect(() => {
    if (!activePort) {
      setSuggestedByField({});
      return;
    }
    let active = true;
    const loadAll = async () => {
      const next: Record<string, ScaffoldedEntry[]> = {};
      await Promise.all(
        activeRequiredFiles.map(async (rf) => {
          const isSwitchDir =
            activePort.platform === "Switch" &&
            rf.kind === "directory" &&
            rf.default_dir === "$ROMS/switch";
          try {
            const entries = await api.listScaffoldedEntries(
              rf.default_dir,
              isSwitchDir ? "any" : rf.kind,
              isSwitchDir ? ["nsp"] : rf.extensions
            );
            next[rf.id] = entries;
          } catch {
            next[rf.id] = [];
          }
        })
      );
      if (activePort.platform === "Switch") {
        try {
          next["__switch_nsp"] = await api.listScaffoldedEntries(
            "$ROMS/switch",
            "file",
            ["nsp"]
          );
        } catch {
          next["__switch_nsp"] = [];
        }
        try {
          next["__switch_keys"] = await api.listScaffoldedEntries(
            "$KEYS",
            "file",
            ["keys"]
          );
        } catch {
          next["__switch_keys"] = [];
        }
      }
      if (active) setSuggestedByField(next);
    };
    loadAll();
    return () => {
      active = false;
    };
  }, [activePort?.id, activeRequiredFiles]);

  const formatSize = (bytes: number) => {
    if (!bytes) return "";
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${bytes} B`;
  };

  const updatePortFileValue = (portId: string, fileId: string, value: string) => {
    setMissingRequiredError(null);
    setPortFiles((prev) => ({
      ...prev,
      [portId]: {
        ...(prev[portId] || {}),
        [fileId]: value,
      },
    }));
    setAutoDetectedByPort((prev) => ({
      ...prev,
      [portId]: {
        ...(prev[portId] || {}),
        [fileId]: false,
      },
    }));
  };

  const submitReportUrl = activePort
    ? `https://github.com/no5tyle/hand-compiled-catalog/issues/new?template=performance-report.yml&port_id=${encodeURIComponent(
        activePort.id
      )}&hardware=${encodeURIComponent(
        env?.hardware_profile || "Steam Deck LCD"
      )}&os=${encodeURIComponent(env?.distro_name || "Linux")}&title=${encodeURIComponent(
        `[Report] ${activePort.name} on ${env?.hardware_profile || "Linux"}`
      )}`
    : null;

  return (
    <div className="flex h-full flex-col gap-4 overflow-hidden">
      {/* Filter & Catalog Sync Bar (hidden in compact detail view for full-screen install UX) */}
      {!(isCompact && showDetail) && (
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
      )}

      {/* Master-Detail Layout (strictly two views on handheld/compact screens) */}
      <div
        className={`grid min-h-0 flex-1 gap-5 ${
          isCompact ? "grid-cols-1" : "grid-cols-12"
        }`}
      >
        {/* Left List (Browse View) */}
        {(!isCompact || !showDetail) && (
          <div
            className={`bp-scroll -m-1 flex min-h-0 flex-col gap-2 overflow-y-auto p-1 ${
              isCompact ? "col-span-1" : "col-span-4"
            }`}
          >
            {filteredPorts.map((port, idx) => {
              const focused = idx === safeIndex;
              const isInstalled = installedById.has(port.id);
              const portScore = scores?.ports[port.id];
              return (
                <button
                  key={port.id}
                  ref={(el) => {
                    listRefs.current[idx] = el;
                  }}
                  type="button"
                  onClick={() => {
                    onFocusIndex(idx);
                    if (isCompact) onSetShowDetail(true);
                  }}
                  className={`w-full rounded-xl border px-4 py-3 text-left transition ${
                    focused
                      ? "bp-focus border-blue-600 bg-white dark:border-blue-500 dark:bg-[#1b1e24]"
                      : "border-neutral-200 bg-white hover:border-neutral-300 dark:border-neutral-800 dark:bg-[#16181d] dark:hover:border-neutral-700"
                  }`}
                >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2.5">
                    {port.cover_art && (
                      <img
                        src={port.cover_art}
                        alt={port.name}
                        loading="lazy"
                        className="h-10 w-8 shrink-0 rounded border border-neutral-200 bg-neutral-100 object-cover dark:border-neutral-700 dark:bg-neutral-800"
                      />
                    )}
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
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
                      <p className="mt-0.5 truncate text-xs text-neutral-500 dark:text-neutral-400">
                        {port.game_title}
                      </p>
                    </div>
                  </div>
                  <div className="flex shrink-0 flex-col items-end gap-1">
                    <span className="rounded bg-neutral-100 px-2 py-0.5 text-[11px] font-medium text-neutral-600 dark:bg-neutral-800 dark:text-neutral-300">
                      {port.platform}
                    </span>
                    {portScore && (
                      <span
                        className={`rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase ${
                          TIER_STYLES[portScore.tier] || TIER_STYLES.silver
                        }`}
                      >
                        {portScore.tier}
                      </span>
                    )}
                  </div>
                </div>
              </button>
            );
          })}
          </div>
        )}

        {/* Right Detail Panel (Install View) */}
        {(!isCompact || showDetail) && (
        <div
          ref={detailContainerRef}
          className={`bp-scroll flex min-h-0 flex-col overflow-y-auto rounded-xl border border-neutral-200 bg-white p-4 sm:p-6 dark:border-neutral-800 dark:bg-[#16181d] ${
            isCompact ? "col-span-1" : "col-span-8"
          }`}
        >
          {isCompact && activePort && (
            <button
              type="button"
              onClick={() => onSetShowDetail(false)}
              className="mb-3 inline-flex w-fit items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              Back to Ports
            </button>
          )}
          {activePort ? (
            <div className="flex flex-1 flex-col gap-5">
              <div className="flex items-start gap-4 border-b border-neutral-200 pb-4 dark:border-neutral-800">
                {activePort.cover_art && (
                  <img
                    src={activePort.cover_art}
                    alt={activePort.name}
                    className="h-28 w-20 shrink-0 rounded-lg border border-neutral-200 bg-neutral-100 object-cover dark:border-neutral-700 dark:bg-neutral-800"
                  />
                )}
                <div className="min-w-0 flex-1">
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
              </div>

              {/* Community Performance Score Card */}
              <div className="rounded-lg border border-neutral-200 bg-neutral-50 p-4 dark:border-neutral-800 dark:bg-neutral-900/50">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span className="text-xs font-semibold text-neutral-800 dark:text-neutral-200">
                      Community Performance
                    </span>
                    {activeScore ? (
                      <span
                        className={`rounded px-2 py-0.5 text-[11px] font-semibold uppercase ${
                          TIER_STYLES[activeScore.tier] || TIER_STYLES.silver
                        }`}
                      >
                        {activeScore.tier} · {activeScore.score}/100
                      </span>
                    ) : (
                      <span className="rounded bg-neutral-200 px-2 py-0.5 text-[11px] font-medium text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                        No reports yet
                      </span>
                    )}
                  </div>

                  <div className="flex items-center gap-3 text-xs">
                    {scores?.portal_url && (
                      <a
                        href={scores.portal_url}
                        target="_blank"
                        rel="noreferrer"
                        className="inline-flex items-center gap-1 font-medium text-neutral-600 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-neutral-100"
                      >
                        Web DB
                        <ExternalLink className="h-3 w-3" />
                      </a>
                    )}
                    {submitReportUrl && (
                      <a
                        href={submitReportUrl}
                        target="_blank"
                        rel="noreferrer"
                        className="inline-flex items-center gap-1 font-medium text-blue-600 hover:underline dark:text-blue-400"
                      >
                        Submit Report
                      </a>
                    )}
                  </div>
                </div>

                {activeScore && (
                  <div className="mt-3 space-y-2.5">
                    <div className="grid grid-cols-3 gap-2 text-xs">
                      <div className="rounded-md border border-neutral-200 bg-white px-3 py-2 dark:border-neutral-800 dark:bg-[#16181d]">
                        <div className="text-[10px] uppercase text-neutral-500">
                          {hwMatch && env?.hardware_profile
                            ? env.hardware_profile
                            : "Avg FPS"}
                        </div>
                        <div className="mt-0.5 font-mono text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                          {(hwMatch?.avg_fps ?? activeScore.avg_fps)
                            ? `${hwMatch?.avg_fps ?? activeScore.avg_fps} FPS`
                            : "—"}
                        </div>
                      </div>
                      <div className="rounded-md border border-neutral-200 bg-white px-3 py-2 dark:border-neutral-800 dark:bg-[#16181d]">
                        <div className="text-[10px] uppercase text-neutral-500">
                          Avg TDP
                        </div>
                        <div className="mt-0.5 font-mono text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                          {(hwMatch?.avg_tdp_watts ?? activeScore.avg_tdp_watts)
                            ? `${hwMatch?.avg_tdp_watts ?? activeScore.avg_tdp_watts}W`
                            : "—"}
                        </div>
                      </div>
                      <div className="rounded-md border border-neutral-200 bg-white px-3 py-2 dark:border-neutral-800 dark:bg-[#16181d]">
                        <div className="text-[10px] uppercase text-neutral-500">
                          Reports
                        </div>
                        <div className="mt-0.5 font-mono text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                          {activeScore.report_count}
                        </div>
                      </div>
                    </div>

                    {activeScore.reports[0]?.notes && (
                      <p className="text-xs text-neutral-600 dark:text-neutral-400">
                        <span className="font-medium text-neutral-800 dark:text-neutral-200">
                          {activeScore.reports[0].hardware} ({activeScore.reports[0].os}):
                        </span>{" "}
                        {activeScore.reports[0].notes}
                      </p>
                    )}
                  </div>
                )}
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

              {/* Declared Dependencies & Preflight */}
              <DependencyPanel
                targetKind="port"
                entryId={activePort.id}
                dependencies={activePort.dependencies}
              />

              {/* Required & Optional User Files (defaulting to scaffolded $ROMS / $KEYS / $FIRMWARE / $BIOS folders) */}
              {activeRequiredFiles.length > 0 && (
                <div className="space-y-3">
                  {activeRequiredFiles.map((rf) => {
                    const val = activePortFiles[rf.id] ?? "";
                    const wasAutoDetected = Boolean(activeAutoDetected[rf.id] && val);
                    const supportsSwitchNsp =
                      activePort.platform === "Switch" &&
                      rf.kind === "directory" &&
                      rf.default_dir === "$ROMS/switch";
                    const nspSelected =
                      supportsSwitchNsp &&
                      val.trim().toLowerCase().endsWith(".nsp");
                    const hasDedicatedProdKeysField = activeRequiredFiles.some(
                      (f) => f.id === "prod_keys"
                    );
                    return (
                      <div key={rf.id} className="space-y-1.5">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <label
                            htmlFor={`port-file-${activePort.id}-${rf.id}`}
                            className="block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                          >
                            {supportsSwitchNsp ? `${rf.label} or .NSP` : rf.label}
                            {rf.required && (
                              <span className="ml-0.5 text-red-600 dark:text-red-400">
                                *
                              </span>
                            )}
                          </label>
                          <div className="flex items-center gap-1.5">
                            {wasAutoDetected && (
                              <span className="inline-flex items-center gap-1 rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] font-medium text-emerald-800 dark:bg-emerald-950/70 dark:text-emerald-300">
                                <CheckCircle2 className="h-3 w-3" />
                                Found in {rf.default_dir}
                              </span>
                            )}
                            <span className="rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-[10px] text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                              {rf.default_dir}
                            </span>
                          </div>
                        </div>
                        <div className="flex gap-2">
                          <input
                            id={`port-file-${activePort.id}-${rf.id}`}
                            value={val}
                            onChange={(e) =>
                              updatePortFileValue(
                                activePort.id,
                                rf.id,
                                e.target.value
                              )
                            }
                            placeholder={
                              rf.target_filename
                                ? `${rf.default_dir}/${rf.target_filename}`
                                : rf.kind === "directory"
                                ? `${rf.default_dir}/...`
                                : `${rf.default_dir}/file`
                            }
                            className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                          />
                          <button
                            type="button"
                            onClick={async () => {
                              const picked = await onPickAsset({
                                directory: rf.kind === "directory",
                                title: `Select ${rf.label}`,
                                extensions: rf.extensions,
                                defaultDirToken: rf.default_dir,
                              });
                              if (picked) {
                                updatePortFileValue(activePort.id, rf.id, picked);
                              }
                            }}
                            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                          >
                            <FolderSearch className="h-3.5 w-3.5" />
                            {supportsSwitchNsp ? "Folder" : "Browse"}
                          </button>
                          {supportsSwitchNsp && (
                            <button
                              type="button"
                              onClick={async () => {
                                const picked = await onPickAsset({
                                  directory: false,
                                  title: `Select Base .NSP for ${activePort.name}`,
                                  extensions: ["nsp"],
                                  defaultDirToken: "$ROMS/switch",
                                });
                                if (picked) {
                                  updatePortFileValue(activePort.id, rf.id, picked);
                                }
                              }}
                              className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                            >
                              <FileArchive className="h-3.5 w-3.5" />
                              Pick .NSP
                            </button>
                          )}
                        </div>
                        {rf.help_text && (
                          <p className="text-xs text-neutral-500 dark:text-neutral-400">
                            {supportsSwitchNsp
                              ? `${rf.help_text} Or pick a base .nsp file directly — Hand Compiled will extract it with hactool automatically.`
                              : rf.help_text}
                          </p>
                        )}

                        {(suggestedByField[rf.id] || []).length > 0 && (
                          <div className="flex flex-wrap gap-1.5 pt-0.5">
                            {(suggestedByField[rf.id] || []).map((entry) => {
                              const picked = val === entry.path;
                              return (
                                <button
                                  key={entry.path}
                                  type="button"
                                  onClick={() =>
                                    updatePortFileValue(
                                      activePort.id,
                                      rf.id,
                                      entry.path
                                    )
                                  }
                                  className={`inline-flex max-w-full items-center gap-1.5 rounded-md border px-2.5 py-1 text-[11px] font-medium transition ${
                                    picked
                                      ? "border-blue-600 bg-blue-600 text-white dark:border-blue-500 dark:bg-blue-500"
                                      : "border-neutral-300 bg-white text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-200 dark:hover:bg-neutral-800"
                                  }`}
                                >
                                  {entry.is_dir ? (
                                    <Folder className="h-3 w-3 shrink-0" />
                                  ) : (
                                    <FileArchive className="h-3 w-3 shrink-0" />
                                  )}
                                  <span className="truncate">{entry.name}</span>
                                  {!entry.is_dir && entry.size_bytes > 0 && (
                                    <span
                                      className={`shrink-0 text-[10px] ${
                                        picked
                                          ? "text-blue-100"
                                          : "text-neutral-400 dark:text-neutral-500"
                                      }`}
                                    >
                                      {formatSize(entry.size_bytes)}
                                    </span>
                                  )}
                                </button>
                              );
                            })}
                          </div>
                        )}

                        {nspSelected && (
                          <div className="mt-2 space-y-2.5 rounded-lg border border-blue-200 bg-blue-50/50 p-3.5 dark:border-blue-900/60 dark:bg-blue-950/20">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                              <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-blue-900 dark:text-blue-200">
                                <FileArchive className="h-3.5 w-3.5" />
                                Automatic .NSP Extraction (requires hactool)
                              </span>
                              <span className="text-[11px] text-blue-700 dark:text-blue-300">
                                Temporary .nca files cleaned up automatically
                              </span>
                            </div>

                            <div className="space-y-1">
                              <div className="flex items-center justify-between gap-2">
                                <label
                                  htmlFor={`port-file-${activePort.id}-update_nsp`}
                                  className="block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                                >
                                  Update .NSP (optional)
                                </label>
                                <span className="rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-[10px] text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                                  $ROMS/switch
                                </span>
                              </div>
                              <div className="flex gap-2">
                                <input
                                  id={`port-file-${activePort.id}-update_nsp`}
                                  value={activePortFiles["update_nsp"] ?? ""}
                                  onChange={(e) =>
                                    updatePortFileValue(
                                      activePort.id,
                                      "update_nsp",
                                      e.target.value
                                    )
                                  }
                                  placeholder="Optional update .nsp to merge via --basenca"
                                  className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                                />
                                <button
                                  type="button"
                                  onClick={async () => {
                                    const picked = await onPickAsset({
                                      directory: false,
                                      title: `Select Update .NSP for ${activePort.name}`,
                                      extensions: ["nsp"],
                                      defaultDirToken: "$ROMS/switch",
                                    });
                                    if (picked) {
                                      updatePortFileValue(
                                        activePort.id,
                                        "update_nsp",
                                        picked
                                      );
                                    }
                                  }}
                                  className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                                >
                                  <FolderSearch className="h-3.5 w-3.5" />
                                  Browse
                                </button>
                              </div>
                              {(suggestedByField["__switch_nsp"] || []).length > 0 && (
                                <div className="flex flex-wrap gap-1.5 pt-0.5">
                                  {(suggestedByField["__switch_nsp"] || []).map((entry) => {
                                    const picked = (activePortFiles["update_nsp"] ?? "") === entry.path;
                                    return (
                                      <button
                                        key={entry.path}
                                        type="button"
                                        onClick={() =>
                                          updatePortFileValue(
                                            activePort.id,
                                            "update_nsp",
                                            entry.path
                                          )
                                        }
                                        className={`inline-flex max-w-full items-center gap-1.5 rounded-md border px-2 py-0.5 text-[11px] font-medium transition ${
                                          picked
                                            ? "border-blue-600 bg-blue-600 text-white dark:border-blue-500 dark:bg-blue-500"
                                            : "border-neutral-300 bg-white text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-200 dark:hover:bg-neutral-800"
                                        }`}
                                      >
                                        <FileArchive className="h-3 w-3 shrink-0" />
                                        <span className="truncate">{entry.name}</span>
                                      </button>
                                    );
                                  })}
                                </div>
                              )}
                            </div>

                            {!hasDedicatedProdKeysField && (
                              <div className="space-y-1">
                                <div className="flex items-center justify-between gap-2">
                                  <label
                                    htmlFor={`port-file-${activePort.id}-prod_keys`}
                                    className="inline-flex items-center gap-1 text-xs font-medium text-neutral-700 dark:text-neutral-300"
                                  >
                                    <KeyRound className="h-3 w-3" />
                                    Switch prod.keys
                                  </label>
                                  <span className="rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-[10px] text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                                    $KEYS
                                  </span>
                                </div>
                                <div className="flex gap-2">
                                  <input
                                    id={`port-file-${activePort.id}-prod_keys`}
                                    value={activePortFiles["prod_keys"] ?? ""}
                                    onChange={(e) =>
                                      updatePortFileValue(
                                        activePort.id,
                                        "prod_keys",
                                        e.target.value
                                      )
                                    }
                                    placeholder="~/HandCompiled/keys/prod.keys"
                                    className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                                  />
                                  <button
                                    type="button"
                                    onClick={async () => {
                                      const picked = await onPickAsset({
                                        directory: false,
                                        title: "Select Switch prod.keys",
                                        extensions: ["keys"],
                                        defaultDirToken: "$KEYS",
                                      });
                                      if (picked) {
                                        updatePortFileValue(
                                          activePort.id,
                                          "prod_keys",
                                          picked
                                        );
                                      }
                                    }}
                                    className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                                  >
                                    <FolderSearch className="h-3.5 w-3.5" />
                                    Browse
                                  </button>
                                </div>
                                {(suggestedByField["__switch_keys"] || []).length > 0 && (
                                  <div className="flex flex-wrap gap-1.5 pt-0.5">
                                    {(suggestedByField["__switch_keys"] || []).map((entry) => {
                                      const picked = (activePortFiles["prod_keys"] ?? "") === entry.path;
                                      return (
                                        <button
                                          key={entry.path}
                                          type="button"
                                          onClick={() =>
                                            updatePortFileValue(
                                              activePort.id,
                                              "prod_keys",
                                              entry.path
                                            )
                                          }
                                          className={`inline-flex max-w-full items-center gap-1.5 rounded-md border px-2 py-0.5 text-[11px] font-medium transition ${
                                            picked
                                              ? "border-blue-600 bg-blue-600 text-white dark:border-blue-500 dark:bg-blue-500"
                                              : "border-neutral-300 bg-white text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-200 dark:hover:bg-neutral-800"
                                          }`}
                                        >
                                          <KeyRound className="h-3 w-3 shrink-0" />
                                          <span className="truncate">{entry.name}</span>
                                        </button>
                                      );
                                    })}
                                  </div>
                                )}
                              </div>
                            )}
                          </div>
                        )}
                      </div>
                    );
                  })}

                  {missingRequiredError && (
                    <p className="text-xs font-medium text-red-700 dark:text-red-400">
                      {missingRequiredError}
                    </p>
                  )}

                  {activePort.install.strategy !== "build_recipe" &&
                    activeRequiredFiles.some((rf) => rf.kind === "file") && (
                      <label className="flex cursor-pointer items-start gap-2.5 border-t border-neutral-200 pt-3 text-xs text-neutral-700 dark:border-neutral-800 dark:text-neutral-300">
                        <input
                          type="checkbox"
                          checked={moveAssets}
                          onChange={(e) => setMoveAssets(e.target.checked)}
                          className="mt-0.5 h-3.5 w-3.5 rounded border-neutral-300 text-blue-600 focus:ring-blue-500 dark:border-neutral-600 dark:bg-neutral-900"
                        />
                        <span>
                          <span className="font-medium text-neutral-900 dark:text-neutral-100">
                            Move files instead of copying
                          </span>{" "}
                          <span className="text-neutral-500 dark:text-neutral-400">
                            (avoids duplicating large ISOs — removes the original after moving)
                          </span>
                        </span>
                      </label>
                    )}
                </div>
              )}

              <div className="rounded-lg border border-neutral-200 bg-neutral-50 p-3.5 text-xs text-neutral-600 dark:border-neutral-800 dark:bg-neutral-900/50 dark:text-neutral-400">
                Hand Compiled{" "}
                {activePort.install.strategy === "build_recipe"
                  ? "builds from the official upstream repository at"
                  : "downloads the official upstream Linux release directly from"}{" "}
                <span className="font-mono text-neutral-800 dark:text-neutral-200">
                  {activePort.repo_url.replace("https://github.com/", "")}
                </span>
                , generates <code className="font-mono">recomplauncher.json</code>, and registers it in your Library. Clicking Browse opens the default scaffolded folder, and you can navigate anywhere else.
              </div>

              <div className="mt-auto flex flex-wrap items-center gap-2.5 pt-2">
                <button
                  type="button"
                  data-ports-install="true"
                  onClick={() => {
                    const missing = activeRequiredFiles.filter(
                      (rf) => rf.required && !(activePortFiles[rf.id] || "").trim()
                    );
                    if (missing.length > 0) {
                      setMissingRequiredError(
                        `Please select required file(s): ${missing
                          .map((m) => m.label)
                          .join(", ")}`
                      );
                      return;
                    }
                    const cleanedFiles: Record<string, string> = {};
                    for (const [k, v] of Object.entries(activePortFiles)) {
                      if (v.trim()) cleanedFiles[k] = v.trim();
                    }
                    const primary =
                      activeRequiredFiles[0]
                        ? cleanedFiles[activeRequiredFiles[0].id]
                        : undefined;
                    onInstallPort(
                      activePort,
                      primary,
                      cleanedFiles,
                      activePort.install.strategy !== "build_recipe" && moveAssets
                    );
                  }}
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
        )}
      </div>
    </div>
  );
};
