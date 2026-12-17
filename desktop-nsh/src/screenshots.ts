/**
 * Pure logic of the screenshot settings form: the key list and the rule that
 * letters and digits need Ctrl or Alt, as the old Tauri dialog had it.
 */
import type { ScreenshotSettings } from "desktop-native";

/** F12: the screenshot shortcut before anything was saved, and the fallback for a letter key. */
export const defaultScreenshotKey = 123;

export interface ScreenshotKeyOption {
  value: string;
  title: string;
}

/** F1–F24: function keys (virtual-key codes 112–135) are always offered. */
export const functionKeys: ScreenshotKeyOption[] = Array.from({ length: 24 }, (_, index) => ({
  value: String(112 + index),
  title: "F" + (index + 1),
}));

/** A–Z then 0–9, offered only while Ctrl or Alt is held (the old "字母和数字" group). */
export const letterDigitKeys: ScreenshotKeyOption[] = [
  ...Array.from({ length: 26 }, (_, index): ScreenshotKeyOption => {
    const letter = String.fromCharCode(65 + index);
    return { value: String(65 + index), title: letter };
  }),
  ...Array.from({ length: 10 }, (_, index): ScreenshotKeyOption => ({
    value: String(48 + index),
    title: String(index),
  })),
];

/** Whether the form offers letters and digits: only with Ctrl or Alt held. */
export function allowsLetterKeys(ctrl: boolean, alt: boolean): boolean {
  return ctrl || alt;
}

/**
 * The key the form keeps after modifiers change: a letter or digit key falls back to F12
 * once neither Ctrl nor Alt is held. Function keys stay.
 */
export function normaliseScreenshotKey(key: number, ctrl: boolean, alt: boolean): number {
  return !allowsLetterKeys(ctrl, alt) && key < 112 ? defaultScreenshotKey : key;
}

/** The key options the form offers for the current modifiers. */
export function screenshotKeyItems(ctrl: boolean, alt: boolean): ScreenshotKeyOption[] {
  return allowsLetterKeys(ctrl, alt) ? [...functionKeys, ...letterDigitKeys] : functionKeys;
}

/** The settings the form saves: the root is trimmed and the key is one the modifiers allow. */
export function buildScreenshotSettings(form: ScreenshotSettings): ScreenshotSettings {
  return {
    ...form,
    key: normaliseScreenshotKey(form.key, form.ctrl, form.alt),
    root: form.root.trim(),
  };
}
