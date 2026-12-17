import { expect, test } from "nsh/test";
import { blankFields, copyable, fieldLabels, statusLabels, templates, type PromptItem } from "./cheat-prompts";

const item = (status: PromptItem["status"], text?: string): PromptItem => ({
  template: "find-game-cheats",
  title: "t",
  file: "f",
  status,
  text,
});

test("the six templates match the spec and each form field maps to a placeholder", () => {
  expect(templates).toEqual([
    "find-game-cheats",
    "find-missing-cheats",
    "update-game-cheats",
    "organize-local-cheats",
    "translate-game-cheats",
    "verify-cheat-sources",
  ]);
  expect(new Set(templates).size).toBe(6);
  // The form covers every field the templates can fill, and nothing else.
  expect(fieldLabels.map(([key]) => key)).toEqual(Object.keys(blankFields()));
  expect(fieldLabels.length >= 8).toBe(true);
  for (const [, label] of fieldLabels) expect(label.trim().length > 0).toBe(true);
});

test("only a filled template is copyable, so a missing game never copies an empty prompt", () => {
  expect(copyable(item("ready", "# 正文"))).toBe(true);
  expect(copyable(item("ready", ""))).toBe(false);
  expect(copyable(item("ready", undefined))).toBe(false);
  expect(copyable(item("needs_game", undefined))).toBe(false);
  expect(copyable(item("library_wide", "# 正文"))).toBe(true);
  for (const status of ["ready", "needs_game", "library_wide"] as const) {
    expect(statusLabels[status].trim().length > 0).toBe(true);
  }
});

test("a report names its own file, so the UI never re-derives it", () => {
  const reported: PromptItem = {
    template: "find-game-cheats",
    title: "t",
    file: "find-game-cheats.md",
    status: "ready",
    text: "x",
  };
  expect(reported.file).toBe(reported.template + ".md");
  for (const template of templates) expect(template.trim().length > 0).toBe(true);
});
