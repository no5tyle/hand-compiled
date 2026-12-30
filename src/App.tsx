import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Cpu,
  Download,
  ExternalLink,
  Gamepad2,
  Maximize2,
  Moon,
  RotateCcw,
  Settings,
  Sun,
  Terminal,
  X,
} from "lucide-react";
import { api } from "./lib/tauri";
import { useGamepad, type GamepadAction } from "./hooks/useGamepad";
import { ControllerFooter } from "./components/ControllerFooter";
import { LibraryView } from "./components/LibraryView";
import { PortsView } from "./components/PortsView";
import { RecompilersView } from "./components/RecompilersView";
import { ConsoleView } from "./components/ConsoleView";
import { SettingsView } from "./components/SettingsView";
import type {
  ActiveTab,
  CompiledTargetMetadata,
  GamePortRecipe,
  JobFinishedEvent,
  JobLogEvent,
  JobStartedEvent,
  LauncherConfig,
  MmapStatus,
  RecompManifest,
  ScaffoldedDirectories,
  ScoresCatalog,
  SettingsSection,
  SteamUserProfile,
  SystemEnvironment,
  ToolInstallStatus,
  UpdateChannelOption,
  UpdateCheckResult,
  UpdateProgressEvent,
} from "./types";

const TABS: Array<{ id: ActiveTab; label: string; icon: React.ReactNode }> = [
  { id: "library", label: "Library", icon: <Gamepad2 className="h-4 w-4" /> },
  { id: "ports", label: "Ports", icon: <Download className="h-4 w-4" /> },
  { id: "recompilers", label: "Recompilers", icon: <Cpu className="h-4 w-4" /> },
  { id: "console", label: "Console", icon: <Terminal className="h-4 w-4" /> },
  { id: "settings", label: "Settings", icon: <Settings className="h-4 w-4" /> },
];

interface ToastMessage {
  id: number;
  tone: "success" | "error" | "info";
  text: string;
}

export default function App() {
  const [activeTab, setActiveTab] = useState<ActiveTab>("library");
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("general");
  const [selectedPlatform, setSelectedPlatform] = useState<string>("All");
  const [selectedPortPlatform, setSelectedPortPlatform] = useState<string>("All");

  const [config, setConfig] = useState<LauncherConfig | null>(null);
  const [userDirs, setUserDirs] = useState<ScaffoldedDirectories | null>(null);
  const [env, setEnv] = useState<SystemEnvironment | null>(null);
  const [mmap, setMmap] = useState<MmapStatus | null>(null);
  const [library, setLibrary] = useState<RecompManifest[]>([]);
  const [ports, setPorts] = useState<GamePortRecipe[]>([]);
  const [portScores, setPortScores] = useState<ScoresCatalog | null>(null);
  const [toolStatuses, setToolStatuses] = useState<
    Record<string, ToolInstallStatus>
  >({});
  const [steamProfiles, setSteamProfiles] = useState<SteamUserProfile[]>([]);
  const [fetchingArtworkId, setFetchingArtworkId] = useState<string | null>(
    null
  );
  const [syncingCatalog, setSyncingCatalog] = useState<boolean>(false);
  const [resolvedDark, setResolvedDark] = useState<boolean>(false);

  const [libraryFocus, setLibraryFocus] = useState(0);
  const [portFocus, setPortFocus] = useState(0);
  const [recompilerFocus, setRecompilerFocus] = useState(0);
  const [portsShowDetail, setPortsShowDetail] = useState(false);
  const [isNarrowViewport, setIsNarrowViewport] = useState(() =>
    typeof window !== "undefined"
      ? window.matchMedia("(max-width: 1320px)").matches
      : false
  );
  const portsDetailRef = React.useRef<HTMLDivElement | null>(null);
  const [settingsPane, setSettingsPane] = useState<"nav" | "content">("nav");
  const settingsContentRef = React.useRef<HTMLDivElement | null>(null);

  const [toolInputs, setToolInputs] = useState<
    Record<string, Record<string, string>>
  >({});
  const [selectedTargetByTool, setSelectedTargetByTool] = useState<
    Record<string, CompiledTargetMetadata>
  >({});

  const [currentJob, setCurrentJob] = useState<JobStartedEvent | null>(null);
  const [lastFinished, setLastFinished] = useState<JobFinishedEvent | null>(null);
  const [logs, setLogs] = useState<JobLogEvent[]>([]);
  const [isRunning, setIsRunning] = useState(false);
  const [autoSaveLogs, setAutoSaveLogs] = useState(false);
  const [fixingMmap, setFixingMmap] = useState(false);
  const [toast, setToast] = useState<ToastMessage | null>(null);

  const [appVersion, setAppVersion] = useState("v0.1.0");
  const [updateChannels, setUpdateChannels] = useState<UpdateChannelOption[]>([]);
  const [loadingChannels, setLoadingChannels] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateReadyToRestart, setUpdateReadyToRestart] = useState(false);
  const [updateBannerDismissed, setUpdateBannerDismissed] = useState(false);
  const launchUpdateCheckedRef = React.useRef(false);

  const notify = useCallback(
    (text: string, tone: ToastMessage["tone"] = "info") => {
      const id = Date.now();
      setToast({ id, text, tone });
      setTimeout(() => {
        setToast((curr) => (curr?.id === id ? null : curr));
      }, 4200);
    },
    []
  );

  // Synchronize light / dark / system theme class on <html>
  useEffect(() => {
    const pref = config?.theme ?? "light";
    const mq = window.matchMedia("(prefers-color-scheme: dark)");

    const apply = () => {
      const isDark = pref === "dark" || (pref === "system" && mq.matches);
      document.documentElement.classList.toggle("dark", isDark);
      setResolvedDark(isDark);
    };

    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [config?.theme]);

  // Track compact/handheld viewport width (covers Steam Deck 1280x800 and 1120x700)
  useEffect(() => {
    const mq = window.matchMedia("(max-width: 1320px)");
    const sync = () => setIsNarrowViewport(mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  }, []);

  const isCompact = useMemo(() => {
    const hw = env?.hardware_profile ?? "";
    const isHandheldHw = /steam deck|rog ally|legion go|handheld/i.test(hw);
    return isNarrowViewport || Boolean(env?.is_steam_gaming_mode) || isHandheldHw;
  }, [env?.hardware_profile, env?.is_steam_gaming_mode, isNarrowViewport]);

  // Touch drag-to-scroll fallback for Linux WebKitGTK / Gamescope touch emulation
  useEffect(() => {
    let activeEl: HTMLElement | null = null;
    let startY = 0;
    let startScrollTop = 0;
    let dragging = false;
    let movedNative = false;
    let lastObservedScrollTop = 0;
    let suppressClickUntil = 0;

    const findScrollable = (target: EventTarget | null): HTMLElement | null => {
      let node = target instanceof HTMLElement ? target : null;
      while (node) {
        if (
          node.classList.contains("bp-scroll") &&
          node.scrollHeight > node.clientHeight + 2
        ) {
          return node;
        }
        node = node.parentElement;
      }
      return null;
    };

    const onPointerDown = (e: PointerEvent) => {
      if (e.pointerType !== "touch") return;
      const el = findScrollable(e.target);
      if (!el) return;
      activeEl = el;
      startY = e.clientY;
      startScrollTop = el.scrollTop;
      lastObservedScrollTop = el.scrollTop;
      dragging = false;
      movedNative = false;
    };

    const onPointerMove = (e: PointerEvent) => {
      if (!activeEl || e.pointerType !== "touch") return;
      const dy = e.clientY - startY;
      if (!dragging && Math.abs(dy) > 8) {
        dragging = true;
      }
      if (dragging) {
        // If native touch scrolling already moved scrollTop, don't double-scroll
        if (activeEl.scrollTop !== lastObservedScrollTop) {
          movedNative = true;
          lastObservedScrollTop = activeEl.scrollTop;
          return;
        }
        if (!movedNative) {
          activeEl.scrollTop = startScrollTop - dy;
          lastObservedScrollTop = activeEl.scrollTop;
        }
      }
    };

    const onPointerUp = (e: PointerEvent) => {
      if (e.pointerType !== "touch") return;
      if (dragging) {
        suppressClickUntil = performance.now() + 260;
      }
      activeEl = null;
      dragging = false;
    };

    const onClickCapture = (e: MouseEvent) => {
      if (performance.now() < suppressClickUntil) {
        e.preventDefault();
        e.stopPropagation();
      }
    };

    window.addEventListener("pointerdown", onPointerDown, { passive: true });
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    window.addEventListener("pointerup", onPointerUp, { passive: true });
    window.addEventListener("pointercancel", onPointerUp, { passive: true });
    window.addEventListener("click", onClickCapture, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerUp);
      window.removeEventListener("click", onClickCapture, true);
    };
  }, []);

  const standaloneGames = useMemo(
    () => library.filter((m) => m.mode === "standalone"),
    [library]
  );
  const cliRecompilers = useMemo(
    () => library.filter((m) => m.mode === "cli_recompiler"),
    [library]
  );
  const visibleTabs = useMemo(
    () =>
      cliRecompilers.length > 0
        ? TABS
        : TABS.filter((t) => t.id !== "recompilers"),
    [cliRecompilers.length]
  );

  useEffect(() => {
    if (activeTab === "recompilers" && cliRecompilers.length === 0) {
      setActiveTab("ports");
    }
    if (activeTab !== "settings") {
      setSettingsPane("nav");
    }
  }, [activeTab, cliRecompilers.length]);
  const filteredRecompilers = useMemo(
    () =>
      selectedPlatform === "All"
        ? cliRecompilers
        : cliRecompilers.filter((m) => m.platform === selectedPlatform),
    [cliRecompilers, selectedPlatform]
  );

  const filteredPorts = useMemo(
    () =>
      selectedPortPlatform === "All"
        ? ports
        : ports.filter((p) => p.platform === selectedPortPlatform),
    [ports, selectedPortPlatform]
  );

  const refreshSystem = useCallback(async () => {
    const [
      cfg,
      dirs,
      sysEnv,
      mmapRes,
      lib,
      portList,
      scoresData,
      statuses,
      profiles,
      ver,
    ] = await Promise.all([
      api.getConfig(),
      api.getUserDirectories(),
      api.getSystemEnvironment(),
      api.getMmapStatus(),
      api.getLibrary(),
      api.getGamePorts(),
      api.getPortScores(),
      api.getToolStatuses(),
      api.getSteamProfiles(),
      api.getAppVersion(),
    ]);
    setConfig(cfg);
    setUserDirs(dirs);
    setEnv(sysEnv);
    setMmap(mmapRes);
    setLibrary(lib);
    setPorts(portList);
    setPortScores(scoresData);
    setToolStatuses(statuses);
    setSteamProfiles(profiles);
    setAppVersion(ver);
  }, []);

  const handleRefreshChannels = useCallback(async () => {
    setLoadingChannels(true);
    try {
      const channels = await api.listAppUpdateChannels();
      setUpdateChannels(channels);
    } catch {
      // Keep existing channel list if offline
    } finally {
      setLoadingChannels(false);
    }
  }, []);

  const handleCheckForUpdates = useCallback(
    async (silent = false, channelOverride?: string) => {
      setCheckingUpdate(true);
      try {
        const res = await api.checkAppUpdate(
          channelOverride ?? config?.update_channel ?? "main"
        );
        setUpdateInfo(res);
        setAppVersion(res.current_version);
        if (res.update_available) {
          setUpdateBannerDismissed(false);
          if (!silent) {
            notify(
              `Update available on '${res.channel || "main"}': ${res.latest_version} (installed: ${res.current_version}).`,
              "info"
            );
          }
        } else if (!silent) {
          notify(
            `Hand Compiled ${res.current_version} is up to date on '${res.channel || "main"}'.`,
            "success"
          );
        }
      } catch (err) {
        if (!silent) {
          notify(String(err), "error");
        }
      } finally {
        setCheckingUpdate(false);
      }
    },
    [config?.update_channel, notify]
  );

  const handleSelectUpdateChannel = useCallback(
    async (nextChannel: string) => {
      if (!config) return;
      const updatedCfg = { ...config, update_channel: nextChannel };
      try {
        const saved = await api.updateConfig(updatedCfg);
        setConfig(saved);
        setUpdateReadyToRestart(false);
        await handleCheckForUpdates(false, nextChannel);
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [config, handleCheckForUpdates, notify]
  );

  const handleInstallUpdate = useCallback(async () => {
    if (!updateInfo) return;
    setInstallingUpdate(true);
    setUpdateProgress({
      stage: "downloading",
      downloaded_bytes: 0,
      total_bytes: updateInfo.asset_size ?? null,
      percent: 0,
      message: `Downloading ${updateInfo.latest_version}...`,
    });
    try {
      const result = await api.installAppUpdate(updateInfo);
      setUpdateReadyToRestart(true);
      notify(
        `Installed Hand Compiled ${result.installed_version}${
          result.checksum_verified ? " (SHA-256 verified)" : ""
        }. Restart to launch the update.`,
        "success"
      );
    } catch (err) {
      notify(String(err), "error");
      setUpdateProgress(null);
    } finally {
      setInstallingUpdate(false);
    }
  }, [updateInfo, notify]);

  const handleRelaunchApp = useCallback(async () => {
    try {
      await api.relaunchApp();
    } catch (err) {
      notify(String(err), "error");
    }
  }, [notify]);

  useEffect(() => {
    if (!config || launchUpdateCheckedRef.current) return;
    launchUpdateCheckedRef.current = true;
    handleRefreshChannels();
    if (config.check_updates_on_launch !== false) {
      handleCheckForUpdates(true, config.update_channel || "main");
    }
  }, [config, handleCheckForUpdates, handleRefreshChannels]);

  useEffect(() => {
    let active = true;
    let cleanup: (() => void) | undefined;
    api
      .subscribeUpdateProgress((ev) => {
        if (active) setUpdateProgress(ev);
      })
      .then((unsub) => {
        if (!active) unsub();
        else cleanup = unsub;
      });
    return () => {
      active = false;
      cleanup?.();
    };
  }, []);

  useEffect(() => {
    refreshSystem().catch((err) => notify(String(err), "error"));
  }, [refreshSystem, notify]);

  useEffect(() => {
    let active = true;
    let cleanup: (() => void) | undefined;
    let pendingLogs: JobLogEvent[] = [];
    let flushTimer: number | null = null;

    const flushLogs = () => {
      flushTimer = null;
      if (!active || pendingLogs.length === 0) return;
      const batch = pendingLogs;
      pendingLogs = [];
      setLogs((prev) => {
        const next = prev.concat(batch);
        return next.length > 1500 ? next.slice(next.length - 1500) : next;
      });
    };

    api
      .subscribeJobEvents({
        onStarted: (ev) => {
          pendingLogs = [];
          if (flushTimer !== null) {
            window.clearTimeout(flushTimer);
            flushTimer = null;
          }
          setCurrentJob(ev);
          setLastFinished(null);
          setLogs([]);
          setIsRunning(true);
        },
        onLog: (ev) => {
          pendingLogs.push(ev);
          if (pendingLogs.length > 1500) {
            pendingLogs = pendingLogs.slice(pendingLogs.length - 1500);
          }
          if (flushTimer === null) {
            flushTimer = window.setTimeout(flushLogs, 100);
          }
        },
        onFinished: (ev) => {
          if (flushTimer !== null) {
            window.clearTimeout(flushTimer);
            flushTimer = null;
          }
          flushLogs();
          setLastFinished(ev);
          setIsRunning(false);
          api.getToolStatuses().then(setToolStatuses).catch(() => {});
          if (ev.success) {
            if (ev.registered_manifest) {
              notify(
                `Built and added '${ev.registered_manifest.name}' to Library.`,
                "success"
              );
            } else {
              notify("Completed successfully.", "success");
            }
          } else if (ev.cancelled) {
            notify("Job cancelled.", "info");
          } else {
            notify(`Process exited with code ${ev.exit_code ?? "error"}.`, "error");
          }
        },
        onLibraryUpdated: (entries) => {
          setLibrary(entries);
        },
      })
      .then((unsub) => {
        if (!active) unsub();
        else cleanup = unsub;
      });
    return () => {
      active = false;
      cleanup?.();
    };
  }, [notify]);

  const handleUpdateConfig = useCallback(async (next: LauncherConfig) => {
    const saved = await api.updateConfig(next);
    setConfig(saved);
    const [dirs, sysEnv, profiles] = await Promise.all([
      api.getUserDirectories(),
      api.getSystemEnvironment(),
      api.getSteamProfiles(),
    ]);
    setUserDirs(dirs);
    setEnv(sysEnv);
    setSteamProfiles(profiles);
  }, []);

  const handleQuickToggleTheme = useCallback(() => {
    if (!config) return;
    handleUpdateConfig({
      ...config,
      theme: resolvedDark ? "light" : "dark",
    });
  }, [config, resolvedDark, handleUpdateConfig]);

  const handleUpdateToolInput = useCallback(
    (toolId: string, key: string, value: string) => {
      setToolInputs((prev) => ({
        ...prev,
        [toolId]: {
          ...(prev[toolId] || {}),
          [key]: value,
        },
      }));
    },
    []
  );

  const handleLaunchGame = useCallback(
    async (game: RecompManifest) => {
      try {
        await api.launchStandalone(game.id);
        setActiveTab("console");
        notify(`Launched ${game.name}`, "success");
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [notify]
  );

  const handleUpdateInstalledRecomp = useCallback(
    async (game: RecompManifest) => {
      try {
        await api.updateInstalledRecomp(game.id);
        setActiveTab("console");
        notify(`Updating ${game.name} in place...`, "info");
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [notify]
  );

  const handleUpdateToolTarget = useCallback(
    (toolId: string, target: CompiledTargetMetadata | null) => {
      setSelectedTargetByTool((prev) => {
        if (!target) {
          const next = { ...prev };
          delete next[toolId];
          return next;
        }
        return { ...prev, [toolId]: target };
      });
    },
    []
  );

  const handleRunRecompiler = useCallback(
    async (tool: RecompManifest) => {
      const values = toolInputs[tool.id] || {};
      const target = selectedTargetByTool[tool.id] || null;
      try {
        await api.runRecompiler(tool.id, values, target);
        setActiveTab("console");
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [toolInputs, selectedTargetByTool, notify]
  );

  const handleInstallTool = useCallback(
    async (tool: RecompManifest) => {
      try {
        await api.installRecompilerTool(tool.id);
        setActiveTab("console");
        notify(`Installing ${tool.name}...`, "info");
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [notify]
  );

  const handleSyncCatalog = useCallback(async () => {
    setSyncingCatalog(true);
    try {
      const res = await api.syncRecompilerCatalog();
      setLibrary(res.updated_library);
      setPorts(res.updated_ports);
      setPortScores(res.updated_scores);
      const statuses = await api.getToolStatuses();
      setToolStatuses(statuses);
      notify(
        `Synced ${res.recompiler_count} recompilers and ${res.port_count} game ports from catalog.`,
        "success"
      );
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setSyncingCatalog(false);
    }
  }, [notify]);

  const handleExportJobLog = useCallback(async (): Promise<string | null> => {
    try {
      const formattedLines = logs.map(
        (l) => `[${l.timestamp.slice(11, 19)}] [${l.stream}] ${l.line}`
      );
      const res = await api.exportJobLog({
        manifest_id: currentJob?.manifest_id || lastFinished?.manifest_id || "hand-compiled",
        title: currentJob?.title || "Build Console",
        command_preview: currentJob?.command_preview || "",
        via_distrobox: Boolean(currentJob?.via_distrobox),
        container: currentJob?.container ?? null,
        exit_code: lastFinished?.exit_code ?? null,
        duration_ms: lastFinished?.duration_ms ?? null,
        lines: formattedLines,
      });
      notify(`Saved PR log (${res.line_count} lines) to ${res.file_path}`, "success");
      return res.file_path;
    } catch (err) {
      notify(String(err), "error");
      return null;
    }
  }, [logs, currentJob, lastFinished, notify]);

  useEffect(() => {
    if (!autoSaveLogs || isRunning || !lastFinished || logs.length === 0) return;
    handleExportJobLog();
    // Only auto-export once per finished job
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lastFinished?.job_id, autoSaveLogs]);

  const handleInstallPort = useCallback(
    async (
      recipe: GamePortRecipe,
      userAssetPath?: string,
      userFiles?: Record<string, string>,
      moveFiles?: boolean
    ) => {
      try {
        await api.installPortRecipe(
          recipe.id,
          userAssetPath,
          userFiles,
          moveFiles
        );
        setActiveTab("console");
        notify(`Installing ${recipe.name}...`, "info");
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [notify]
  );

  const handleFetchArtwork = useCallback(
    async (game: RecompManifest) => {
      setFetchingArtworkId(game.id);
      try {
        const res = await api.fetchGameArtwork(
          game.id,
          game.game_title || game.name,
          true
        );
        const updatedLib = await api.getLibrary();
        setLibrary(updatedLib);
        const gridNote =
          res.steam_grid_files_written.length > 0
            ? ` and wrote ${res.steam_grid_files_written.length} Steam Grid images`
            : "";
        notify(`Fetched SteamGridDB artwork for '${res.game_name}'${gridNote}.`, "success");
      } catch (err) {
        notify(String(err), "error");
      } finally {
        setFetchingArtworkId(null);
      }
    },
    [notify]
  );

  const handleInjectSteam = useCallback(
    async (params: {
      appName: string;
      exePath: string;
      startDir?: string | null;
      iconPath?: string | null;
      coverArtPath?: string | null;
      wideArtPath?: string | null;
      heroArtPath?: string | null;
      logoArtPath?: string | null;
      launchOptions?: string | null;
      tags?: string[];
    }) => {
      try {
        const targetIds =
          config?.preferred_steam_user_ids &&
          config.preferred_steam_user_ids.length > 0
            ? config.preferred_steam_user_ids
            : [config?.preferred_steam_user_id ?? null];

        let updatedCount = 0;
        let addedCount = 0;
        let artCount = 0;
        for (const uid of targetIds) {
          const res = await api.injectSteamShortcut({
            app_name: params.appName,
            exe_path: params.exePath,
            start_dir: params.startDir ?? null,
            icon_path: params.iconPath ?? null,
            cover_art_path: params.coverArtPath ?? null,
            wide_art_path: params.wideArtPath ?? null,
            hero_art_path: params.heroArtPath ?? null,
            logo_art_path: params.logoArtPath ?? null,
            launch_options: params.launchOptions ?? null,
            tags: params.tags ?? ["Recomp"],
            steam_user_id: uid,
          });
          if (res.updated_existing) updatedCount += 1;
          else addedCount += 1;
          artCount = Math.max(artCount, res.grid_artwork_written.length);
        }
        const artSuffix =
          artCount > 0 ? ` + ${artCount} Grid image(s)` : "";
        const verb =
          targetIds.length > 1
            ? `Synced (${addedCount} added, ${updatedCount} updated across ${targetIds.length} accounts)`
            : updatedCount > 0
            ? "Updated"
            : "Added";
        notify(
          `${verb} '${params.appName}' in Steam shortcuts.vdf${artSuffix}.`,
          "success"
        );
      } catch (err) {
        notify(String(err), "error");
      }
    },
    [config, notify]
  );

  const injectManifestToSteam = useCallback(
    (game: RecompManifest, fallbackExePath?: string) => {
      const exePath = game.standalone?.binary_path || fallbackExePath;
      if (!exePath) return;
      handleInjectSteam({
        appName: game.name,
        exePath,
        startDir: game.standalone?.working_dir,
        iconPath: game.icon,
        coverArtPath: game.cover_art,
        heroArtPath: game.hero_art,
        logoArtPath: game.logo_art,
        launchOptions: game.standalone?.launch_args?.join(" ") || null,
        tags: game.tags,
      });
    },
    [handleInjectSteam]
  );

  const handleFixMmap = useCallback(async () => {
    setFixingMmap(true);
    try {
      const res = await api.fixMmapMinAddr();
      setMmap(res.updated_status);
      if (res.success) {
        notify("Enabled and persisted vm.mmap_min_addr = 0.", "success");
      } else {
        notify(res.stderr || "Could not apply sysctl setting.", "error");
      }
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setFixingMmap(false);
    }
  }, [notify]);

  const handleImportManifest = useCallback(async () => {
    const picked = await api.pickPath({
      directory: false,
      title: "Select recomplauncher.json manifest",
      filters: [{ name: "Recomp Manifest", extensions: ["json"] }],
    });
    if (!picked) return;
    try {
      const updated = await api.importManifestFile(picked);
      setLibrary(updated);
      notify(`Imported ${picked}`, "success");
    } catch (err) {
      notify(String(err), "error");
    }
  }, [notify]);

  const handleGamepadAction = useCallback(
    (action: GamepadAction) => {
      if (action === "TAB_NEXT" || action === "TAB_PREV") {
        const idx = Math.max(
          0,
          visibleTabs.findIndex((t) => t.id === activeTab)
        );
        const nextIdx =
          action === "TAB_NEXT"
            ? (idx + 1) % visibleTabs.length
            : (idx - 1 + visibleTabs.length) % visibleTabs.length;
        setActiveTab(visibleTabs[nextIdx].id);
        return;
      }

      if (action === "START") {
        api.toggleFullscreen().catch(() => {});
        return;
      }

      if (activeTab === "library") {
        const count = standaloneGames.length;
        if (count === 0) return;
        if (action === "RIGHT" || action === "DOWN") {
          setLibraryFocus((i) => (i + 1) % count);
        } else if (action === "LEFT" || action === "UP") {
          setLibraryFocus((i) => (i - 1 + count) % count);
        } else if (action === "CONFIRM") {
          const game = standaloneGames[libraryFocus];
          if (game) handleLaunchGame(game);
        } else if (action === "SECONDARY") {
          const game = standaloneGames[libraryFocus];
          if (game?.standalone) {
            injectManifestToSteam(game);
          }
        }
      } else if (activeTab === "ports") {
        if (isCompact && portsShowDetail) {
          const panel = portsDetailRef.current;
          if (action === "BACK") {
            setPortsShowDetail(false);
            return;
          }
          if (action === "SECONDARY") {
            const installBtn = panel?.querySelector<HTMLButtonElement>(
              "[data-ports-install='true']"
            );
            installBtn?.click();
            return;
          }
          if (panel) {
            const focusables = Array.from(
              panel.querySelectorAll<HTMLElement>(
                "button:not(:disabled), input:not(:disabled), a[href]"
              )
            ).filter((el) => el.offsetParent !== null);
            if (action === "DOWN" || action === "RIGHT" || action === "UP" || action === "LEFT") {
              if (focusables.length === 0) {
                panel.scrollBy({
                  top: action === "DOWN" || action === "RIGHT" ? 140 : -140,
                  behavior: "smooth",
                });
                return;
              }
              const activeEl = document.activeElement as HTMLElement | null;
              const currentIdx = activeEl ? focusables.indexOf(activeEl) : -1;
              const delta = action === "DOWN" || action === "RIGHT" ? 1 : -1;
              const nextIdx =
                currentIdx === -1
                  ? delta > 0
                    ? 0
                    : focusables.length - 1
                  : (currentIdx + delta + focusables.length) % focusables.length;
              const target = focusables[nextIdx];
              if (activeEl && panel.contains(activeEl)) {
                activeEl.classList.remove("bp-focus");
              }
              panel
                .querySelectorAll(".bp-focus")
                .forEach((el) => el.classList.remove("bp-focus"));
              target.classList.add("bp-focus");
              target.focus({ preventScroll: true });
              target.scrollIntoView({ block: "nearest", behavior: "smooth" });
              return;
            }
            if (action === "CONFIRM") {
              const activeEl = document.activeElement as HTMLElement | null;
              if (activeEl && panel.contains(activeEl)) {
                activeEl.click();
              } else {
                const installBtn = panel.querySelector<HTMLButtonElement>(
                  "[data-ports-install='true']"
                );
                installBtn?.click();
              }
              return;
            }
          }
          return;
        }

        const count = filteredPorts.length;
        if (count === 0) return;
        if (action === "DOWN" || action === "RIGHT") {
          setPortFocus((i) => (i + 1) % count);
        } else if (action === "UP" || action === "LEFT") {
          setPortFocus((i) => (i - 1 + count) % count);
        } else if (action === "CONFIRM") {
          if (isCompact) {
            setPortsShowDetail(true);
          } else {
            const installBtn = portsDetailRef.current?.querySelector<HTMLButtonElement>(
              "[data-ports-install='true']"
            );
            if (installBtn) {
              installBtn.click();
            } else {
              const port = filteredPorts[portFocus];
              if (port) handleInstallPort(port);
            }
          }
        } else if (action === "SECONDARY" && isCompact) {
          setPortsShowDetail(true);
        }
      } else if (activeTab === "recompilers") {
        const count = filteredRecompilers.length;
        if (count === 0) return;
        if (action === "DOWN" || action === "RIGHT") {
          setRecompilerFocus((i) => (i + 1) % count);
        } else if (action === "UP" || action === "LEFT") {
          setRecompilerFocus((i) => (i - 1 + count) % count);
        } else if (action === "CONFIRM") {
          const tool = filteredRecompilers[recompilerFocus];
          if (tool) handleRunRecompiler(tool);
        } else if (action === "SECONDARY") {
          const tool = filteredRecompilers[recompilerFocus];
          const tpl = tool?.recompiler?.expected_output_binary;
          if (tool && tpl) {
            const vals = toolInputs[tool.id] || {};
            let resolved = tpl;
            for (const [k, v] of Object.entries(vals)) {
              resolved = resolved.replace(`{${k}}`, v);
            }
            const target = selectedTargetByTool[tool.id];
            handleInjectSteam({
              appName: target?.game_name?.trim() || `${tool.name} Output`,
              exePath: resolved,
              coverArtPath: target?.cover_art ?? null,
              wideArtPath: target?.wide_art ?? null,
              heroArtPath: target?.hero_art ?? null,
              logoArtPath: target?.logo_art ?? null,
              iconPath: target?.icon ?? null,
              tags: [tool.platform, "Recomp"],
            });
          }
        }
      } else if (activeTab === "console") {
        if (action === "SECONDARY") {
          if (isRunning && currentJob) {
            api.cancelJob(currentJob.job_id);
          } else if (lastFinished?.success && lastFinished.output_binary) {
            const matchedManifest =
              lastFinished.registered_manifest ||
              library.find((m) => m.id === lastFinished.manifest_id) ||
              null;
            if (matchedManifest) {
              injectManifestToSteam(matchedManifest, lastFinished.output_binary);
            } else {
              const target = selectedTargetByTool[lastFinished.manifest_id];
              handleInjectSteam({
                appName:
                  target?.game_name?.trim() ||
                  currentJob?.title.replace(
                    /^(Install Port|Compile|Recompile|Launch):\s*/,
                    ""
                  ) ||
                  "Compiled Recomp",
                exePath: lastFinished.output_binary,
                coverArtPath: target?.cover_art ?? null,
                wideArtPath: target?.wide_art ?? null,
                heroArtPath: target?.hero_art ?? null,
                logoArtPath: target?.logo_art ?? null,
                iconPath: target?.icon ?? null,
                tags: ["Recomp"],
              });
            }
          }
        } else if (action === "BACK") {
          setActiveTab("library");
        }
      } else if (activeTab === "settings") {
        const panel = settingsContentRef.current;
        const getFocusables = () =>
          panel
            ? Array.from(
                panel.querySelectorAll<HTMLElement>(
                  "button:not(:disabled), input:not(:disabled), select:not(:disabled), a[href]"
                )
              ).filter((el) => el.offsetParent !== null)
            : [];

        const clearContentFocus = () => {
          panel
            ?.querySelectorAll(".bp-focus")
            .forEach((el) => el.classList.remove("bp-focus"));
        };

        const focusContentItem = (el: HTMLElement) => {
          clearContentFocus();
          el.classList.add("bp-focus");
          el.focus({ preventScroll: true });
          el.scrollIntoView({ block: "nearest", behavior: "smooth" });
        };

        if (settingsPane === "content") {
          if (action === "LEFT" || action === "BACK") {
            clearContentFocus();
            (document.activeElement as HTMLElement | null)?.blur?.();
            setSettingsPane("nav");
            return;
          }
          const focusables = getFocusables();
          if (action === "DOWN" || action === "UP") {
            if (focusables.length === 0) {
              panel?.scrollBy({
                top: action === "DOWN" ? 140 : -140,
                behavior: "smooth",
              });
              return;
            }
            const activeEl = document.activeElement as HTMLElement | null;
            const currentIdx = activeEl ? focusables.indexOf(activeEl) : -1;
            const delta = action === "DOWN" ? 1 : -1;
            const nextIdx =
              currentIdx === -1
                ? delta > 0
                  ? 0
                  : focusables.length - 1
                : (currentIdx + delta + focusables.length) % focusables.length;
            focusContentItem(focusables[nextIdx]);
            return;
          }
          if (action === "CONFIRM") {
            const activeEl = document.activeElement as HTMLElement | null;
            if (activeEl && panel?.contains(activeEl)) {
              activeEl.click();
            } else if (focusables.length > 0) {
              focusContentItem(focusables[0]);
            }
            return;
          }
          return;
        }

        const sections: SettingsSection[] = config?.show_advanced_settings
          ? ["general", "steam", "system", "advanced"]
          : ["general", "steam", "system"];
        const idx = sections.indexOf(settingsSection);
        if (action === "DOWN") {
          setSettingsSection(sections[(idx + 1) % sections.length]);
        } else if (action === "UP") {
          setSettingsSection(
            sections[(idx - 1 + sections.length) % sections.length]
          );
        } else if (action === "RIGHT" || action === "CONFIRM") {
          setSettingsPane("content");
          const focusables = getFocusables();
          if (focusables.length > 0) {
            focusContentItem(focusables[0]);
          }
        }
      }
    },
    [
      activeTab,
      visibleTabs,
      standaloneGames,
      libraryFocus,
      filteredPorts,
      portFocus,
      isCompact,
      portsShowDetail,
      filteredRecompilers,
      recompilerFocus,
      toolInputs,
      isRunning,
      currentJob,
      lastFinished,
      config?.show_advanced_settings,
      settingsSection,
      settingsPane,
      handleLaunchGame,
      handleInstallPort,
      handleRunRecompiler,
      handleInjectSteam,
      injectManifestToSteam,
      library,
      selectedTargetByTool,
    ]
  );

  const handleGamepadScroll = useCallback(
    (deltaY: number) => {
      if (activeTab === "ports" && portsDetailRef.current) {
        portsDetailRef.current.scrollTop += deltaY;
        return;
      }
      if (activeTab === "settings" && settingsContentRef.current) {
        settingsContentRef.current.scrollTop += deltaY;
        return;
      }
      const candidates = Array.from(
        document.querySelectorAll<HTMLElement>("main .bp-scroll")
      ).filter((el) => el.offsetParent !== null && el.scrollHeight > el.clientHeight + 2);
      if (candidates.length > 0) {
        candidates[candidates.length - 1].scrollTop += deltaY;
      }
    },
    [activeTab]
  );

  const gamepad = useGamepad(handleGamepadAction, {
    onScroll: handleGamepadScroll,
  });

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-neutral-50 text-neutral-900 dark:bg-[#0e0f12] dark:text-neutral-100">
      {/* Flat Top Header */}
      <header className="flex h-14 shrink-0 items-center justify-between border-b border-neutral-200 bg-white px-5 dark:border-neutral-800 dark:bg-[#14161a]">
        <div className="flex items-center gap-2.5">
          <div className="flex h-7 w-7 items-center justify-center rounded-md bg-[#14161A] border border-neutral-800">
            <svg viewBox="0 0 64 64" className="h-5 w-5" aria-hidden="true">
              <path
                d="M20 22 L11 32 L20 42"
                fill="none"
                stroke="#F4F4F5"
                strokeWidth="4.8"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
              <rect x="29" y="22" width="6" height="20" rx="1.5" fill="#2563EB" />
              <rect x="22" y="29" width="20" height="6" rx="1.5" fill="#2563EB" />
              <path
                d="M44 22 L53 32 L44 42"
                fill="none"
                stroke="#F4F4F5"
                strokeWidth="4.8"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
          </div>
          <span className="text-sm font-semibold tracking-tight text-neutral-900 dark:text-neutral-100">
            Hand Compiled
          </span>
        </div>

        {/* Clean Segmented Navigation */}
        <nav className="flex items-center gap-1 rounded-lg bg-neutral-100 p-1 dark:bg-neutral-900">
          {visibleTabs.map((tab) => {
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setActiveTab(tab.id)}
                className={`inline-flex items-center gap-1.5 rounded-md px-3.5 py-1.5 text-xs font-medium transition ${
                  active
                    ? "bg-white text-neutral-900 shadow-xs dark:bg-neutral-800 dark:text-neutral-50"
                    : "text-neutral-600 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-neutral-100"
                }`}
              >
                {tab.icon}
                {tab.label}
                {tab.id === "console" && isRunning && (
                  <span className="h-1.5 w-1.5 rounded-full bg-blue-600 dark:bg-blue-400" />
                )}
              </button>
            );
          })}
        </nav>

        {/* Theme & Window Controls */}
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={handleQuickToggleTheme}
            title={resolvedDark ? "Switch to Light theme" : "Switch to Dark theme"}
            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-200 bg-white px-2.5 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-300 dark:hover:bg-neutral-800"
          >
            {resolvedDark ? (
              <>
                <Sun className="h-3.5 w-3.5" />
                <span>Light</span>
              </>
            ) : (
              <>
                <Moon className="h-3.5 w-3.5" />
                <span>Dark</span>
              </>
            )}
          </button>

          <button
            type="button"
            onClick={() => api.toggleFullscreen().catch(() => {})}
            title="Toggle fullscreen"
            className="rounded-lg border border-neutral-200 bg-white p-1.5 text-neutral-600 transition hover:bg-neutral-100 hover:text-neutral-900 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-400 dark:hover:bg-neutral-800 dark:hover:text-neutral-100"
          >
            <Maximize2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </header>

      {/* Update Notification Banner */}
      {updateInfo?.update_available && !updateBannerDismissed && (
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-blue-200 bg-blue-50 px-5 py-2 text-xs text-blue-900 dark:border-blue-900/60 dark:bg-blue-950/40 dark:text-blue-100">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-semibold">
              {updateReadyToRestart
                ? `Hand Compiled ${updateInfo.latest_version} is ready`
                : `Update available: ${updateInfo.latest_version}`}
            </span>
            <span className="text-blue-700 dark:text-blue-300">
              {installingUpdate && updateProgress
                ? `${updateProgress.message}${
                    updateProgress.percent != null
                      ? ` (${updateProgress.percent}%)`
                      : ""
                  }`
                : updateReadyToRestart
                ? "AppImage replaced and verified. Restart to apply."
                : `(installed: ${updateInfo.current_version})`}
            </span>
          </div>
          <div className="flex items-center gap-2">
            {updateReadyToRestart ? (
              <button
                type="button"
                onClick={() => handleRelaunchApp()}
                className="inline-flex items-center gap-1.5 rounded-md bg-emerald-600 px-3 py-1 text-xs font-medium text-white transition hover:bg-emerald-700"
              >
                <RotateCcw className="h-3.5 w-3.5" />
                Restart Now
              </button>
            ) : updateInfo.can_self_update ? (
              <button
                type="button"
                disabled={installingUpdate}
                onClick={() => handleInstallUpdate()}
                className="inline-flex items-center gap-1.5 rounded-md bg-blue-600 px-3 py-1 text-xs font-medium text-white transition hover:bg-blue-700 disabled:opacity-50"
              >
                <Download className="h-3.5 w-3.5" />
                {installingUpdate ? "Updating..." : "Update Now"}
              </button>
            ) : (
              <a
                href={updateInfo.release_url}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1.5 rounded-md bg-blue-600 px-3 py-1 text-xs font-medium text-white transition hover:bg-blue-700"
              >
                <ExternalLink className="h-3.5 w-3.5" />
                Download Release
              </a>
            )}
            {!installingUpdate && (
              <button
                type="button"
                onClick={() => setUpdateBannerDismissed(true)}
                aria-label="Dismiss update notification"
                className="rounded p-1 text-blue-700 hover:bg-blue-100 dark:text-blue-300 dark:hover:bg-blue-900/50"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </div>
      )}

      {/* Main Content */}
      <main className="relative min-h-0 flex-1 overflow-hidden p-3 sm:p-5">
        {activeTab === "library" && (
          <LibraryView
            games={standaloneGames}
            focusedIndex={Math.min(
              libraryFocus,
              Math.max(0, standaloneGames.length - 1)
            )}
            onFocusIndex={setLibraryFocus}
            mmapStatus={mmap}
            showAdvanced={Boolean(config?.show_advanced_settings)}
            fetchingArtworkId={fetchingArtworkId}
            onLaunch={handleLaunchGame}
            onUpdateRecomp={handleUpdateInstalledRecomp}
            onInjectSteam={(game) => injectManifestToSteam(game)}
            onFetchArtwork={handleFetchArtwork}
            onImportManifest={handleImportManifest}
            onAddStandalone={async (manifest) => {
              const updated = await api.saveManifestEntry(manifest);
              setLibrary(updated);
              notify(`Added '${manifest.name}'.`, "success");
            }}
            onRemoveManifest={async (id) => {
              const updated = await api.removeManifestEntry(id);
              setLibrary(updated);
              setLibraryFocus(0);
              notify("Removed from library.", "info");
            }}
            onPickBinary={() =>
              api.pickPath({
                directory: false,
                title: "Select Standalone Binary or AppImage",
              })
            }
            onGoToPorts={() => setActiveTab("ports")}
            onGoToLinuxSettings={() => {
              setSettingsSection("system");
              setActiveTab("settings");
            }}
          />
        )}

        {activeTab === "ports" && (
          <PortsView
            ports={ports}
            scores={portScores}
            env={env}
            installedGames={standaloneGames}
            mmapStatus={mmap}
            focusedIndex={portFocus}
            onFocusIndex={setPortFocus}
            isCompact={isCompact}
            showDetail={portsShowDetail}
            onSetShowDetail={setPortsShowDetail}
            detailContainerRef={portsDetailRef}
            selectedPlatform={selectedPortPlatform}
            onSelectPlatform={setSelectedPortPlatform}
            syncingCatalog={syncingCatalog}
            onSyncCatalog={handleSyncCatalog}
            onInstallPort={handleInstallPort}
            onOpenInstalledGame={(manifestId) => {
              const idx = standaloneGames.findIndex((g) => g.id === manifestId);
              if (idx >= 0) setLibraryFocus(idx);
              setActiveTab("library");
            }}
            onGoToLinuxSettings={() => {
              setSettingsSection("system");
              setActiveTab("settings");
            }}
            onPickAsset={async ({ directory, title, extensions, defaultDirToken }) => {
              const resolvedDefault = defaultDirToken
                ? await api.resolveUserFolderToken(defaultDirToken).catch(() => null)
                : userDirs?.roms ?? null;
              return api.pickPath({
                directory,
                title,
                defaultPath: resolvedDefault,
                filters:
                  !directory && extensions && extensions.length > 0
                    ? [{ name: "Game Assets", extensions }]
                    : undefined,
              });
            }}
          />
        )}

        {activeTab === "recompilers" && cliRecompilers.length > 0 && (
          <RecompilersView
            recompilers={cliRecompilers}
            toolStatuses={toolStatuses}
            focusedIndex={recompilerFocus}
            onFocusIndex={setRecompilerFocus}
            selectedPlatform={selectedPlatform}
            onSelectPlatform={setSelectedPlatform}
            env={env}
            config={config}
            showAdvancedGlobal={Boolean(config?.show_advanced_settings)}
            inputValuesByTool={toolInputs}
            onUpdateInput={handleUpdateToolInput}
            selectedTargetByTool={selectedTargetByTool}
            onUpdateTarget={handleUpdateToolTarget}
            onRunRecompiler={handleRunRecompiler}
            onInstallTool={handleInstallTool}
            syncingCatalog={syncingCatalog}
            onSyncCatalog={handleSyncCatalog}
            onAddCustomRecompiler={async (manifest) => {
              const updated = await api.saveManifestEntry(manifest);
              setLibrary(updated);
              notify(`Added '${manifest.name}'.`, "success");
            }}
            onInjectCompiledOutput={(tool, binaryPath) => {
              const target = selectedTargetByTool[tool.id];
              handleInjectSteam({
                appName: target?.game_name?.trim() || `${tool.name} Game`,
                exePath: binaryPath,
                coverArtPath: target?.cover_art ?? null,
                wideArtPath: target?.wide_art ?? null,
                heroArtPath: target?.hero_art ?? null,
                logoArtPath: target?.logo_art ?? null,
                iconPath: target?.icon ?? null,
                tags: [tool.platform, "Recomp"],
              });
            }}
            onPickPath={async (kind, title, defaultDirToken, extensions) => {
              const resolvedDefault = defaultDirToken
                ? await api.resolveUserFolderToken(defaultDirToken).catch(() => null)
                : null;
              return api.pickPath({
                directory: kind === "directory",
                title,
                defaultPath: resolvedDefault,
                filters:
                  extensions && extensions.length > 0
                    ? [{ name: title, extensions }]
                    : undefined,
              });
            }}
          />
        )}

        {activeTab === "console" && (
          <ConsoleView
            currentJob={currentJob}
            lastFinished={lastFinished}
            logs={logs}
            isRunning={isRunning}
            autoSaveLogs={autoSaveLogs}
            onToggleAutoSaveLogs={setAutoSaveLogs}
            onExportLog={handleExportJobLog}
            onCancelJob={() => {
              if (currentJob) api.cancelJob(currentJob.job_id);
            }}
            onClearLogs={() => setLogs([])}
            onInjectOutputToSteam={(binaryPath, title) => {
              const matchedManifest =
                lastFinished?.registered_manifest ||
                (lastFinished
                  ? library.find((m) => m.id === lastFinished.manifest_id)
                  : undefined) ||
                null;
              if (matchedManifest) {
                injectManifestToSteam(matchedManifest, binaryPath);
              } else {
                const target = lastFinished
                  ? selectedTargetByTool[lastFinished.manifest_id]
                  : undefined;
                handleInjectSteam({
                  appName: target?.game_name?.trim() || title,
                  exePath: binaryPath,
                  coverArtPath: target?.cover_art ?? null,
                  wideArtPath: target?.wide_art ?? null,
                  heroArtPath: target?.hero_art ?? null,
                  logoArtPath: target?.logo_art ?? null,
                  iconPath: target?.icon ?? null,
                  tags: ["Recomp"],
                });
              }
            }}
            onOpenInLibrary={(manifestId) => {
              const idx = standaloneGames.findIndex((g) => g.id === manifestId);
              if (idx >= 0) setLibraryFocus(idx);
              setActiveTab("library");
            }}
          />
        )}

        {activeTab === "settings" && (
          <SettingsView
            section={settingsSection}
            onSelectSection={(sec) => {
              settingsContentRef.current
                ?.querySelectorAll(".bp-focus")
                .forEach((el) => el.classList.remove("bp-focus"));
              setSettingsSection(sec);
            }}
            contentContainerRef={settingsContentRef}
            contentFocused={settingsPane === "content"}
            onFocusContent={() => setSettingsPane("content")}
            onFocusNav={() => {
              settingsContentRef.current
                ?.querySelectorAll(".bp-focus")
                .forEach((el) => el.classList.remove("bp-focus"));
              setSettingsPane("nav");
            }}
            env={env}
            mmap={mmap}
            config={config}
            userDirs={userDirs}
            steamProfiles={steamProfiles}
            fixingMmap={fixingMmap}
            onFixMmap={handleFixMmap}
            onRefreshSystem={refreshSystem}
            onUpdateConfig={handleUpdateConfig}
            onPickUserDataRoot={() =>
              api.pickPath({
                directory: true,
                title: "Select Hand Compiled User Files Root Folder",
                defaultPath: userDirs?.root ?? null,
              })
            }
            onRescaffoldUserDirs={async () => {
              try {
                const dirs = await api.getUserDirectories();
                setUserDirs(dirs);
                notify(`Verified and scaffolded folders in ${dirs.root}.`, "success");
              } catch (err) {
                notify(String(err), "error");
              }
            }}
            onAddSelfToSteam={async () => {
              try {
                const selfExe = await api.getSelfAppPath();
                await handleInjectSteam({
                  appName: "Hand Compiled",
                  exePath: selfExe,
                  tags: ["Tools"],
                });
              } catch (err) {
                notify(String(err), "error");
              }
            }}
            appVersion={appVersion}
            updateChannels={updateChannels}
            loadingChannels={loadingChannels}
            updateInfo={updateInfo}
            checkingUpdate={checkingUpdate}
            installingUpdate={installingUpdate}
            updateProgress={updateProgress}
            updateReadyToRestart={updateReadyToRestart}
            onRefreshChannels={handleRefreshChannels}
            onSelectUpdateChannel={handleSelectUpdateChannel}
            onCheckForUpdates={() => handleCheckForUpdates(false)}
            onInstallUpdate={handleInstallUpdate}
            onRelaunchApp={handleRelaunchApp}
          />
        )}

        {toast && (
          <div
            className={`fixed right-5 bottom-14 z-50 max-w-sm rounded-lg border px-3.5 py-2.5 text-xs font-medium shadow-lg ${
              toast.tone === "success"
                ? "border-emerald-300 bg-white text-emerald-800 dark:border-emerald-800 dark:bg-[#1a1d22] dark:text-emerald-300"
                : toast.tone === "error"
                ? "border-red-300 bg-white text-red-800 dark:border-red-800 dark:bg-[#1a1d22] dark:text-red-300"
                : "border-neutral-300 bg-white text-neutral-800 dark:border-neutral-700 dark:bg-[#1a1d22] dark:text-neutral-200"
            }`}
          >
            {toast.text}
          </div>
        )}
      </main>

      <ControllerFooter
        gamepad={gamepad}
        activeTab={activeTab}
        hasActiveJob={isRunning}
        isCompact={isCompact}
        portsShowDetail={portsShowDetail}
        settingsPane={settingsPane}
      />
    </div>
  );
}
