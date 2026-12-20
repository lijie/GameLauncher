import { effect, signal, Storage } from "nsh";
import type { LogsApi } from "../logs-api";
import type { PauseReason } from "./types";

/** Device-local storage key storing manual motion pause (`"1"` = paused). */
export const MOTION_PAUSED_STORAGE_KEY = "game-launcher-skin-motion-paused";

/** Minimal async storage contract so unit tests can inject stand-ins. */
export interface MotionStorage {
  getItem(key: string): Promise<string | null>;
  setItem(key: string, value: string): Promise<void>;
  removeItem(key: string): Promise<void>;
}

/** Main window visibility/focus fields consumed by the backdrop motion controller. */
export interface BackdropWindowState {
  focused: boolean;
  minimized: boolean;
  visible: boolean;
}

export type BackdropRenderMode = "none" | "shader" | "static";

export interface BackdropMotionSnapshot {
  skinHasAnimatedBackdrop: boolean;
  /** `null` (e.g. headless runs without a platform window) defaults to active/focused/visible. */
  windowState: BackdropWindowState | null;
  reduceMotion: boolean;
  userPaused: boolean;
  shadersAvailable: boolean;
  shaderFailed: boolean;
}

export interface BackdropMotionState {
  renderMode: BackdropRenderMode;
  shouldAnimate: boolean;
  pauseReasons: PauseReason[];
}

export interface MotionLogEntry {
  level: "warn" | "error" | "debug";
  message: string;
}

const DEFAULT_WINDOW_STATE: BackdropWindowState = {
  focused: true,
  minimized: false,
  visible: true,
};

const userPausedSignal = signal(false);
let motionChosen = false;

/** Whether the user manually paused animated skin backdrops (reactive). */
export const motionPaused = () => userPausedSignal();

/** Loads the saved manual motion preference without overriding a newer session toggle. */
export async function restoreMotionPreference(
  storage: MotionStorage = Storage,
): Promise<void> {
  const saved = await storage.getItem(MOTION_PAUSED_STORAGE_KEY).catch(() => null);
  if (motionChosen) return;
  userPausedSignal.set(saved === "1");
}

/** Persists the user's manual motion pause choice to device-local storage. */
export function setMotionPaused(
  paused: boolean,
  storage: MotionStorage = Storage,
): void {
  motionChosen = true;
  userPausedSignal.set(paused);
  const op = paused
    ? storage.setItem(MOTION_PAUSED_STORAGE_KEY, "1")
    : storage.removeItem(MOTION_PAUSED_STORAGE_KEY);
  op.catch(() => undefined);
}

/** Resets module-level preference state (for tests only). */
export function resetMotionPreferenceForTest(): void {
  motionChosen = false;
  userPausedSignal.set(false);
}

/**
 * Pure truth table determining whether the backdrop submits shader frames.
 * Transient window pause reasons never mutate `userPaused`.
 */
export function evaluateBackdropMotion(
  snapshot: BackdropMotionSnapshot,
): BackdropMotionState {
  const renderMode: BackdropRenderMode = !snapshot.skinHasAnimatedBackdrop
    ? "none"
    : !snapshot.shadersAvailable || snapshot.shaderFailed
      ? "static"
      : "shader";

  const win = snapshot.windowState ?? DEFAULT_WINDOW_STATE;
  const pauseReasons: PauseReason[] = [];
  if (snapshot.reduceMotion) pauseReasons.push("reduce_motion");
  if (snapshot.userPaused) pauseReasons.push("user_paused");
  if (!win.focused) pauseReasons.push("window_unfocused");
  if (win.minimized) pauseReasons.push("window_minimized");
  if (!win.visible) pauseReasons.push("window_hidden");

  return {
    renderMode,
    shouldAnimate: renderMode === "shader" && pauseReasons.length === 0,
    pauseReasons,
  };
}

/**
 * Computes edge-triggered log entries when `renderMode` or `pauseReasons` changes.
 * Emits nothing when consecutive states are identical.
 */
export function formatMotionEdgeLogs(
  prev: BackdropMotionState | null,
  next: BackdropMotionState,
  snapshot: BackdropMotionSnapshot,
): MotionLogEntry[] {
  const logs: MotionLogEntry[] = [];
  const prevMode = prev?.renderMode ?? null;
  const prevReasons = prev ? prev.pauseReasons.join(",") : null;
  const nextReasons = next.pauseReasons.join(",");

  if (prevMode !== next.renderMode) {
    if (next.renderMode === "static") {
      if (snapshot.shaderFailed) {
        logs.push({
          level: "error",
          message: "skins: shader runtime error; falling back to static backdrop",
        });
      } else if (!snapshot.shadersAvailable) {
        logs.push({
          level: "warn",
          message: "skins: shadersAvailable() is false; falling back to static backdrop",
        });
      }
    } else if (prevMode !== null) {
      logs.push({
        level: "debug",
        message: `skins: backdrop renderMode changed ${prevMode} -> ${next.renderMode}`,
      });
    }
  }

  if (prevReasons !== nextReasons) {
    if (prev !== null || next.pauseReasons.length > 0) {
      logs.push({
        level: "debug",
        message: `skins: backdrop pauseReasons=[${nextReasons}] shouldAnimate=${next.shouldAnimate}`,
      });
    }
  }

  return logs;
}

export interface BackdropMotionControllerInputs {
  skinHasAnimatedBackdrop: () => boolean;
  windowState: () => BackdropWindowState | null;
  reduceMotion: () => boolean;
  userPaused: () => boolean;
  shadersAvailable: () => boolean;
  shaderFailed: () => boolean;
  /** Injected logger (`nativeLogsApi().uiLog`); defaults to no-op and never calls `nativeDesktop()`. */
  logger?: Pick<LogsApi, "uiLog"> | null;
}

export interface BackdropMotionController {
  state: () => BackdropMotionState;
  renderMode: () => BackdropRenderMode;
  shouldAnimate: () => boolean;
  pauseReasons: () => PauseReason[];
}

/** Reactive backdrop motion controller with edge-only logging. */
export function createBackdropMotionController(
  inputs: BackdropMotionControllerInputs,
): BackdropMotionController {
  const readSnapshot = (): BackdropMotionSnapshot => ({
    skinHasAnimatedBackdrop: inputs.skinHasAnimatedBackdrop(),
    windowState: inputs.windowState(),
    reduceMotion: inputs.reduceMotion(),
    userPaused: inputs.userPaused(),
    shadersAvailable: inputs.shadersAvailable(),
    shaderFailed: inputs.shaderFailed(),
  });

  const current = (): BackdropMotionState => evaluateBackdropMotion(readSnapshot());

  let previous: BackdropMotionState | null = null;
  const log = inputs.logger?.uiLog;

  effect(() => {
    const snap = readSnapshot();
    const next = evaluateBackdropMotion(snap);
    if (log) {
      const entries = formatMotionEdgeLogs(previous, next, snap);
      for (const entry of entries) {
        void log(entry.level, entry.message).catch(() => undefined);
      }
    }
    previous = next;
  });

  return {
    state: current,
    renderMode: () => current().renderMode,
    shouldAnimate: () => current().shouldAnimate,
    pauseReasons: () => current().pauseReasons,
  };
}
