import React, { useEffect, useState } from "react";
import { CheckCircle2, Loader2, PackageCheck, ShieldAlert } from "lucide-react";
import { api } from "../lib/tauri";
import type { DependencyPreflightReport, EntryDependencies } from "../types";

interface DependencyPanelProps {
  targetKind: "port" | "recompiler";
  entryId: string;
  dependencies?: EntryDependencies;
}

export const DependencyPanel: React.FC<DependencyPanelProps> = ({
  targetKind,
  entryId,
  dependencies,
}) => {
  const [checking, setChecking] = useState(false);
  const [report, setReport] = useState<DependencyPreflightReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setReport(null);
    setError(null);
  }, [targetKind, entryId]);

  const buildDeps = dependencies?.build ?? [];
  const runtimeDeps = dependencies?.runtime ?? [];
  const toolDeps = dependencies?.tools ?? [];
  const totalCount = buildDeps.length + runtimeDeps.length + toolDeps.length;

  if (totalCount === 0) {
    return null;
  }

  const handleCheck = async () => {
    setChecking(true);
    setError(null);
    try {
      const res = await api.checkEntryDependencies(targetKind, entryId);
      setReport(res);
    } catch (e) {
      setError(String(e));
    } finally {
      setChecking(false);
    }
  };

  return (
    <div className="rounded-lg border border-neutral-200 bg-neutral-50/70 p-3.5 dark:border-neutral-800 dark:bg-neutral-900/40">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <PackageCheck className="h-3.5 w-3.5 text-neutral-500 dark:text-neutral-400" />
          <span className="text-xs font-semibold text-neutral-800 dark:text-neutral-200">
            Declared Dependencies
          </span>
          <span className="rounded bg-neutral-200/80 px-1.5 py-0.5 font-mono text-[10px] font-medium text-neutral-700 dark:bg-neutral-800 dark:text-neutral-300">
            {totalCount}
          </span>
        </div>

        <button
          type="button"
          disabled={checking}
          onClick={handleCheck}
          className="inline-flex items-center gap-1.5 rounded-md border border-neutral-300 bg-white px-2.5 py-1 text-[11px] font-medium text-neutral-700 transition hover:bg-neutral-100 disabled:opacity-50 dark:border-neutral-700 dark:bg-[#16181d] dark:text-neutral-200 dark:hover:bg-neutral-800"
        >
          {checking ? (
            <Loader2 className="h-3 w-3 animate-spin" />
          ) : (
            <PackageCheck className="h-3 w-3" />
          )}
          {checking ? "Checking..." : "Check Dependencies"}
        </button>
      </div>

      <div className="mt-2.5 flex flex-wrap gap-1.5">
        {buildDeps.map((dep) => (
          <span
            key={`build-${dep}`}
            className="rounded border border-neutral-200 bg-white px-2 py-0.5 font-mono text-[11px] text-neutral-700 dark:border-neutral-800 dark:bg-[#16181d] dark:text-neutral-300"
          >
            build:{dep}
          </span>
        ))}
        {toolDeps.map((dep) => (
          <span
            key={`tool-${dep}`}
            className="rounded border border-blue-200 bg-blue-50 px-2 py-0.5 font-mono text-[11px] text-blue-800 dark:border-blue-900/60 dark:bg-blue-950/40 dark:text-blue-300"
          >
            tool:{dep}
          </span>
        ))}
        {runtimeDeps.map((dep) => (
          <span
            key={`runtime-${dep}`}
            className="rounded border border-neutral-200 bg-neutral-100 px-2 py-0.5 font-mono text-[11px] text-neutral-700 dark:border-neutral-800 dark:bg-neutral-800/80 dark:text-neutral-300"
          >
            runtime:{dep}
          </span>
        ))}
      </div>

      {error && (
        <p className="mt-2.5 text-xs text-red-700 dark:text-red-400">{error}</p>
      )}

      {report && (
        <div className="mt-3 space-y-2 border-t border-neutral-200 pt-2.5 dark:border-neutral-800">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <span className="inline-flex items-center gap-1.5 font-medium">
              {report.all_satisfied ? (
                <>
                  <CheckCircle2 className="h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400" />
                  <span className="text-emerald-800 dark:text-emerald-300">
                    All declared dependencies satisfied
                  </span>
                </>
              ) : (
                <>
                  <ShieldAlert className="h-3.5 w-3.5 text-amber-600 dark:text-amber-400" />
                  <span className="text-amber-800 dark:text-amber-300">
                    Missing dependencies detected
                  </span>
                </>
              )}
            </span>
            <span className="text-[11px] text-neutral-500 dark:text-neutral-400">
              {report.distro_pretty}
              {report.via_distrobox && report.container
                ? ` (${report.container})`
                : ""}
            </span>
          </div>

          {report.items.length > 0 && (
            <div className="grid grid-cols-1 gap-1 sm:grid-cols-2">
              {report.items.map((item) => (
                <div
                  key={`${item.scope}-${item.id}`}
                  className="flex items-center justify-between gap-2 rounded border border-neutral-200 bg-white px-2.5 py-1.5 text-[11px] dark:border-neutral-800 dark:bg-[#16181d]"
                >
                  <span className="truncate font-medium text-neutral-800 dark:text-neutral-200">
                    {item.label}
                  </span>
                  <span
                    className={`shrink-0 font-mono text-[10px] font-semibold ${
                      item.satisfied
                        ? "text-emerald-700 dark:text-emerald-400"
                        : "text-amber-700 dark:text-amber-400"
                    }`}
                  >
                    {item.satisfied ? "OK" : "MISSING"}
                  </span>
                </div>
              ))}
            </div>
          )}

          {report.install_command && (
            <div className="space-y-1">
              <div className="text-[11px] text-neutral-500 dark:text-neutral-400">
                Auto-installed during Distrobox builds, or run manually:
              </div>
              <pre className="whitespace-pre-wrap break-all rounded border border-neutral-200 bg-white p-2 font-mono text-[11px] text-neutral-800 dark:border-neutral-800 dark:bg-neutral-950 dark:text-neutral-200">
                {report.install_command}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
