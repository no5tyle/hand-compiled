import React, { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  ExternalLink,
  Loader2,
  OctagonX,
  PlusSquare,
  Terminal,
  Trash2,
  XCircle,
} from "lucide-react";
import { api } from "../lib/tauri";
import type {
  JobFinishedEvent,
  JobLogEvent,
  JobStartedEvent,
  LogDependencyHint,
} from "../types";

interface ConsoleViewProps {
  currentJob: JobStartedEvent | null;
  lastFinished: JobFinishedEvent | null;
  logs: JobLogEvent[];
  isRunning: boolean;
  autoSaveLogs: boolean;
  onToggleAutoSaveLogs: (enabled: boolean) => void;
  onExportLog: () => Promise<string | null>;
  onCancelJob: () => void;
  onClearLogs: () => void;
  onInjectOutputToSteam: (binaryPath: string, title: string) => void;
  onOpenInLibrary: (manifestId: string) => void;
}

export const ConsoleView: React.FC<ConsoleViewProps> = ({
  currentJob,
  lastFinished,
  logs,
  isRunning,
  autoSaveLogs,
  onToggleAutoSaveLogs,
  onExportLog,
  onCancelJob,
  onClearLogs,
  onInjectOutputToSteam,
  onOpenInLibrary,
}) => {
  const bottomRef = useRef<HTMLDivElement | null>(null);
  const [depHints, setDepHints] = useState<LogDependencyHint[]>([]);
  const [exporting, setExporting] = useState(false);
  const [lastExportPath, setLastExportPath] = useState<string | null>(null);

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [logs.length]);

  useEffect(() => {
    if (isRunning || !lastFinished || lastFinished.success || lastFinished.cancelled) {
      setDepHints([]);
      return;
    }
    let active = true;
    const lines = logs
      .filter((l) => l.stream !== "system")
      .map((l) => l.line);
    if (lines.length === 0) {
      setDepHints([]);
      return;
    }
    api
      .diagnoseBuildLogs(lines)
      .then((hints) => {
        if (active) setDepHints(hints);
      })
      .catch(() => {
        if (active) setDepHints([]);
      });
    return () => {
      active = false;
    };
  }, [isRunning, lastFinished, logs]);

  return (
    <div className="flex h-full flex-col gap-4 overflow-hidden">
      {/* Header Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-neutral-200 bg-white px-5 py-3.5 dark:border-neutral-800 dark:bg-[#16181d]">
        <div className="min-w-0 space-y-0.5">
          <div className="flex items-center gap-2">
            {isRunning ? (
              <Loader2 className="h-4 w-4 animate-spin text-blue-600 dark:text-blue-400" />
            ) : lastFinished?.success ? (
              <CheckCircle2 className="h-4 w-4 text-emerald-600 dark:text-emerald-400" />
            ) : lastFinished ? (
              <XCircle className="h-4 w-4 text-red-600 dark:text-red-400" />
            ) : (
              <Terminal className="h-4 w-4 text-neutral-500" />
            )}
            <h2 className="text-sm font-semibold text-neutral-900 dark:text-neutral-100">
              {currentJob?.title || "Build Console"}
            </h2>
            {currentJob?.via_distrobox && (
              <span className="rounded bg-neutral-100 px-2 py-0.5 text-[11px] font-medium text-neutral-600 dark:bg-neutral-800 dark:text-neutral-300">
                Distrobox: {currentJob.container}
              </span>
            )}
          </div>
          <p className="truncate font-mono text-xs text-neutral-500 dark:text-neutral-400">
            {currentJob?.command_preview ||
              "Live stdout and stderr output from running recompilers and games."}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <label
            title="Automatically write sanitized build/launch logs to ~/HandCompiled/logs/ when a run finishes"
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-neutral-200 bg-neutral-50 px-2.5 py-1.5 text-xs font-medium text-neutral-700 dark:border-neutral-800 dark:bg-neutral-900 dark:text-neutral-300"
          >
            <input
              type="checkbox"
              checked={autoSaveLogs}
              onChange={(e) => onToggleAutoSaveLogs(e.target.checked)}
              className="h-3.5 w-3.5 rounded accent-blue-600"
            />
            Save logs to file
          </label>

          {logs.length > 0 && (
            <button
              type="button"
              disabled={exporting}
              onClick={async () => {
                setExporting(true);
                try {
                  const savedPath = await onExportLog();
                  if (savedPath) setLastExportPath(savedPath);
                } finally {
                  setExporting(false);
                }
              }}
              className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
            >
              <Download className="h-3.5 w-3.5" />
              {exporting ? "Exporting..." : "Export PR Log"}
            </button>
          )}

          {isRunning && (
            <button
              type="button"
              onClick={onCancelJob}
              className="inline-flex items-center gap-1.5 rounded-lg border border-red-300 bg-red-50 px-3 py-1.5 text-xs font-medium text-red-700 hover:bg-red-100 dark:border-red-900 dark:bg-red-950/40 dark:text-red-300"
            >
              <OctagonX className="h-3.5 w-3.5" />
              Cancel
            </button>
          )}

          {!isRunning && lastFinished?.registered_manifest && (
            <button
              type="button"
              onClick={() =>
                onOpenInLibrary(lastFinished.registered_manifest!.id)
              }
              className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-800 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-100 dark:hover:bg-neutral-700"
            >
              Open in Library
            </button>
          )}

          {!isRunning && lastFinished?.success && lastFinished.output_binary && (
            <button
              type="button"
              onClick={() =>
                onInjectOutputToSteam(
                  lastFinished.output_binary!,
                  currentJob?.title.replace(
                    /^(Install Port|Compile|Recompile|Launch):\s*/,
                    ""
                  ) || "Compiled Recomp"
                )
              }
              className="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-blue-700"
            >
              <PlusSquare className="h-3.5 w-3.5" />
              Add Output to Steam
            </button>
          )}

          <button
            type="button"
            onClick={() => {
              setLastExportPath(null);
              onClearLogs();
            }}
            className="inline-flex items-center gap-1.5 rounded-lg border border-neutral-300 bg-white px-3 py-1.5 text-xs font-medium text-neutral-700 hover:bg-neutral-100 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200 dark:hover:bg-neutral-700"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Clear
          </button>
        </div>
      </div>

      {lastExportPath && (
        <div className="rounded-lg border border-emerald-300 bg-emerald-50 px-3.5 py-2 text-xs text-emerald-900 dark:border-emerald-900/70 dark:bg-emerald-950/35 dark:text-emerald-200">
          Saved sanitized PR verification log to{" "}
          <code className="font-mono font-semibold">{lastExportPath}</code>
        </div>
      )}

      {/* Log Stream */}
      <div className="bp-scroll flex-1 overflow-y-auto rounded-xl border border-neutral-200 bg-neutral-50 p-4 font-mono text-xs leading-relaxed dark:border-neutral-800 dark:bg-[#111317]">
        {logs.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-neutral-400 dark:text-neutral-500">
            <Terminal className="mb-2 h-7 w-7 opacity-60" />
            <p className="font-sans text-sm">
              No active build output. Start a compilation or launch a game to view logs.
            </p>
          </div>
        ) : (
          <div className="space-y-1">
            {logs.map((entry, idx) => {
              const lineColor =
                entry.stream === "stderr"
                  ? "text-red-700 dark:text-red-400"
                  : entry.stream === "system"
                  ? "text-neutral-500 dark:text-neutral-400"
                  : "text-neutral-900 dark:text-neutral-200";
              return (
                <div key={`${entry.timestamp}-${idx}`} className="flex gap-3">
                  <span className="shrink-0 select-none text-neutral-400 dark:text-neutral-600">
                    {(() => {
                      const d = new Date(entry.timestamp);
                      return Number.isNaN(d.getTime())
                        ? entry.timestamp.slice(11, 19)
                        : d.toLocaleTimeString([], {
                            hour12: false,
                            hour: "2-digit",
                            minute: "2-digit",
                            second: "2-digit",
                          });
                    })()}
                  </span>
                  <span className="w-12 shrink-0 select-none text-[10px] font-semibold uppercase tracking-wide text-neutral-400 dark:text-neutral-500 pt-0.5">
                    {entry.stream}
                  </span>
                  <span className={`whitespace-pre-wrap break-words ${lineColor}`}>
                    {entry.line}
                  </span>
                </div>
              );
            })}

            {lastFinished && !isRunning && (
              <div
                className={`mt-3 rounded-lg border px-3 py-2 font-sans text-xs font-medium ${
                  lastFinished.success
                    ? "border-emerald-300 bg-emerald-50 text-emerald-800 dark:border-emerald-900/80 dark:bg-emerald-950/30 dark:text-emerald-300"
                    : "border-red-300 bg-red-50 text-red-800 dark:border-red-900/80 dark:bg-red-950/30 dark:text-red-300"
                }`}
              >
                {lastFinished.cancelled
                  ? "Build cancelled."
                  : lastFinished.success
                  ? `Completed in ${(lastFinished.duration_ms / 1000).toFixed(2)}s.${
                      lastFinished.output_binary
                        ? ` Output: ${lastFinished.output_binary}`
                        : ""
                    }`
                  : `Exited with code ${lastFinished.exit_code ?? "error"} after ${(
                      lastFinished.duration_ms / 1000
                    ).toFixed(2)}s.`}
              </div>
            )}

            {!isRunning && depHints.length > 0 && (
              <div className="mt-2.5 rounded-lg border border-amber-300 bg-amber-50 p-3 font-sans text-xs text-amber-950 dark:border-amber-900/70 dark:bg-amber-950/35 dark:text-amber-200">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 font-semibold">
                    <AlertTriangle className="h-3.5 w-3.5 text-amber-600 dark:text-amber-400" />
                    Possible missing or undeclared{" "}
                    {depHints.length === 1 ? "dependency" : "dependencies"}
                  </span>
                  <a
                    href={`https://github.com/no5tyle/hand-compiled-catalog/issues/new?title=${encodeURIComponent(
                      `[Missing Dependency] ${currentJob?.manifest_id || "catalog"}: ${depHints
                        .map((h) => h.dep_id)
                        .join(", ")}`
                    )}&body=${encodeURIComponent(
                      `Detected missing dependency pattern(s) during build:\n\n${depHints
                        .map((h) => `- \`${h.dep_id}\` (${h.label}) — matched \`${h.matched_pattern}\``)
                        .join("\n")}`
                    )}`}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 font-medium underline underline-offset-2"
                  >
                    Report to Catalog
                    <ExternalLink className="h-3 w-3" />
                  </a>
                </div>
                <ul className="mt-2 space-y-1">
                  {depHints.map((hint) => (
                    <li key={hint.dep_id} className="text-[11px]">
                      <span className="font-semibold">{hint.label}</span>{" "}
                      <code className="font-mono">({hint.dep_id})</code> — matched{" "}
                      <code className="font-mono">{hint.matched_pattern}</code>
                    </li>
                  ))}
                </ul>
              </div>
            )}
            <div ref={bottomRef} />
          </div>
        )}
      </div>
    </div>
  );
};
