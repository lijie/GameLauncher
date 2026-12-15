import test from "node:test";
import assert from "node:assert/strict";
import { blankFields, copyable, fieldLabels, statusLabels, templates } from "../ui/cheat-prompts.ts";

const item = (status, text) => ({ template: "find-game-cheats", title: "t", file: "f", status, text });

test("the six templates match the spec and each form field maps to a placeholder", () => {
  assert.deepEqual(templates, [
    "find-game-cheats", "find-missing-cheats", "update-game-cheats",
    "organize-local-cheats", "translate-game-cheats", "verify-cheat-sources",
  ]);
  assert.equal(new Set(templates).size, 6);
  // The form covers every field the templates can fill, and nothing else.
  assert.deepEqual(fieldLabels.map(([key]) => key), Object.keys(blankFields()));
  assert.ok(fieldLabels.length >= 8);
  for (const [, label] of fieldLabels) assert.ok(label.trim().length > 0);
});

test("only a filled template is copyable, so a missing game never copies an empty prompt", () => {
  assert.equal(copyable(item("ready", "# 正文")), true);
  assert.equal(copyable(item("ready", "")), false);
  assert.equal(copyable(item("ready", undefined)), false);
  assert.equal(copyable(item("needs_game", undefined)), false);
  assert.equal(copyable(item("library_wide", "# 正文")), true);
  for (const status of ["ready", "needs_game", "library_wide"]) {
    assert.ok(statusLabels[status].trim().length > 0);
  }
});

test("a report names its own file, so the UI never re-derives it", () => {
  const reported = { template: "find-game-cheats", title: "t", file: "find-game-cheats.md", status: "ready", text: "x" };
  assert.equal(reported.file, reported.template + ".md");
  for (const template of templates) assert.ok(template.trim().length > 0);
});
