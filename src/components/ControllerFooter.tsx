import React from "react";
import { Gamepad2, Keyboard } from "lucide-react";
import type { GamepadStatus } from "../hooks/useGamepad";
import type { ActiveTab } from "../types";

interface ControllerFooterProps {
  gamepad: GamepadStatus;
  activeTab: ActiveTab;
  hasActiveJob: boolean;
  isCompact?: boolean;
  portsShowDetail?: boolean;
  settingsPane?: "nav" | "content";
}

function Hint({ keys, label }: { keys: string; label: string }) {
  return (
    <div className="flex shrink-0 items-center gap-1.5 whitespace-nowrap text-xs text-neutral-600 dark:text-neutral-400">
      <kbd className="inline-flex min-w-5 items-center justify-center rounded border border-neutral-300 bg-neutral-100 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-neutral-700 dark:border-neutral-700 dark:bg-neutral-800 dark:text-neutral-200">
        {keys}
      </kbd>
      <span>{label}</span>
    </div>
  );
}

export const ControllerFooter: React.FC<ControllerFooterProps> = ({
  gamepad,
  activeTab,
  hasActiveJob,
  isCompact = false,
  portsShowDetail = false,
  settingsPane = "nav",
}) => {
  return (
    <footer className="flex h-10 shrink-0 items-center justify-between gap-3 border-t border-neutral-200 bg-white px-3 sm:px-5 dark:border-neutral-800 dark:bg-[#14161a]">
      <div className="flex min-w-0 items-center gap-2 text-xs text-neutral-500 dark:text-neutral-400">
        {gamepad.connected ? (
          <>
            <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-600 dark:bg-emerald-500" />
            <Gamepad2 className="h-3.5 w-3.5 shrink-0 text-neutral-700 dark:text-neutral-300" />
            <span className="truncate font-medium text-neutral-800 dark:text-neutral-200">
              {gamepad.name || "Controller connected"}
            </span>
          </>
        ) : (
          <>
            <Keyboard className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">Controller ready · Keyboard navigation active</span>
          </>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-3 sm:gap-4">
        <Hint keys="LB / RB" label="Switch view" />
        <Hint keys="D-Pad" label="Navigate" />
        {activeTab === "library" && (
          <>
            <Hint keys="A" label="Launch" />
            <Hint keys="X" label="Add to Steam" />
          </>
        )}
        {activeTab === "ports" &&
          (isCompact ? (
            portsShowDetail ? (
              <>
                <Hint keys="A" label="Select" />
                <Hint keys="X" label="Install" />
                <Hint keys="B" label="Back" />
              </>
            ) : (
              <Hint keys="A" label="Open" />
            )
          ) : (
            <Hint keys="A" label="Install Port" />
          ))}
        {activeTab === "recompilers" && (
          <>
            <Hint keys="A" label="Compile" />
            <Hint keys="X" label="Add to Steam" />
          </>
        )}
        {activeTab === "console" && (
          <Hint keys="X" label={hasActiveJob ? "Cancel" : "Add to Steam"} />
        )}
        {activeTab === "settings" &&
          (settingsPane === "content" ? (
            <>
              <Hint keys="A" label="Select" />
              <Hint keys="← / B" label="Menu" />
            </>
          ) : (
            <Hint keys="→ / A" label="Open section" />
          ))}
      </div>
    </footer>
  );
};
