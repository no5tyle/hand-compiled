import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Download,
  FileArchive,
  FolderSearch,
  Image as ImageIcon,
  KeyRound,
  Loader2,
  Play,
  Plus,
  PlusSquare,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import type {
  ArtworkSearchResult,
  ArtworkSource,
  CompiledTargetMetadata,
  LauncherConfig,
  RecompManifest,
  SystemEnvironment,
  ToolInstallStatus,
} from "../types";
import { api } from "../lib/tauri";
import { DependencyPanel } from "./DependencyPanel";

interface RecompilersViewProps {
  recompilers: RecompManifest[];
  toolStatuses: Record<string, ToolInstallStatus>;
  focusedIndex: number;
  onFocusIndex: (idx: number) => void;
  selectedPlatform: string;
  onSelectPlatform: (platform: string) => void;
  env: SystemEnvironment | null;
  config: LauncherConfig | null;
  showAdvancedGlobal: boolean;
  inputValuesByTool: Record<string, Record<string, string>>;
  onUpdateInput: (toolId: string, key: string, value: string) => void;
  selectedTargetByTool: Record<string, CompiledTargetMetadata>;
  onUpdateTarget: (toolId: string, target: CompiledTargetMetadata | null) => void;
  onRunRecompiler: (tool: RecompManifest) => void;
  onInstallTool: (tool: RecompManifest) => void;
  syncingCatalog: boolean;
  onSyncCatalog: () => void;
  onAddCustomRecompiler: (manifest: RecompManifest) => Promise<void>;
  onInjectCompiledOutput: (tool: RecompManifest, expectedBinary: string) => void;
  onPickPath: (
    kind: "directory" | "file",
    title: string,
    defaultDirToken?: string | null,
    extensions?: string[]
  ) => Promise<string | null>;
}

const PLATFORM_ORDER = [
  "All",
  "Switch",
  "PSP",
  "PS1",
  "PS2",
  "PS3",
  "PS4",
  "N64",
  "GameCube",
  "Xbox 360",
];

export const RecompilersView: React.FC<RecompilersViewProps> = ({
  recompilers,
  toolStatuses,
  focusedIndex,
  onFocusIndex,
  selectedPlatform,
  onSelectPlatform,
  env,
  config,
  showAdvancedGlobal,
  inputValuesByTool,
  onUpdateInput,
  selectedTargetByTool,
  onUpdateTarget,
  onRunRecompiler,
  onInstallTool,
  syncingCatalog,
  onSyncCatalog,
  onAddCustomRecompiler,
  onInjectCompiledOutput,
  onPickPath,
}) => {
  const [showAdvancedLocal, setShowAdvancedLocal] = useState(false);
  const [showNewToolModal, setShowNewToolModal] = useState(false);
  const [toolName, setToolName] = useState("");
  const [toolPlatform, setToolPlatform] = useState("Switch");
  const [toolCommand, setToolCommand] = useState("python3");
  const [toolArgs, setToolArgs] = useState(
    "switchrecomp.py {exefs_romfs_dir} -o {output_dir}"
  );
  const [toolWorkdir, setToolWorkdir] = useState("~/recomp-tools/Switch2RECOMP");
  const [toolExpectedBin, setToolExpectedBin] = useState("{output_dir}/game_recomp");

  const [artQuery, setArtQuery] = useState("");
  const [artResults, setArtResults] = useState<ArtworkSearchResult[]>([]);
  const [artSearching, setArtSearching] = useState(false);
  const [artError, setArtError] = useState<string | null>(null);
  const [artSearchedOnce, setArtSearchedOnce] = useState(false);

  const listRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const availablePlatforms = useMemo(() => {
    const present = new Set(recompilers.map((r) => r.platform));
    return PLATFORM_ORDER.filter((p) => p === "All" || present.has(p));
  }, [recompilers]);

  const filteredTools = useMemo(
    () =>
      selectedPlatform === "All"
        ? recompilers
        : recompilers.filter((r) => r.platform === selectedPlatform),
    [recompilers, selectedPlatform]
  );

  const safeIndex = Math.min(focusedIndex, Math.max(0, filteredTools.length - 1));
  const activeTool = filteredTools[safeIndex] ?? null;

  useEffect(() => {
    const el = listRefs.current[safeIndex];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  }, [safeIndex]);

  useEffect(() => {
    if (!activeTool?.recompiler) return;
    const current = inputValuesByTool[activeTool.id] || {};
    for (const field of activeTool.recompiler.inputs) {
      if (current[field.key] === undefined && field.default_value) {
        onUpdateInput(activeTool.id, field.key, field.default_value);
      }
    }
  }, [activeTool, inputValuesByTool, onUpdateInput]);

  const activeValues = activeTool ? inputValuesByTool[activeTool.id] || {} : {};
  const activeTarget = activeTool ? selectedTargetByTool[activeTool.id] || null : null;
  const activeArtworkSource: ArtworkSource | null = useMemo(() => {
    if (!activeTool) return null;
    if (activeTool.artwork_source) return activeTool.artwork_source;
    return {
      provider: "steamgriddb",
      label: "SteamGridDB",
    };
  }, [activeTool]);

  useEffect(() => {
    setArtQuery("");
    setArtResults([]);
    setArtError(null);
    setArtSearchedOnce(false);
  }, [activeTool?.id]);

  const handleSearchArtwork = async () => {
    if (!activeArtworkSource) return;
    const trimmed = artQuery.trim();
    if (trimmed.length < 2) {
      setArtError("Enter at least 2 characters to search.");
      return;
    }
    setArtSearching(true);
    setArtError(null);
    setArtSearchedOnce(true);
    try {
      const results = await api.searchRecompilerArtwork(activeArtworkSource, trimmed, 18);
      setArtResults(results);
    } catch (err) {
      setArtResults([]);
      setArtError(String(err));
    } finally {
      setArtSearching(false);
    }
  };

  const showAdvanced = showAdvancedGlobal || showAdvancedLocal;
  const isSwitchNspSelected = Boolean(
    activeTool?.platform === "Switch" &&
      (activeValues["exefs_romfs_dir"] || "").trim().toLowerCase().endsWith(".nsp")
  );

  useEffect(() => {
    if (!activeTool || !isSwitchNspSelected) return;
    if (activeValues["prod_keys"]?.trim()) return;
    let cancelled = false;
    api
      .detectSwitchKeys()
      .then((detected) => {
        if (!cancelled && detected) {
          onUpdateInput(activeTool.id, "prod_keys", detected);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [activeTool, isSwitchNspSelected, activeValues, onUpdateInput]);

  const willUseDistrobox = Boolean(
    activeTool?.recompiler?.prefer_distrobox &&
      (env?.is_immutable || config?.force_distrobox)
  );

  const commandPreview = useMemo(() => {
    if (!activeTool?.recompiler) return "";
    const renderedArgs = activeTool.recompiler.args_template
      .map((arg) => {
        let out = arg;
        for (const field of activeTool.recompiler!.inputs) {
          const val = activeValues[field.key] ?? "";
          out = out.replace(`{${field.key}}`, val.trim() || `<${field.key}>`);
        }
        return out;
      })
      .filter((a) => a.trim() !== "" && a !== "<extra_args>");

    const base = `${activeTool.recompiler.command} ${renderedArgs.join(" ")}`;
    if (willUseDistrobox) {
      const container = config?.distrobox_container || "recomp-dev";
      return `distrobox enter --no-tty ${container} -- ${base}`;
    }
    return base;
  }, [activeTool, activeValues, willUseDistrobox, config]);

  const resolvedExpectedBinary = useMemo(() => {
    const tpl = activeTool?.recompiler?.expected_output_binary;
    if (!tpl) return "";
    let out = tpl;
    for (const [k, v] of Object.entries(activeValues)) {
      out = out.replace(`{${k}}`, v || `<${k}>`);
    }
    return out;
  }, [activeTool, activeValues]);

  const isToolInstalled = Boolean(
    !activeTool?.repo_url || toolStatuses[activeTool.id]?.installed
  );

  const requiredFilesInfo = useMemo(() => {
    if (!activeTool?.recompiler) return [];
    const items = activeTool.recompiler.inputs
      .filter((f) => f.required && f.key !== "output_dir")
      .map((f) => ({
        key: f.key,
        label:
          activeTool.platform === "Switch" && f.key === "exefs_romfs_dir"
            ? `${f.label} or base .nsp`
            : f.label,
        hint: f.help_text || f.placeholder || "",
        dir: f.default_dir || null,
      }));
    if (
      activeTool.platform === "Switch" &&
      activeTool.recompiler.inputs.some((f) => f.key === "exefs_romfs_dir")
    ) {
      items.push({
        key: "prod_keys",
        label: "Switch prod.keys (for .nsp extraction)",
        hint: "Required if providing a .nsp instead of pre-extracted exefs/ and romfs/ folders.",
        dir: "$KEYS",
      });
    }
    return items;
  }, [activeTool]);

  const requiredFields = useMemo(
    () =>
      activeTool?.recompiler?.inputs.filter(
        (f) => f.required || f.key !== "extra_args"
      ) ?? [],
    [activeTool]
  );

  const optionalFields = useMemo(
    () =>
      activeTool?.recompiler?.inputs.filter(
        (f) => !f.required && f.key === "extra_args"
      ) ?? [],
    [activeTool]
  );

  const handleCreateCustom = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!toolName.trim() || !toolCommand.trim()) return;
    const argsTemplate = toolArgs
      .split(/\s+/)
      .map((s) => s.trim())
      .filter(Boolean);

    const placeholders = Array.from(
      new Set(
        Array.from(toolArgs.matchAll(/\{([a-zA-Z0-9_]+)\}/g)).map((m) => m[1])
      )
    );

    const inputs = placeholders.map((key) => ({
      key,
      label: key
        .split("_")
        .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
        .join(" "),
      kind: (key.includes("dir") || key.includes("out")
        ? "directory"
        : key.includes("file") || key.includes("config")
        ? "file"
        : "text") as "directory" | "file" | "text",
      placeholder: `/path/to/${key}`,
      default_value: "",
      required: key !== "extra_args",
      help_text: null,
    }));

    const manifest: RecompManifest = {
      schema_version: 1,
      id:
        toolName
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "-")
          .replace(/(^-|-$)/g, "") || `cli-${Date.now()}`,
      name: toolName.trim(),
      game_title: `${toolPlatform} Static Recompiler`,
      platform: toolPlatform,
      version: "custom",
      description: `Custom CLI recompiler invoking ${toolCommand.trim()}.`,
      mode: "cli_recompiler",
      requires_mmap_min_addr_zero: false,
      tags: [toolPlatform],
      recompiler: {
        command: toolCommand.trim(),
        args_template: argsTemplate,
        working_dir: toolWorkdir.trim() || null,
        inputs,
        expected_output_binary: toolExpectedBin.trim() || null,
        env: {},
        prefer_distrobox: true,
      },
    };
    await onAddCustomRecompiler(manifest);
    setShowNewToolModal(false);
    setToolName("");
  };

  return (
    <div className="flex h-full flex-col gap-4 overflow-hidden">
      {/* Console Filter Strip */}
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

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={syncingCatalog}
            onClick={onSyncCatalog}
            title="Fetch latest community recompilers from hand-compiled-catalog"
            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-[#16181d] dark:text-neutral-200 dark:hover:bg-neutral-800"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${syncingCatalog ? "animate-spin" : ""}`}
            />
            {syncingCatalog ? "Syncing..." : "Refresh Catalog"}
          </button>

          <button
            type="button"
            onClick={() => setShowNewToolModal(true)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-[#16181d] dark:text-neutral-200 dark:hover:bg-neutral-800"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Custom Tool
          </button>
        </div>
      </div>

      {/* Master-Detail Workspace */}
      <div className="grid min-h-0 flex-1 grid-cols-1 gap-5 lg:grid-cols-12">
        {/* Left List */}
        <div className="bp-scroll -m-1 flex flex-col gap-2 overflow-y-auto p-1 lg:col-span-4">
          {filteredTools.map((tool, idx) => {
            const focused = idx === safeIndex;
            const status = toolStatuses[tool.id];
            return (
              <button
                key={tool.id}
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
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        status?.installed
                          ? "bg-emerald-600 dark:bg-emerald-500"
                          : "bg-neutral-300 dark:bg-neutral-600"
                      }`}
                      title={status?.installed ? "Installed" : "Not installed"}
                    />
                    <span className="truncate text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                      {tool.name}
                    </span>
                  </div>
                  <span className="shrink-0 rounded bg-neutral-100 px-2 py-0.5 text-[11px] font-medium text-neutral-600 dark:bg-neutral-800 dark:text-neutral-300">
                    {tool.platform}
                  </span>
                </div>
                <p className="mt-1 line-clamp-2 text-xs text-neutral-500 dark:text-neutral-400">
                  {tool.game_title || tool.description}
                </p>
              </button>
            );
          })}
        </div>

        {/* Right Form Panel */}
        <div className="bp-scroll flex flex-col overflow-y-auto rounded-xl border border-neutral-200 bg-white p-6 dark:border-neutral-800 dark:bg-[#16181d] lg:col-span-8">
          {activeTool && activeTool.recompiler ? (
            <div className="flex flex-1 flex-col gap-5">
              <div className="border-b border-neutral-200 pb-4 dark:border-neutral-800">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="flex items-center gap-2.5">
                    <h2 className="text-xl font-semibold text-neutral-900 dark:text-neutral-50">
                      {activeTool.name}
                    </h2>
                    <span className="rounded bg-neutral-100 px-2 py-0.5 text-xs font-medium text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
                      {activeTool.platform}
                    </span>
                    {toolStatuses[activeTool.id]?.installed ? (
                      <span className="rounded bg-emerald-100 px-2 py-0.5 text-[11px] font-medium text-emerald-800 dark:bg-emerald-950/60 dark:text-emerald-300">
                        Installed
                      </span>
                    ) : (
                      <span className="rounded bg-neutral-100 px-2 py-0.5 text-[11px] font-medium text-neutral-500 dark:bg-neutral-800 dark:text-neutral-400">
                        Not installed
                      </span>
                    )}
                  </div>

                  {activeTool.repo_url && (
                    <button
                      type="button"
                      onClick={() => onInstallTool(activeTool)}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-800 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
                    >
                      {toolStatuses[activeTool.id]?.installed ? (
                        <>
                          <RefreshCw className="h-3.5 w-3.5" />
                          Update Tool
                        </>
                      ) : (
                        <>
                          <Download className="h-3.5 w-3.5" />
                          Install Tool
                        </>
                      )}
                    </button>
                  )}
                </div>
                <p className="mt-2 text-sm leading-relaxed text-neutral-600 dark:text-neutral-400">
                  {activeTool.description}
                </p>
              </div>

              <DependencyPanel
                targetKind="recompiler"
                entryId={activeTool.id}
                dependencies={activeTool.dependencies}
              />

              {/* Required Files Summary */}
              {requiredFilesInfo.length > 0 && (
                <div className="rounded-lg border border-neutral-200 bg-neutral-50/70 p-3.5 dark:border-neutral-800 dark:bg-neutral-900/50">
                  <div className="mb-2 text-xs font-semibold text-neutral-800 dark:text-neutral-200">
                    Required files
                  </div>
                  <ul className="space-y-1.5">
                    {requiredFilesInfo.map((item) => (
                      <li
                        key={item.key}
                        className="flex flex-wrap items-start justify-between gap-2 text-xs"
                      >
                        <div className="min-w-0 flex-1">
                          <span className="font-medium text-neutral-800 dark:text-neutral-200">
                            {item.label}
                          </span>
                          {item.hint && (
                            <p className="text-[11px] text-neutral-500 dark:text-neutral-400">
                              {item.hint}
                            </p>
                          )}
                        </div>
                        {item.dir && (
                          <span className="shrink-0 rounded bg-neutral-200/70 px-1.5 py-0.5 font-mono text-[10px] text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
                            {item.dir}
                          </span>
                        )}
                      </li>
                    ))}
                  </ul>
                </div>
              )}

              {!isToolInstalled ? (
                <div className="flex flex-1 flex-col items-center justify-center gap-3 rounded-lg border border-dashed border-neutral-300 bg-neutral-50/60 px-6 py-10 text-center dark:border-neutral-700 dark:bg-neutral-900/40">
                  <Download className="h-6 w-6 text-neutral-400 dark:text-neutral-500" />
                  <div className="space-y-1">
                    <h3 className="text-sm font-semibold text-neutral-900 dark:text-neutral-100">
                      Install {activeTool.name} first
                    </h3>
                    <p className="max-w-md text-xs text-neutral-500 dark:text-neutral-400">
                      Install this tool and its build dependencies before configuring game files or compiling.
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => onInstallTool(activeTool)}
                    className="mt-1 inline-flex items-center gap-2 rounded-lg bg-blue-600 px-4 py-2 text-xs font-medium text-white transition hover:bg-blue-700 active:bg-blue-800"
                  >
                    <Download className="h-3.5 w-3.5" />
                    Install Tool
                  </button>
                </div>
              ) : (
                <>
              {/* Essential Inputs Only */}
              <div className="space-y-4">
                {requiredFields.map((field) => {
                  const value = activeValues[field.key] ?? "";
                  const inputId = `recomp-${activeTool.id}-${field.key}`;
                  const supportsNspPick =
                    activeTool.platform === "Switch" && field.key === "exefs_romfs_dir";
                  return (
                    <div key={field.key} className="space-y-1.5">
                      <div className="flex items-center justify-between gap-2">
                        <label
                          htmlFor={inputId}
                          className="block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                        >
                          {supportsNspPick
                            ? `${field.label} or .NSP`
                            : field.label}
                          {field.required && (
                            <span className="ml-0.5 text-red-600 dark:text-red-400">*</span>
                          )}
                        </label>
                        {field.default_dir && (
                          <span className="rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-[10px] text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                            {field.default_dir}
                          </span>
                        )}
                      </div>
                      <div className="flex gap-2">
                        <input
                          id={inputId}
                          value={value}
                          onChange={(e) =>
                            onUpdateInput(activeTool.id, field.key, e.target.value)
                          }
                          placeholder={field.placeholder}
                          className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100 dark:placeholder:text-neutral-500"
                        />
                        {field.kind !== "text" && (
                          <button
                            type="button"
                            onClick={async () => {
                              const picked = await onPickPath(
                                field.kind === "directory" ? "directory" : "file",
                                `Select ${field.label}`,
                                field.default_dir
                              );
                              if (picked) {
                                onUpdateInput(activeTool.id, field.key, picked);
                              }
                            }}
                            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                          >
                            <FolderSearch className="h-3.5 w-3.5" />
                            {supportsNspPick ? "Folder" : "Browse"}
                          </button>
                        )}
                        {supportsNspPick && (
                          <button
                            type="button"
                            onClick={async () => {
                              const picked = await onPickPath(
                                "file",
                                "Select Nintendo Switch .NSP File",
                                field.default_dir || "$ROMS/switch",
                                ["nsp"]
                              );
                              if (picked) {
                                onUpdateInput(activeTool.id, field.key, picked);
                              }
                            }}
                            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-neutral-50 px-3 py-2 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                          >
                            <FileArchive className="h-3.5 w-3.5" />
                            Pick .NSP
                          </button>
                        )}
                      </div>
                      {field.help_text && (
                        <p className="text-xs text-neutral-500 dark:text-neutral-400">
                          {supportsNspPick
                            ? `${field.help_text} You can also select a base .nsp file directly — Hand Compiled will extract exefs/ and romfs/ via hactool before compiling.`
                            : field.help_text}
                        </p>
                      )}

                      {supportsNspPick && isSwitchNspSelected && (
                        <div className="mt-2 space-y-3 rounded-lg border border-blue-200 bg-blue-50/50 p-3.5 dark:border-blue-900/60 dark:bg-blue-950/20">
                          <div className="flex items-center justify-between gap-2">
                            <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-blue-900 dark:text-blue-200">
                              <FileArchive className="h-3.5 w-3.5" />
                              Automatic .NSP Extraction (hactool)
                            </span>
                            <span className="text-[11px] text-blue-700 dark:text-blue-300">
                              Temporary .nca files cleaned up automatically
                            </span>
                          </div>

                          <div className="space-y-1">
                            <div className="flex items-center justify-between gap-2">
                              <label
                                htmlFor={`recomp-${activeTool.id}-update-nsp`}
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
                                id={`recomp-${activeTool.id}-update-nsp`}
                                value={activeValues["update_nsp"] ?? ""}
                                onChange={(e) =>
                                  onUpdateInput(activeTool.id, "update_nsp", e.target.value)
                                }
                                placeholder="Optional update .nsp to merge via --basenca"
                                className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                              />
                              <button
                                type="button"
                                onClick={async () => {
                                  const picked = await onPickPath(
                                    "file",
                                    "Select Switch Update .NSP (Optional)",
                                    "$ROMS/switch",
                                    ["nsp"]
                                  );
                                  if (picked) {
                                    onUpdateInput(activeTool.id, "update_nsp", picked);
                                  }
                                }}
                                className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                              >
                                <FolderSearch className="h-3.5 w-3.5" />
                                Browse
                              </button>
                            </div>
                          </div>

                          <div className="space-y-1">
                            <div className="flex items-center justify-between gap-2">
                              <label
                                htmlFor={`recomp-${activeTool.id}-prod-keys`}
                                className="inline-flex items-center gap-1 text-xs font-medium text-neutral-700 dark:text-neutral-300"
                              >
                                <KeyRound className="h-3 w-3" />
                                Switch prod.keys
                                <span className="text-red-600 dark:text-red-400">*</span>
                              </label>
                              <span className="rounded bg-neutral-100 px-1.5 py-0.5 font-mono text-[10px] text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                                $KEYS
                              </span>
                            </div>
                            <div className="flex gap-2">
                              <input
                                id={`recomp-${activeTool.id}-prod-keys`}
                                value={activeValues["prod_keys"] ?? ""}
                                onChange={(e) =>
                                  onUpdateInput(activeTool.id, "prod_keys", e.target.value)
                                }
                                placeholder="~/HandCompiled/keys/prod.keys"
                                className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                              />
                              <button
                                type="button"
                                onClick={async () => {
                                  const picked = await onPickPath(
                                    "file",
                                    "Select Switch prod.keys",
                                    "$KEYS",
                                    ["keys"]
                                  );
                                  if (picked) {
                                    onUpdateInput(activeTool.id, "prod_keys", picked);
                                  }
                                }}
                                className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                              >
                                <FolderSearch className="h-3.5 w-3.5" />
                                Browse
                              </button>
                            </div>
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>

              {/* Steam Game Title & Artwork Picker */}
              {activeArtworkSource && (
                <div className="space-y-3 rounded-lg border border-neutral-200 bg-neutral-50/70 p-4 dark:border-neutral-800 dark:bg-neutral-900/50">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <ImageIcon className="h-4 w-4 text-neutral-500 dark:text-neutral-400" />
                      <span className="text-xs font-semibold text-neutral-800 dark:text-neutral-200">
                        Steam Game Title &amp; Artwork
                      </span>
                    </div>
                    <span className="rounded bg-neutral-200/80 px-2 py-0.5 text-[11px] font-medium text-neutral-600 dark:bg-neutral-800 dark:text-neutral-400">
                      {activeArtworkSource.label}
                    </span>
                  </div>

                  {activeTarget && (
                    <div className="flex items-center gap-3 rounded-lg border border-blue-500/40 bg-white p-2.5 dark:border-blue-500/40 dark:bg-[#16181d]">
                      {activeTarget.cover_art ? (
                        <img
                          src={activeTarget.cover_art}
                          alt={activeTarget.game_name || "Selected cover art"}
                          className="h-16 w-12 shrink-0 rounded border border-neutral-200 object-cover dark:border-neutral-700"
                        />
                      ) : (
                        <div className="flex h-16 w-12 shrink-0 items-center justify-center rounded border border-neutral-200 bg-neutral-100 text-neutral-400 dark:border-neutral-700 dark:bg-neutral-800">
                          <ImageIcon className="h-4 w-4" />
                        </div>
                      )}
                      <div className="min-w-0 flex-1 space-y-1">
                        <label
                          htmlFor={`steam-title-${activeTool.id}`}
                          className="block text-[11px] font-medium text-neutral-500 dark:text-neutral-400"
                        >
                          Steam shortcut name (used when adding output to Steam)
                        </label>
                        <input
                          id={`steam-title-${activeTool.id}`}
                          value={activeTarget.game_name || ""}
                          onChange={(e) =>
                            onUpdateTarget(activeTool.id, {
                              ...activeTarget,
                              game_name: e.target.value,
                            })
                          }
                          placeholder="Game title for Steam"
                          className="w-full rounded-md border border-neutral-300 bg-white px-2.5 py-1 text-xs font-medium text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                        />
                      </div>
                      <button
                        type="button"
                        onClick={() => onUpdateTarget(activeTool.id, null)}
                        title="Clear selected game artwork"
                        className="rounded-md p-1.5 text-neutral-500 hover:bg-neutral-100 hover:text-neutral-800 dark:hover:bg-neutral-800 dark:hover:text-neutral-200"
                      >
                        <X className="h-4 w-4" />
                      </button>
                    </div>
                  )}

                  <div className="flex gap-2">
                    <input
                      value={artQuery}
                      onChange={(e) => setArtQuery(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          handleSearchArtwork();
                        }
                      }}
                      placeholder={`Search ${activeTool.platform} games for Steam cover art...`}
                      className="flex-1 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100 dark:placeholder:text-neutral-500"
                    />
                    <button
                      type="button"
                      disabled={artSearching}
                      onClick={handleSearchArtwork}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
                    >
                      {artSearching ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Search className="h-3.5 w-3.5" />
                      )}
                      {artSearching ? "Searching..." : "Search"}
                    </button>
                  </div>

                  {artError && (
                    <p className="text-xs text-red-600 dark:text-red-400">{artError}</p>
                  )}

                  {artResults.length > 0 && (
                    <div className="bp-scroll grid max-h-56 grid-cols-2 gap-2 overflow-y-auto pr-1 sm:grid-cols-3">
                      {artResults.map((item) => {
                        const isSelected = activeTarget?.cover_art === item.cover_url;
                        return (
                          <button
                            key={`${item.id}-${item.cover_url}`}
                            type="button"
                            onClick={() =>
                              onUpdateTarget(activeTool.id, {
                                game_name: item.title,
                                cover_art: item.cover_url,
                                wide_art: item.wide_url ?? null,
                                hero_art: item.hero_url ?? null,
                                logo_art: item.logo_url ?? null,
                                icon: item.icon_url ?? null,
                              })
                            }
                            className={`flex items-center gap-2.5 rounded-lg border p-2 text-left transition ${
                              isSelected
                                ? "border-blue-600 bg-blue-50/50 dark:border-blue-500 dark:bg-blue-950/30"
                                : "border-neutral-200 bg-white hover:border-neutral-300 dark:border-neutral-800 dark:bg-[#16181d] dark:hover:border-neutral-700"
                            }`}
                          >
                            <img
                              src={item.cover_url}
                              alt={item.title}
                              loading="lazy"
                              className="h-12 w-9 shrink-0 rounded border border-neutral-200 bg-neutral-100 object-cover dark:border-neutral-700 dark:bg-neutral-800"
                            />
                            <div className="min-w-0 flex-1">
                              <div className="line-clamp-2 text-xs font-medium text-neutral-900 dark:text-neutral-100">
                                {item.title}
                              </div>
                              {item.subtitle && (
                                <div className="truncate text-[10px] text-neutral-500 dark:text-neutral-400">
                                  {item.subtitle}
                                </div>
                              )}
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  )}

                  {!artSearching && artSearchedOnce && !artError && artResults.length === 0 && (
                    <p className="text-xs text-neutral-500 dark:text-neutral-400">
                      No matching titles found in {activeArtworkSource.label}. Try a shorter title or different spelling.
                    </p>
                  )}
                </div>
              )}

              {/* Progressive Disclosure for Advanced Options (hidden by default) */}
              <div className="rounded-lg border border-neutral-200 bg-neutral-50/70 dark:border-neutral-800 dark:bg-neutral-900/50">
                <button
                  type="button"
                  onClick={() => setShowAdvancedLocal((v) => !v)}
                  className="flex w-full items-center justify-between px-3.5 py-2.5 text-left text-xs font-medium text-neutral-600 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-neutral-200"
                >
                  <span className="inline-flex items-center gap-1.5">
                    {showAdvanced ? (
                      <ChevronDown className="h-3.5 w-3.5" />
                    ) : (
                      <ChevronRight className="h-3.5 w-3.5" />
                    )}
                    Advanced options
                  </span>
                  {willUseDistrobox && (
                    <span className="text-[11px] text-neutral-500 dark:text-neutral-400">
                      Runs in Distrobox ({config?.distrobox_container || "recomp-dev"})
                    </span>
                  )}
                </button>

                {showAdvanced && (
                  <div className="space-y-3 border-t border-neutral-200 px-3.5 py-3 dark:border-neutral-800">
                    {optionalFields.map((field) => {
                      const value = activeValues[field.key] ?? "";
                      const inputId = `recomp-${activeTool.id}-${field.key}`;
                      return (
                        <div key={field.key} className="space-y-1">
                          <label
                            htmlFor={inputId}
                            className="block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                          >
                            {field.label}
                          </label>
                          <input
                            id={inputId}
                            value={value}
                            onChange={(e) =>
                              onUpdateInput(activeTool.id, field.key, e.target.value)
                            }
                            placeholder={field.placeholder}
                            className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-1.5 font-mono text-xs text-neutral-900 placeholder:text-neutral-400 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-950 dark:text-neutral-100"
                          />
                        </div>
                      );
                    })}

                    {activeTool.recompiler.working_dir && (
                      <div className="text-xs text-neutral-500 dark:text-neutral-400">
                        Working directory:{" "}
                        <code className="font-mono text-neutral-700 dark:text-neutral-300">
                          {activeTool.recompiler.working_dir}
                        </code>
                      </div>
                    )}

                    <div className="space-y-1">
                      <div className="text-[11px] font-medium text-neutral-500 dark:text-neutral-400">
                        Command preview
                      </div>
                      <pre className="whitespace-pre-wrap break-all rounded-md border border-neutral-200 bg-white p-2.5 font-mono text-xs text-neutral-800 dark:border-neutral-800 dark:bg-neutral-950 dark:text-neutral-200">
                        $ {commandPreview}
                      </pre>
                    </div>
                  </div>
                )}
              </div>

              {/* Action Row */}
              <div className="mt-auto flex flex-wrap items-center justify-between gap-3 pt-2">
                <button
                  type="button"
                  onClick={() => onRunRecompiler(activeTool)}
                  className="inline-flex items-center gap-2 rounded-lg bg-blue-600 px-5 py-2.5 text-sm font-medium text-white transition hover:bg-blue-700 active:bg-blue-800"
                >
                  <Play className="h-4 w-4 fill-current" />
                  Compile
                </button>

                {resolvedExpectedBinary && (
                  <button
                    type="button"
                    onClick={() =>
                      onInjectCompiledOutput(activeTool, resolvedExpectedBinary)
                    }
                    className="inline-flex items-center gap-2 rounded-lg border border-neutral-300 bg-white px-4 py-2.5 text-sm font-medium text-neutral-800 transition hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
                  >
                    <PlusSquare className="h-4 w-4" />
                    Add Output to Steam
                  </button>
                )}
              </div>
                </>
              )}
            </div>
          ) : (
            <div className="flex flex-1 items-center justify-center text-sm text-neutral-500">
              Select a recompiler to configure.
            </div>
          )}
        </div>
      </div>

      {/* Add Custom Recompiler Modal */}
      {showNewToolModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4">
          <form
            onSubmit={handleCreateCustom}
            className="w-full max-w-md rounded-xl border border-neutral-200 bg-white p-6 shadow-xl dark:border-neutral-800 dark:bg-[#16181d]"
          >
            <div className="mb-4 flex items-center justify-between">
              <h3 className="text-base font-semibold text-neutral-900 dark:text-neutral-100">
                Add Custom CLI Recompiler
              </h3>
              <button
                type="button"
                onClick={() => setShowNewToolModal(false)}
                className="rounded-md p-1 text-neutral-500 hover:bg-neutral-100 dark:hover:bg-neutral-800"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="space-y-3.5">
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label
                    htmlFor="custom-tool-name"
                    className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    Name
                  </label>
                  <input
                    id="custom-tool-name"
                    value={toolName}
                    onChange={(e) => setToolName(e.target.value)}
                    required
                    placeholder="MyRecomp"
                    className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                </div>
                <div>
                  <label
                    htmlFor="custom-tool-platform"
                    className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    Console
                  </label>
                  <input
                    id="custom-tool-platform"
                    value={toolPlatform}
                    onChange={(e) => setToolPlatform(e.target.value)}
                    className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 text-sm text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                </div>
              </div>

              <div className="grid grid-cols-3 gap-3">
                <div>
                  <label
                    htmlFor="custom-tool-cmd"
                    className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    Executable
                  </label>
                  <input
                    id="custom-tool-cmd"
                    value={toolCommand}
                    onChange={(e) => setToolCommand(e.target.value)}
                    required
                    className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                </div>
                <div className="col-span-2">
                  <label
                    htmlFor="custom-tool-args"
                    className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                  >
                    Arguments template
                  </label>
                  <input
                    id="custom-tool-args"
                    value={toolArgs}
                    onChange={(e) => setToolArgs(e.target.value)}
                    required
                    className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                  />
                </div>
              </div>

              <div>
                <label
                  htmlFor="custom-tool-wd"
                  className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  Working directory
                </label>
                <input
                  id="custom-tool-wd"
                  value={toolWorkdir}
                  onChange={(e) => setToolWorkdir(e.target.value)}
                  className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                />
              </div>

              <div>
                <label
                  htmlFor="custom-tool-out"
                  className="mb-1 block text-xs font-medium text-neutral-700 dark:text-neutral-300"
                >
                  Expected output binary
                </label>
                <input
                  id="custom-tool-out"
                  value={toolExpectedBin}
                  onChange={(e) => setToolExpectedBin(e.target.value)}
                  className="w-full rounded-lg border border-neutral-300 bg-white px-3 py-2 font-mono text-xs text-neutral-900 focus:border-blue-600 focus:outline-none dark:border-neutral-700 dark:bg-neutral-900 dark:text-neutral-100"
                />
              </div>
            </div>

            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowNewToolModal(false)}
                className="rounded-lg border border-neutral-300 px-4 py-2 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:text-neutral-300 dark:hover:bg-neutral-800"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded-lg bg-blue-600 px-4 py-2 text-xs font-medium text-white hover:bg-blue-700"
              >
                Save Tool
              </button>
            </div>
          </form>
        </div>
      )}
    </div>
  );
};
