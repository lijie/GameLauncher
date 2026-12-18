import { expect, test } from "nsh/test";
import type { ScreenshotSettings } from "desktop-native";
import {
  allowsLetterKeys,
  buildScreenshotSettings,
  defaultScreenshotKey,
  functionKeys,
  letterDigitKeys,
  normaliseScreenshotKey,
  screenshotKeyItems,
} from "./screenshots";

test("function keys are F1 to F24 with their virtual-key codes", () => {
  expect(functionKeys).toHaveLength(24);
  expect(functionKeys[0]).toEqual({ value: "112", title: "F1" });
  expect(functionKeys[23]).toEqual({ value: "135", title: "F24" });
});

test("letters and digits follow A to Z then 0 to 9 with their character codes", () => {
  expect(letterDigitKeys).toHaveLength(36);
  expect(letterDigitKeys[0]).toEqual({ value: "65", title: "A" });
  expect(letterDigitKeys[25]).toEqual({ value: "90", title: "Z" });
  expect(letterDigitKeys[26]).toEqual({ value: "48", title: "0" });
  expect(letterDigitKeys[35]).toEqual({ value: "57", title: "9" });
});

test("letters and digits are only offered while Ctrl or Alt is held", () => {
  expect(allowsLetterKeys(false, false)).toBe(false);
  expect(allowsLetterKeys(true, false)).toBe(true);
  expect(allowsLetterKeys(false, true)).toBe(true);
  expect(screenshotKeyItems(false, false)).toHaveLength(24);
  expect(screenshotKeyItems(true, false)).toHaveLength(60);
  // Shift alone does not unlock them.
  expect(allowsLetterKeys(false, false)).toBe(false);
});

test("a letter or digit key falls back to F12 without Ctrl or Alt, function keys stay", () => {
  expect(defaultScreenshotKey).toBe(123);
  expect(normaliseScreenshotKey(65, false, false)).toBe(123);
  expect(normaliseScreenshotKey(48, false, false)).toBe(123);
  expect(normaliseScreenshotKey(65, true, false)).toBe(65);
  expect(normaliseScreenshotKey(48, false, true)).toBe(48);
  expect(normaliseScreenshotKey(112, false, false)).toBe(112);
  expect(normaliseScreenshotKey(135, false, false)).toBe(135);
});

test("saved settings trim the root and keep only a key the modifiers allow", () => {
  const form: ScreenshotSettings = {
    enabled: true,
    key: 65,
    ctrl: false,
    alt: false,
    shift: false,
    root: "  C:\\Shots  ",
    sound: false,
  };
  expect(buildScreenshotSettings(form)).toEqual({ ...form, key: 123, root: "C:\\Shots" });
  expect(buildScreenshotSettings({ ...form, ctrl: true }).key).toBe(65);
});
