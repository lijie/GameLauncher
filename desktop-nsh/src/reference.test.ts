import { expect, test } from "nsh/test";
import {
  collisions,
  keystrokeOf,
  keyOptions,
  latestOnly,
  minOpacity,
  shortcutLabel,
  type Shortcut,
} from "./reference";

const key = (code: number, mods: Partial<Shortcut> = {}): Shortcut => ({
  key: code,
  ctrl: false,
  alt: false,
  shift: false,
  ...mods,
});

test("key options offer function keys, letters and digits in the order trainers show them", () => {
  expect(keyOptions.length).toBe(60);
  expect(keyOptions[0]).toEqual([112, "F1"]);
  expect(keyOptions[23]).toEqual([135, "F24"]);
  expect(keyOptions[24]).toEqual([65, "A"]);
  expect(keyOptions[49]).toEqual([90, "Z"]);
  expect(keyOptions[50]).toEqual([48, "0"]);
  expect(keyOptions[59]).toEqual([57, "9"]);
});

test("shortcutLabel prints modifiers in Ctrl, Alt, Shift order and a readable key", () => {
  expect(shortcutLabel(null)).toBe("未启用");
  const defaultShortcut = key(112, { ctrl: true, alt: true });
  expect(shortcutLabel(defaultShortcut)).toBe("Ctrl+Alt+F1");
  expect(shortcutLabel(key(90, { ctrl: true, shift: true }))).toBe("Ctrl+Shift+Z");
  expect(shortcutLabel(key(48, { alt: true }))).toBe("Alt+0");
  expect(shortcutLabel(key(77))).toBe("M");
  expect(shortcutLabel(key(200))).toBe("#200");
  expect(minOpacity).toBe(0.3);
});

test("keystrokeOf writes a shortcut the nsh global shortcut parser reads", () => {
  expect(keystrokeOf(key(112, { ctrl: true, alt: true }))).toBe("ctrl+alt+f1");
  expect(keystrokeOf(key(90, { ctrl: true, shift: true }))).toBe("ctrl+shift+z");
  expect(keystrokeOf(key(53, { alt: true }))).toBe("alt+5");
  expect(keystrokeOf(key(113))).toBe("f2");
});

test("collisions finds features whose hotkey is swallowed by the toggle key", () => {
  const toggle = key(112, { ctrl: true, alt: true });
  const features = [
    { name: "fits", hotkey: "Ctrl+Alt+F1" },
    { name: "spacing", hotkey: " ctrl + alt + f1 " },
    { name: "alternate", hotkey: "Ctrl+Alt+F1 / F2" },
    { name: "comma", hotkey: "F2, Ctrl+Alt+F1" },
    { name: "other", hotkey: "Ctrl+F1" },
    { name: "plain", hotkey: "F1" },
    { name: "none", hotkey: "" },
  ];
  expect(collisions(toggle, features).map((feature) => feature.name)).toEqual([
    "fits",
    "spacing",
    "alternate",
    "comma",
  ]);
  expect(collisions(null, features)).toEqual([]);
});

test("latestOnly shows only the answer to the most recent request", async () => {
  const shown: string[] = [];
  const failed: string[] = [];
  const load = latestOnly<string>(
    (value) => shown.push(value),
    (error) => failed.push(String(error)),
  );
  let resolveSlow: (value: string) => void = () => {};
  let rejectStale: (error: string) => void = () => {};
  const slow = new Promise<string>((resolve) => {
    resolveSlow = resolve;
  });
  const stale = new Promise<string>((_, reject) => {
    rejectStale = reject;
  });

  const first = load(slow);
  const second = load(Promise.resolve("new"));
  await second;
  resolveSlow("old");
  await first;
  expect(shown).toEqual(["new"]);

  const staleLoad = load(stale);
  const freshLoad = load(Promise.resolve("fresh"));
  await freshLoad;
  rejectStale("boom");
  await staleLoad;
  expect(shown).toEqual(["new", "fresh"]);
  expect(failed).toEqual([]);
});
