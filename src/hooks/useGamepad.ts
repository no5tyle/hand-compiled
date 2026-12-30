import { useEffect, useRef, useState } from "react";

export type GamepadAction =
  | "UP"
  | "DOWN"
  | "LEFT"
  | "RIGHT"
  | "CONFIRM" // A / Cross
  | "BACK" // B / Circle
  | "SECONDARY" // X / Square
  | "TERTIARY" // Y / Triangle
  | "TAB_PREV" // LB / L1
  | "TAB_NEXT" // RB / R1
  | "START"; // Start / Menu

export interface GamepadStatus {
  connected: boolean;
  name: string | null;
  count: number;
}

const DEADZONE = 0.45;
const SCROLL_DEADZONE = 0.2;
const INITIAL_REPEAT_MS = 320;
const REPEAT_INTERVAL_MS = 115;

export interface UseGamepadOptions {
  onScroll?: (deltaY: number) => void;
}

/**
 * Web Gamepad API hook tailored for Steam Deck, Xbox, DualSense, and generic Linux controllers.
 * Polls all connected pads via requestAnimationFrame with analog stick deadzone,
 * hat-axis D-pad fallback (axes[6]/axes[7]), D-Pad auto-repeat, edge-triggered face/shoulder buttons,
 * right-stick continuous scrolling, and mirrored keyboard controls.
 */
export function useGamepad(
  onAction: (action: GamepadAction) => void,
  options?: UseGamepadOptions
): GamepadStatus {
  const callbackRef = useRef(onAction);
  callbackRef.current = onAction;
  const scrollRef = useRef(options?.onScroll);
  scrollRef.current = options?.onScroll;

  const [status, setStatus] = useState<GamepadStatus>({
    connected: false,
    name: null,
    count: 0,
  });

  useEffect(() => {
    let lastConnected = false;
    let lastName: string | null = null;
    let lastCount = 0;

    const getConnectedPads = (): Gamepad[] => {
      if (!navigator.getGamepads) return [];
      const raw = navigator.getGamepads();
      const connected: Gamepad[] = [];
      for (let i = 0; i < raw.length; i++) {
        const p = raw[i];
        if (p && p.connected) connected.push(p);
      }
      return connected;
    };

    const syncConnected = () => {
      const pads = getConnectedPads();
      const primary = pads[0] ?? null;
      const connected = Boolean(primary);
      const name = primary ? cleanGamepadName(primary.id) : null;
      const count = pads.length;
      if (connected !== lastConnected || name !== lastName || count !== lastCount) {
        lastConnected = connected;
        lastName = name;
        lastCount = count;
        setStatus({ connected, name, count });
      }
    };

    window.addEventListener("gamepadconnected", syncConnected);
    window.addEventListener("gamepaddisconnected", syncConnected);
    syncConnected();

    const prevButtons = new Map<string, boolean>();
    const repeatTimers = new Map<GamepadAction, number>();

    let rafId = 0;
    let lastFrameTime = performance.now();

    const triggerDirWithRepeat = (action: GamepadAction, pressed: boolean, now: number) => {
      const wasPressed = prevButtons.get(action) ?? false;
      if (pressed && !wasPressed) {
        callbackRef.current(action);
        repeatTimers.set(action, now + INITIAL_REPEAT_MS);
      } else if (pressed && wasPressed) {
        const nextAt = repeatTimers.get(action) ?? Infinity;
        if (now >= nextAt) {
          callbackRef.current(action);
          repeatTimers.set(action, now + REPEAT_INTERVAL_MS);
        }
      } else if (!pressed && wasPressed) {
        repeatTimers.delete(action);
      }
      prevButtons.set(action, pressed);
    };

    const triggerEdgeButton = (action: GamepadAction, pressed: boolean) => {
      const wasPressed = prevButtons.get(action) ?? false;
      if (pressed && !wasPressed) {
        callbackRef.current(action);
      }
      prevButtons.set(action, pressed);
    };

    const poll = (now: number) => {
      const dtSec = Math.min(0.05, Math.max(0.001, (now - lastFrameTime) / 1000));
      lastFrameTime = now;

      const pads = getConnectedPads();
      syncConnected();

      if (pads.length > 0) {
        let up = false;
        let down = false;
        let left = false;
        let right = false;
        let confirm = false;
        let back = false;
        let secondary = false;
        let tertiary = false;
        let tabPrev = false;
        let tabNext = false;
        let start = false;
        let scrollAxis = 0;

        for (const pad of pads) {
          const b = (idx: number) => Boolean(pad.buttons[idx]?.pressed);
          const axX = pad.axes[0] ?? 0;
          const axY = pad.axes[1] ?? 0;
          // Many Linux/WebKitGTK controllers expose the D-pad as hat axes 6 & 7
          const hatX = pad.axes.length > 6 ? (pad.axes[6] ?? 0) : 0;
          const hatY = pad.axes.length > 7 ? (pad.axes[7] ?? 0) : 0;
          const isStandard = pad.mapping === "standard";

          if (b(12) || axY < -DEADZONE || hatY < -DEADZONE) up = true;
          if (b(13) || axY > DEADZONE || hatY > DEADZONE) down = true;
          if (b(14) || axX < -DEADZONE || hatX < -DEADZONE) left = true;
          if (b(15) || axX > DEADZONE || hatX > DEADZONE) right = true;

          if (b(0)) confirm = true;
          if (b(1)) back = true;
          if (b(2)) secondary = true;
          if (b(3)) tertiary = true;
          if (b(4)) tabPrev = true;
          if (b(5)) tabNext = true;
          if (b(9) || (!isStandard && b(7))) start = true;

          const rY = pad.axes.length > 3 ? (pad.axes[3] ?? 0) : 0;
          if (Math.abs(rY) > Math.abs(scrollAxis)) {
            scrollAxis = rY;
          }
        }

        triggerDirWithRepeat("UP", up, now);
        triggerDirWithRepeat("DOWN", down, now);
        triggerDirWithRepeat("LEFT", left, now);
        triggerDirWithRepeat("RIGHT", right, now);

        triggerEdgeButton("CONFIRM", confirm);
        triggerEdgeButton("BACK", back);
        triggerEdgeButton("SECONDARY", secondary);
        triggerEdgeButton("TERTIARY", tertiary);
        triggerEdgeButton("TAB_PREV", tabPrev);
        triggerEdgeButton("TAB_NEXT", tabNext);
        triggerEdgeButton("START", start);

        if (Math.abs(scrollAxis) > SCROLL_DEADZONE && scrollRef.current) {
          const speed = 780;
          scrollRef.current(scrollAxis * speed * dtSec);
        }
      }

      rafId = requestAnimationFrame(poll);
    };

    rafId = requestAnimationFrame(poll);

    const onKeyDown = (ev: KeyboardEvent) => {
      const tag = (ev.target as HTMLElement | null)?.tagName;
      const isTyping = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
      if (isTyping) {
        if (ev.key === "Escape") {
          (ev.target as HTMLElement).blur();
          callbackRef.current("BACK");
        }
        return;
      }

      switch (ev.key) {
        case "ArrowUp":
        case "w":
        case "W":
          ev.preventDefault();
          callbackRef.current("UP");
          break;
        case "ArrowDown":
        case "s":
        case "S":
          ev.preventDefault();
          callbackRef.current("DOWN");
          break;
        case "ArrowLeft":
        case "a":
        case "A":
          ev.preventDefault();
          callbackRef.current("LEFT");
          break;
        case "ArrowRight":
        case "d":
        case "D":
          ev.preventDefault();
          callbackRef.current("RIGHT");
          break;
        case "Enter":
        case " ":
          ev.preventDefault();
          callbackRef.current("CONFIRM");
          break;
        case "Escape":
        case "Backspace":
          ev.preventDefault();
          callbackRef.current("BACK");
          break;
        case "x":
        case "X":
          ev.preventDefault();
          callbackRef.current("SECONDARY");
          break;
        case "y":
        case "Y":
          ev.preventDefault();
          callbackRef.current("TERTIARY");
          break;
        case "q":
        case "Q":
          ev.preventDefault();
          callbackRef.current("TAB_PREV");
          break;
        case "e":
        case "E":
          ev.preventDefault();
          callbackRef.current("TAB_NEXT");
          break;
        case "F11":
          ev.preventDefault();
          callbackRef.current("START");
          break;
      }
    };

    window.addEventListener("keydown", onKeyDown);

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("gamepadconnected", syncConnected);
      window.removeEventListener("gamepaddisconnected", syncConnected);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, []);

  return status;
}

function cleanGamepadName(raw: string): string {
  return raw.replace(/\s*\(STANDARD GAMEPAD.*?\)/i, "").trim().slice(0, 34);
}
