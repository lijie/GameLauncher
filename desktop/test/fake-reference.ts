import { signal } from "nsh";
import type { ReferenceApi } from "../src/reference-api";
import type { ShortcutRegistry } from "../src/reference-controller";
import { defaultShortcut, shortcutLabel, type GameChoice, type Layout, type Sheet, type Shortcut } from "../src/reference";

/** The fake reference core's seed, given to the harness through `host.params.fakeReference`. */
export interface FakeReferenceConfig {
  /** The persisted layout the app starts with. */
  layout?: Partial<Layout>;
  games?: GameChoice[];
  /** Sheets by game id. */
  sheets?: Record<string, Sheet>;
  /** Games whose sheet fails to load, with the message. */
  sheetErrors?: Record<string, string>;
  /** The game in front is a Direct3D exclusive-fullscreen game. */
  fullscreen?: boolean;
  /** The system refuses every toggle key (another program holds it). */
  shortcutsTaken?: boolean;
  /** The screenshot settings' key, which the launcher refuses as the toggle key. */
  screenshotShortcut?: Shortcut;
  /** The saved state arrives only when the harness releases it (a slow disk read). */
  stateDelayed?: boolean;
}

function invalidShortcut(shortcut: Shortcut): string | null {
  const functionKey = shortcut.key >= 112 && shortcut.key <= 135;
  const letterOrDigit =
    (shortcut.key >= 65 && shortcut.key <= 90) || (shortcut.key >= 48 && shortcut.key <= 57);
  if (functionKey || (letterOrDigit && (shortcut.ctrl || shortcut.alt))) return null;
  return "请选择功能键，或使用 Ctrl/Alt 搭配字母或数字";
}

const same = (a: Shortcut, b: Shortcut): boolean =>
  a.key === b.key && a.ctrl === b.ctrl && a.alt === b.alt && a.shift === b.shift;

/** An in-memory reference core for UI tests, driven by the harness's launch parameters. */
export function createFakeReferenceApi(config: FakeReferenceConfig): ReferenceApi & {
  calls: () => string;
  releaseState: () => void;
} {
  const log = signal("");
  let release: (() => void) | null = null;
  const record = (entry: string) => log.set(log() === "" ? entry : log() + "|" + entry);
  const state: Layout = {
    rect: null,
    opacity: 0.92,
    on_top: true,
    shortcut: { ...defaultShortcut },
    game: null,
    ...config.layout,
  };
  const copy = (): Layout => ({ ...state, shortcut: state.shortcut ? { ...state.shortcut } : null });
  const games = config.games ?? [];

  return {
    calls: () => log(),
    releaseState: () => {
      release?.();
      release = null;
    },
    async state() {
      record("state");
      const snapshot = copy();
      if (config.stateDelayed) {
        await new Promise<void>((resolve) => {
          release = resolve;
        });
      }
      return snapshot;
    },
    async sheet(game: number) {
      record("sheet:" + game);
      const failure = config.sheetErrors?.[String(game)];
      if (failure) throw new Error(failure);
      return (
        config.sheets?.[String(game)] ?? {
          game,
          title: games.find((entry) => entry.id === game)?.title ?? String(game),
          resources: [],
        }
      );
    },
    async games() {
      record("games");
      return games;
    },
    async choose(game: number | null) {
      record("choose:" + game);
      state.game = game;
      return copy();
    },
    async follow(game: number) {
      record("follow:" + game);
      state.game = game;
      return copy();
    },
    async configure(opacity, onTop, shortcut) {
      record("configure:" + opacity + ":" + onTop + ":" + (shortcut ? shortcutLabel(shortcut) : "off"));
      if (opacity < 0.3 || opacity > 1) throw new Error("透明度须在 30% 到 100% 之间");
      const problem = shortcut ? invalidShortcut(shortcut) : null;
      if (problem) throw new Error(problem);
      state.opacity = opacity;
      state.on_top = onTop;
      state.shortcut = shortcut ? { ...shortcut } : null;
      return copy();
    },
    async checkShortcut(shortcut) {
      record("checkShortcut:" + (shortcut ? shortcutLabel(shortcut) : "off"));
      if (!shortcut) return;
      const problem = invalidShortcut(shortcut);
      if (problem) throw new Error(problem);
      if (config.screenshotShortcut && same(config.screenshotShortcut, shortcut)) {
        throw new Error(shortcutLabel(shortcut) + " 已是截图快捷键，请换一个");
      }
    },
    async fullscreen() {
      record("fullscreen");
      return Boolean(config.fullscreen);
    },
  };
}

/** A fake global shortcut registry: records registered keys and lets the harness press them. */
export function createFakeShortcuts(config: FakeReferenceConfig): ShortcutRegistry & {
  press(): void;
  joined: () => string;
} {
  const handlers = new Map<string, () => void>();
  const keys = signal("");
  const update = () => keys.set([...handlers.keys()].join(","));
  return {
    async register(keystroke, onPress) {
      if (config.shortcutsTaken) return false;
      handlers.set(keystroke, onPress);
      update();
      return true;
    },
    unregister(keystroke) {
      handlers.delete(keystroke);
      update();
    },
    press() {
      let last: (() => void) | undefined;
      handlers.forEach((value) => {
        last = value;
      });
      if (last) last();
    },
    joined: () => keys(),
  };
}
