import test from "node:test";
import assert from "node:assert/strict";
import { collisions, keyOptions, latestOnly, shortcutLabel } from "../ui/reference.ts";

const feature = hotkey => ({ original: "x", zh: "x", hotkey, note: "", source: "" });
const ctrlAltF1 = { key: 112, ctrl: true, alt: true, shift: false };

test("the toggle key is named the way trainers write hotkeys", () => {
  assert.equal(shortcutLabel(ctrlAltF1), "Ctrl+Alt+F1");
  assert.equal(shortcutLabel({ key: 82, ctrl: false, alt: true, shift: true }), "Alt+Shift+R");
  assert.equal(shortcutLabel(null), "未启用");
  const labels = keyOptions.map(([, label]) => label);
  assert.ok(labels.includes("F24") && labels.includes("A") && labels.includes("9"));
});

test("a cheat hotkey that matches the toggle key is reported, however it is written", () => {
  const features = [
    feature("Ctrl+Alt+F1"), feature("ctrl + alt + f1"), feature("Alt+Ctrl+F1"),
    feature("F1"), feature("Ctrl+F1"), feature("Ctrl+Alt+F11"), feature(""),
    feature("Num 1 / Ctrl+Alt+F1"),
  ];
  assert.deepEqual(collisions(ctrlAltF1, features).map(f => f.hotkey),
    ["Ctrl+Alt+F1", "ctrl + alt + f1", "Alt+Ctrl+F1", "Num 1 / Ctrl+Alt+F1"]);
  assert.deepEqual(collisions({ key: 123, ctrl: false, alt: false, shift: false }, [feature("F12"), feature("Shift+F12")])
    .map(f => f.hotkey), ["F12"]);
  assert.deepEqual(collisions(null, features), []);
});

test("an answer for a game the window has already left is dropped", async () => {
  const shown = [];
  const show = latestOnly(sheet => shown.push(sheet.game));
  let finishFirst;
  const first = show(new Promise(done => { finishFirst = done; }));
  const second = show(Promise.resolve({ game: 2 }));
  await second;
  finishFirst({ game: 1 });
  await first;
  assert.deepEqual(shown, [2], "the slower answer for game 1 must not replace game 2");

  const failed = [];
  const guarded = latestOnly(() => {}, error => failed.push(String(error)));
  await guarded(Promise.reject(new Error("读取失败")));
  assert.deepEqual(failed, ["Error: 读取失败"]);
});
