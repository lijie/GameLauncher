import { expect, test } from "nsh/test";
import { findSkin, isValidAppearance } from "./index";
import {
  evaluateBackdropMotion,
  formatMotionEdgeLogs,
  MOTION_PAUSED_STORAGE_KEY,
  motionPaused,
  resetMotionPreferenceForTest,
  restoreMotionPreference,
  setMotionPaused,
  type BackdropMotionSnapshot,
  type MotionStorage,
} from "./motion-controller";
import { QINGYAOSUYUE_PALETTE, qingyaosuyueSkin } from "./qingyaosuyue";
import { compileSkinTheme } from "./theme-compiler";
import {
  chooseTheme,
  configureThemeRuntimeForTest,
  resetThemeForTest,
  restoreTheme,
  themeChoice,
} from "../theme";

function memoryStorage(initial: Record<string, string> = {}): MotionStorage & { data: Record<string, string> } {
  const data = { ...initial };
  return {
    data,
    getItem: async (k) => data[k] ?? null,
    setItem: async (k, v) => {
      data[k] = v;
    },
    removeItem: async (k) => {
      delete data[k];
    },
  };
}

function relativeLuminance(hex: string): number {
  const clean = hex.replace("#", "");
  const r = parseInt(clean.slice(0, 2), 16) / 255;
  const g = parseInt(clean.slice(2, 4), 16) / 255;
  const b = parseInt(clean.slice(4, 6), 16) / 255;
  const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrastRatio(fg: string, bg: string): number {
  const l1 = relativeLuminance(fg);
  const l2 = relativeLuminance(bg);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

const activeSnap = (overrides: Partial<BackdropMotionSnapshot> = {}): BackdropMotionSnapshot => ({
  skinHasAnimatedBackdrop: true,
  windowState: { focused: true, minimized: false, visible: true },
  reduceMotion: false,
  userPaused: false,
  shadersAvailable: true,
  shaderFailed: false,
  ...overrides,
});

const EXPECTED_COLOR_KEYS = [
  "accent",
  "accent-foreground",
  "background",
  "border",
  "card",
  "card-foreground",
  "chart-1",
  "chart-2",
  "chart-3",
  "chart-4",
  "chart-5",
  "destructive",
  "destructive-foreground",
  "foreground",
  "input",
  "md-sys-color-background",
  "md-sys-color-background-end",
  "md-sys-color-background-start",
  "md-sys-color-card",
  "md-sys-color-card-selected",
  "md-sys-color-on-primary",
  "md-sys-color-on-secondary-container",
  "md-sys-color-on-surface",
  "md-sys-color-on-surface-variant",
  "md-sys-color-outline",
  "md-sys-color-outline-variant",
  "md-sys-color-panel",
  "md-sys-color-primary",
  "md-sys-color-scrim",
  "md-sys-color-secondary-container",
  "md-sys-color-surface-container",
  "md-sys-color-surface-container-high",
  "md-sys-color-surface-container-highest",
  "md-sys-color-surface-container-low",
  "md-sys-color-surface-container-lowest",
  "muted",
  "muted-foreground",
  "popover",
  "popover-foreground",
  "primary",
  "primary-foreground",
  "ring",
  "secondary",
  "secondary-foreground",
  "sidebar",
  "sidebar-accent",
  "sidebar-accent-foreground",
  "sidebar-border",
  "sidebar-foreground",
  "sidebar-primary",
  "sidebar-primary-foreground",
  "sidebar-ring",
].sort();

test("evaluateBackdropMotion handles all render modes and 5 pause reasons", () => {
  expect(evaluateBackdropMotion(activeSnap())).toEqual({
    renderMode: "shader",
    shouldAnimate: true,
    pauseReasons: [],
  });

  // null windowState falls back to focused/visible/not-minimized
  expect(evaluateBackdropMotion(activeSnap({ windowState: null }))).toEqual({
    renderMode: "shader",
    shouldAnimate: true,
    pauseReasons: [],
  });

  // Skin without animated backdrop renders "none"
  expect(evaluateBackdropMotion(activeSnap({ skinHasAnimatedBackdrop: false }))).toEqual({
    renderMode: "none",
    shouldAnimate: false,
    pauseReasons: [],
  });

  // No GPU or runtime shader failure falls back to "static"
  expect(evaluateBackdropMotion(activeSnap({ shadersAvailable: false }))).toEqual({
    renderMode: "static",
    shouldAnimate: false,
    pauseReasons: [],
  });
  expect(evaluateBackdropMotion(activeSnap({ shaderFailed: true }))).toEqual({
    renderMode: "static",
    shouldAnimate: false,
    pauseReasons: [],
  });

  // Individual pause reasons
  expect(evaluateBackdropMotion(activeSnap({ reduceMotion: true })).pauseReasons).toEqual([
    "reduce_motion",
  ]);
  expect(evaluateBackdropMotion(activeSnap({ userPaused: true })).pauseReasons).toEqual([
    "user_paused",
  ]);
  expect(
    evaluateBackdropMotion(
      activeSnap({ windowState: { focused: false, minimized: false, visible: true } }),
    ).pauseReasons,
  ).toEqual(["window_unfocused"]);
  expect(
    evaluateBackdropMotion(
      activeSnap({ windowState: { focused: true, minimized: true, visible: true } }),
    ).pauseReasons,
  ).toEqual(["window_minimized"]);
  expect(
    evaluateBackdropMotion(
      activeSnap({ windowState: { focused: true, minimized: false, visible: false } }),
    ).pauseReasons,
  ).toEqual(["window_hidden"]);

  // Combined pause reasons
  const allPaused = evaluateBackdropMotion(
    activeSnap({
      reduceMotion: true,
      userPaused: true,
      windowState: { focused: false, minimized: true, visible: false },
    }),
  );
  expect(allPaused.shouldAnimate).toBe(false);
  expect(allPaused.pauseReasons).toEqual([
    "reduce_motion",
    "user_paused",
    "window_unfocused",
    "window_minimized",
    "window_hidden",
  ]);
});

test("formatMotionEdgeLogs emits only on renderMode or pauseReasons edges", () => {
  const sPlay = activeSnap();
  const stPlay = evaluateBackdropMotion(sPlay);
  expect(formatMotionEdgeLogs(null, stPlay, sPlay)).toEqual([]);
  expect(formatMotionEdgeLogs(stPlay, stPlay, sPlay)).toEqual([]);

  const sUnfocused = activeSnap({
    windowState: { focused: false, minimized: false, visible: true },
  });
  const stUnfocused = evaluateBackdropMotion(sUnfocused);
  const pauseLogs = formatMotionEdgeLogs(stPlay, stUnfocused, sUnfocused);
  expect(pauseLogs.length).toBe(1);
  expect(pauseLogs[0].level).toBe("debug");
  expect(formatMotionEdgeLogs(stUnfocused, stUnfocused, sUnfocused)).toEqual([]);

  const sNoGpu = activeSnap({ shadersAvailable: false });
  const stNoGpu = evaluateBackdropMotion(sNoGpu);
  const warnLogs = formatMotionEdgeLogs(stPlay, stNoGpu, sNoGpu);
  expect(warnLogs.some((e) => e.level === "warn")).toBe(true);
  expect(formatMotionEdgeLogs(stNoGpu, stNoGpu, sNoGpu)).toEqual([]);

  const sErr = activeSnap({ shaderFailed: true });
  const stErr = evaluateBackdropMotion(sErr);
  const errLogs = formatMotionEdgeLogs(stPlay, stErr, sErr);
  expect(errLogs.some((e) => e.level === "error")).toBe(true);
  expect(formatMotionEdgeLogs(stErr, stErr, sErr)).toEqual([]);
});

test("motion preference persists independently and transient unfocus does not overwrite userPaused", async () => {
  resetMotionPreferenceForTest();
  const storage = memoryStorage({ [MOTION_PAUSED_STORAGE_KEY]: "1" });
  await restoreMotionPreference(storage);
  expect(motionPaused()).toBe(true);

  setMotionPaused(false, storage);
  expect(motionPaused()).toBe(false);
  expect(storage.data[MOTION_PAUSED_STORAGE_KEY]).toBeUndefined();

  // Late restore with stale "1" must not undo session toggle
  storage.data[MOTION_PAUSED_STORAGE_KEY] = "1";
  await restoreMotionPreference(storage);
  expect(motionPaused()).toBe(false);

  // Transient window unfocus never mutates motionPaused()
  const state = evaluateBackdropMotion(
    activeSnap({
      userPaused: motionPaused(),
      windowState: { focused: false, minimized: false, visible: true },
    }),
  );
  expect(state.shouldAnimate).toBe(false);
  expect(motionPaused()).toBe(false);
  resetMotionPreferenceForTest();
});

test("compileSkinTheme emits all 52 opaque color keys symmetrically plus radius", () => {
  const theme = compileSkinTheme(QINGYAOSUYUE_PALETTE);
  expect(theme.cssVars.theme?.radius).toBe("1rem");

  const lightKeys = Object.keys(theme.cssVars.light ?? {}).sort();
  const darkKeys = Object.keys(theme.cssVars.dark ?? {}).sort();
  expect(lightKeys.length).toBe(52);
  expect(lightKeys).toEqual(EXPECTED_COLOR_KEYS);
  expect(darkKeys).toEqual(EXPECTED_COLOR_KEYS);
  expect(theme.cssVars.dark).toEqual(theme.cssVars.light);

  for (const key of lightKeys) {
    const val = theme.cssVars.light?.[key];
    expect(typeof val).toBe("string");
    expect(/^#[0-9A-Fa-f]{6}$/.test(String(val))).toBe(true);
  }
  expect(qingyaosuyueSkin.theme).toEqual(theme);
});

test("Qingyaosuyue palette meets WCAG AA contrast on text/button/destructive pairs", () => {
  expect(contrastRatio("#2A3131", "#F3F6F5")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#2A3131", "#F6F9F8")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#2A3131", "#FFFFFF")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#2A3131", "#E3ECEA")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#5B6463", "#F3F6F5")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#5B6463", "#E3ECEA")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#F3F6F5", "#3B5F5C")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#F3F6F5", "#4D6F6D")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#2D4D4A", "#DCE6E5")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#A62C2B", "#F3F6F5")).toBeGreaterThanOrEqual(4.5);
  expect(contrastRatio("#FFFFFF", "#A62C2B")).toBeGreaterThanOrEqual(4.5);

  // Confirm decorative accent colors stay reserved for borders/ornaments (below 4.5:1 on moon white)
  expect(contrastRatio("#BC9B6C", "#F3F6F5")).toBeLessThan(4.5);
  expect(contrastRatio("#7A9493", "#F3F6F5")).toBeLessThan(4.5);
});

test("registry and atomic theme switching handle errors and unknown stored values safely", async () => {
  expect(findSkin("qingyaosuyue")?.id).toBe("qingyaosuyue");
  expect(findSkin("light")).toBeNull();
  expect(findSkin("missing")).toBeNull();
  expect(isValidAppearance("system")).toBe(true);
  expect(isValidAppearance("qingyaosuyue")).toBe(true);
  expect(isValidAppearance("removed-skin")).toBe(false);

  // Unknown stored value falls back silently to "system" with warn log
  resetThemeForTest();
  const logs: Array<{ level: string; message: string }> = [];
  const storage = memoryStorage({ "game-launcher-theme": "legacy-unknown" });
  const schemeCalls: string[] = [];
  const scrollbarCalls: unknown[] = [];
  configureThemeRuntimeForTest({
    storage,
    setTheme: () => undefined,
    setColorScheme: (s) => schemeCalls.push(s),
    setScrollbarTheme: (t) => scrollbarCalls.push(t),
    logger: async (level, message) => {
      logs.push({ level, message });
    },
  });
  await restoreTheme();
  expect(themeChoice()).toBe("system");
  expect(logs.some((l) => l.level === "warn")).toBe(true);

  // Throwing setTheme leaves choice, colorScheme, and scrollbar untouched (zero half-applied state)
  configureThemeRuntimeForTest({
    setTheme: (t) => {
      if (t !== null) throw new TypeError("bad color token");
    },
  });
  chooseTheme("qingyaosuyue");
  expect(themeChoice()).toBe("system");
  expect(schemeCalls).toEqual([]);
  expect(scrollbarCalls).toEqual([]);
  expect(storage.data["game-launcher-theme"]).toBe("legacy-unknown");
  expect(logs.some((l) => l.level === "error")).toBe(true);

  resetThemeForTest();
});
