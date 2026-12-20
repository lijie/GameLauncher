import { batch, setColorScheme, setTheme, signal, Storage, type Theme } from "nsh";
import { Scrollbar, type ScrollbarTheme } from "nsh/base";
import type { LogsApi } from "./logs-api";
import { findSkin, type AppearanceId, type SkinDefinition } from "./skins";

/** The appearance the player chose: one of the base modes or a built-in skin id. */
export type ThemeChoice = AppearanceId;

/** Injectable side-effects seam so tests can verify rollback and error handling without mutating globals. */
export interface ThemeRuntime {
  setTheme(theme: Theme | null): void;
  setColorScheme(scheme: "light" | "dark" | "system"): void;
  setScrollbarTheme(theme?: ScrollbarTheme | null): void;
  storage: Pick<typeof Storage, "getItem" | "setItem" | "removeItem">;
  logger: Pick<LogsApi, "uiLog">["uiLog"] | null;
}

const defaultRuntime: ThemeRuntime = {
  setTheme: (theme) => setTheme(theme),
  setColorScheme: (scheme) => setColorScheme(scheme),
  setScrollbarTheme: (theme) => Scrollbar.setTheme(theme),
  storage: Storage,
  logger: null,
};

let runtime: ThemeRuntime = { ...defaultRuntime };

/** The `Storage` key of the choice (device-local, never synced). */
const themeKey = "game-launcher-theme";

const choice = signal<AppearanceId>("system");
/** The player chose in this session, so a late restore must not undo it. */
let chosen = false;

function log(level: "warn" | "error" | "debug", message: string): void {
  const fn = runtime.logger;
  if (!fn) return;
  void fn(level, message).catch(() => undefined);
}

/** The appearance choice shown (reactive). */
export const themeChoice = () => choice();

/** The currently active built-in skin, or `null` for `light` / `dark` / `system` (reactive). */
export function activeSkin(): SkinDefinition | null {
  return findSkin(choice());
}

/** Connects the shared desktop UI logger once `nativeDesktop()` has initialized. */
export function bindThemeLogger(uiLog: LogsApi["uiLog"] | null): void {
  runtime = { ...runtime, logger: uiLog };
}

/** Overrides theme side-effects for automated tests. */
export function configureThemeRuntimeForTest(overrides: Partial<ThemeRuntime>): void {
  runtime = { ...runtime, ...overrides };
}

/** Resets theme state and restores default runtime adapters (for automated tests only). */
export function resetThemeForTest(): void {
  runtime = { ...defaultRuntime };
  chosen = false;
  choice.set("system");
}

function applyAppearance(next: AppearanceId): boolean {
  const prev = choice();
  if (next === "system" || next === "light" || next === "dark") {
    try {
      runtime.setTheme(null);
    } catch (error) {
      log(
        "error",
        `skins: setTheme(null) failed for "${next}": ${error instanceof Error ? error.message : String(error)}`,
      );
      return false;
    }
    batch(() => {
      runtime.setColorScheme(next);
      runtime.setScrollbarTheme(null);
      choice.set(next);
    });
    if (prev !== next) log("debug", `skins: appearance changed ${prev} -> ${next}`);
    return true;
  }

  const skin = findSkin(next);
  if (!skin) {
    log("warn", `skins: unknown appearance "${next}"; falling back to "system"`);
    return applyAppearance("system");
  }

  // Apply setTheme() BEFORE mutating colorScheme, scrollbar, or choice signal so errors leave zero half-applied state.
  try {
    runtime.setTheme(skin.theme);
  } catch (error) {
    log(
      "error",
      `skins: setTheme failed for skin "${skin.id}": ${error instanceof Error ? error.message : String(error)}`,
    );
    return false;
  }

  batch(() => {
    runtime.setColorScheme(skin.baseColorScheme);
    runtime.setScrollbarTheme(skin.scrollbarTheme);
    choice.set(skin.id);
  });
  if (prev !== skin.id) log("debug", `skins: appearance changed ${prev} -> ${skin.id}`);
  return true;
}

/** Applies the saved choice; until it is read (or for unknown ids) the app follows the system. */
export async function restoreTheme(): Promise<void> {
  const saved = await runtime.storage.getItem(themeKey).catch(() => null);
  if (chosen || saved === null) return;
  if (saved === "light" || saved === "dark" || findSkin(saved) !== null) {
    applyAppearance(saved as AppearanceId);
    return;
  }
  log("warn", `skins: unknown saved theme "${saved}"; falling back to "system"`);
}

/** Shows the app in `next` at once and remembers it for the next launch. */
export function chooseTheme(next: AppearanceId): void {
  chosen = true;
  const applied = applyAppearance(next);
  if (!applied) return;
  const saving =
    next === "system"
      ? runtime.storage.removeItem(themeKey)
      : runtime.storage.setItem(themeKey, next);
  // Keep the choice for this session when storage refuses it.
  saving.catch(() => undefined);
}
