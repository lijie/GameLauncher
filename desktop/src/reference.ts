/** Pure logic of the reference window: shortcut names, hotkey clashes and stale answers. */
import type { TextEntry } from "./cheat-import";
import type { Version } from "./cheat-library";

export interface Shortcut {
  key: number;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
}
export type Feature = Version["data"]["features"][number];
export interface SheetVersion {
  id: string;
  release: string;
  game_version: string;
  instructions: string;
  features: Feature[];
  entries: TextEntry[];
}
export interface SheetResource {
  id: string;
  name: string;
  kind: "ct" | "trainer" | "text" | "link";
  author: string;
  source_url: string;
  source_status: "unknown" | "reachable" | "login_required" | "unreachable" | "dead";
  notes: string;
  default: boolean;
  version: SheetVersion | null;
}
export interface Sheet {
  game: number;
  title: string;
  resources: SheetResource[];
}
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface Layout {
  rect: Rect | null;
  opacity: number;
  on_top: boolean;
  shortcut: Shortcut | null;
  game: number | null;
}
export interface GameChoice {
  id: number;
  title: string;
}

export const minOpacity = 0.3;

/** The toggle key before anything was saved: Ctrl+Alt+F1. */
export const defaultShortcut: Shortcut = { key: 112, ctrl: true, alt: true, shift: false };

/** Virtual-key codes the launcher accepts, with the names players read on trainers. */
export const keyOptions: [number, string][] = [
  ...Array.from({ length: 24 }, (_, i): [number, string] => [112 + i, "F" + (i + 1)]),
  ...Array.from({ length: 26 }, (_, i): [number, string] => [65 + i, String.fromCharCode(65 + i)]),
  ...Array.from({ length: 10 }, (_, i): [number, string] => [48 + i, String(i)]),
];

const keyName = (key: number) => keyOptions.find(([code]) => code === key)?.[1] ?? "#" + key;

export function shortcutLabel(shortcut: Shortcut | null): string {
  if (!shortcut) return "未启用";
  const parts: string[] = [];
  if (shortcut.ctrl) parts.push("Ctrl");
  if (shortcut.alt) parts.push("Alt");
  if (shortcut.shift) parts.push("Shift");
  return [...parts, keyName(shortcut.key)].join("+");
}

/** A shortcut as the keystroke `GlobalShortcut` registers (`"ctrl+alt+f1"`). */
export function keystrokeOf(shortcut: Shortcut): string {
  const parts: string[] = [];
  if (shortcut.ctrl) parts.push("ctrl");
  if (shortcut.alt) parts.push("alt");
  if (shortcut.shift) parts.push("shift");
  return [...parts, keyName(shortcut.key).toLowerCase()].join("+");
}

/** A combination as a comparable string: modifiers sorted, case and spacing ignored. */
function normalise(combination: string): string {
  const parts = combination.split("+").map(part => part.trim().toLowerCase()).filter(Boolean);
  const modifiers = new Set(["ctrl", "alt", "shift"]);
  const held = parts.filter(part => modifiers.has(part)).sort();
  const keys = parts.filter(part => !modifiers.has(part));
  return [...held, ...keys].join("+");
}

/**
 * Cheat features whose hotkey is the window's toggle key. The global key swallows the press, so
 * such a cheat would never receive it. A hotkey field may list alternatives separated by "/".
 */
export function collisions<T extends { hotkey: string }>(shortcut: Shortcut | null, features: T[]): T[] {
  if (!shortcut) return [];
  const wanted = normalise(shortcutLabel(shortcut));
  return features.filter(feature => feature.hotkey.split(/[/,、]/).some(option => normalise(option) === wanted));
}

/**
 * Wraps a loader so only the answer to the most recent request is shown: switching games while a
 * slower answer is still on its way must never show the previous game's cheats.
 */
export function latestOnly<T>(show: (value: T) => void, fail: (error: unknown) => void = () => {}) {
  let latest = 0;
  return async (request: Promise<T>) => {
    const mine = ++latest;
    try {
      const value = await request;
      if (mine === latest) show(value);
    } catch (error) {
      if (mine === latest) fail(error);
    }
  };
}
