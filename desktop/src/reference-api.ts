import type { ReferenceShortcut } from "desktop-native";
import { nativeDesktop } from "./desktop-client";
import type { GameChoice, Layout, Sheet, Shortcut } from "./reference";

/** What the reference window and the controls that open it read from the core. */
export interface ReferenceApi {
  /** The saved layout: opacity, pin state, toggle key and followed game. */
  state(): Promise<Layout>;
  /** Everything shown for `game`. */
  sheet(game: number): Promise<Sheet>;
  /** Games the window can switch to, without archived entries. */
  games(): Promise<GameChoice[]>;
  /** Remembers the game picked in the window itself. */
  choose(game: number | null): Promise<Layout>;
  /** Remembers the game the toggle key opens, without showing the window. */
  follow(game: number): Promise<Layout>;
  /** Saves the look and toggle key, or rejects with a message. */
  configure(opacity: number, onTop: boolean, shortcut: Shortcut | null): Promise<Layout>;
  /** Rejects a toggle key the launcher cannot use. */
  checkShortcut(shortcut: Shortcut | null): Promise<void>;
  /** Whether the foreground app is a Direct3D exclusive-fullscreen game. */
  fullscreen(): Promise<boolean>;
}

function toNative(shortcut: Shortcut | null): ReferenceShortcut | null {
  return shortcut
    ? { key: shortcut.key, ctrl: shortcut.ctrl, alt: shortcut.alt, shift: shortcut.shift }
    : null;
}

/** The reference window's core calls through the app's one native `Desktop`. */
export function nativeReferenceApi(): ReferenceApi {
  const desktop = () => nativeDesktop();
  return {
    state: async () => (await desktop().referenceState()) as Layout,
    sheet: async (game) => (await desktop().referenceSheet(game)) as Sheet,
    games: async () => (await desktop().referenceGames()) as GameChoice[],
    choose: async (game) => (await desktop().referenceChoose(game)) as Layout,
    follow: async (game) => (await desktop().referenceFollow(game)) as Layout,
    configure: async (opacity, onTop, shortcut) =>
      (await desktop().referenceConfigure(opacity, onTop, toNative(shortcut))) as Layout,
    checkShortcut: async (shortcut) => {
      await desktop().referenceCheckShortcut(toNative(shortcut));
    },
    fullscreen: async () => desktop().referenceFullscreen(),
  };
}
