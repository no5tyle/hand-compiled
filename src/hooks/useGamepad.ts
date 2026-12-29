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
const INITIAL_REPEAT_MS = 320;
const REPEAT_INTERVAL_MS = 115;

/**
 * Web Gamepad API hook tailored for Steam Deck, Xbox, DualSense, and generic Linux controllers.
 * Polls `navigator.getGamepads()` via requestAnimationFrame with analog stick deadzone,
 * D-Pad auto-repeat, edge-triggered face/shoulder buttons, and mirrored keyboard controls.
 */
export function useGamepad(onAction: (action: GamepadAction) => void): GamepadStatus {
  const callbackRef = useRef(onAction);
  callbackRef.current = onAction;

  const [status, setStatus] = useState<GamepadStatus>({
    connected: false,
    name: null,
    count: 0,
  });

  useEffect(() => {
    const syncConnected = () => {
      const pads = navigator.getGamepads ? Array.from(navigator.getGamepads()).filter(Boolean) : [];
      const primary = pads[0] ?? null;
      setStatus({
        connected: Boolean(primary),
        name: primary ? cleanGamepadName(primary.id) : null,
        count: pads.length,
      });
    };

    window.addEventListener("gamepadconnected", syncConnected);
    window.addEventListener("gamepaddisconnected", syncConnected);
    syncConnected();

    const prevButtons = new Map<string, boolean>();
    const repeatTimers = new Map<GamepadAction, number>();

    let rafId = 0;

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
      const pads = navigator.getGamepads ? navigator.getGamepads() : [];
      let pad: Gamepad | null = null;
      for (let i = 0; i < pads.length; i++) {
        if (pads[i]?.connected) {
          pad = pads[i];
          break;
        }
      }

      if (pad) {
        const b = (idx: number) => Boolean(pad.buttons[idx]?.pressed);
        const axX = pad.axes[0] ?? 0;
        const axY = pad.axes[1] ?? 0;

        triggerDirWithRepeat("UP", b(12) || axY < -DEADZONE, now);
        triggerDirWithRepeat("DOWN", b(13) || axY > DEADZONE, now);
        triggerDirWithRepeat("LEFT", b(14) || axX < -DEADZONE, now);
        triggerDirWithRepeat("RIGHT", b(15) || axX > DEADZONE, now);

        triggerEdgeButton("CONFIRM", b(0));
        triggerEdgeButton("BACK", b(1));
        triggerEdgeButton("SECONDARY", b(2));
        triggerEdgeButton("TERTIARY", b(3));
        triggerEdgeButton("TAB_PREV", b(4));
        triggerEdgeButton("TAB_NEXT", b(5));
        triggerEdgeButton("START", b(9));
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
