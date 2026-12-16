import test from "node:test";
import assert from "node:assert/strict";
import {
  busyGame, canCancel, canOpen, canRun, duration, hasBody, importSource,
  canPrepare, phaseLabel, statusLabels, summaryText, viewForGame,
} from "../ui/agent-run.ts";

const view = (over = {}) => ({
  phase: "idle", game: null, template: "find-game-cheats", command: "", viaStdin: false,
  promptPath: null, runDir: null, logPath: null, timeoutMs: 1200000, logTail: [],
  status: null, exitCode: null, durationMs: null, manifestPath: null, validation: null,
  canImport: false, hint: "", notice: null, error: null, ...over,
});

test("every phase reads as a word, and every ending has a label", () => {
  for (const phase of ["idle", "prepared", "running"]) {
    assert.ok(phaseLabel(view({ phase })).length > 0, phase);
  }
  for (const status of Object.keys(statusLabels)) {
    assert.ok(statusLabels[status].length > 0, status);
    assert.equal(phaseLabel(view({ phase: "finished", status })), statusLabels[status]);
  }
  // A finished run with no status is still not blank.
  assert.ok(phaseLabel(view({ phase: "finished" })).length > 0);
});

test("only the running game's import entry is greyed out, and only while it runs", () => {
  assert.equal(busyGame(view({ phase: "running", game: 12 })), 12);
  for (const phase of ["idle", "prepared", "finished"]) {
    assert.equal(busyGame(view({ phase, game: 12 })), null, phase);
  }
});

test("a package may be brought into the import preview only when it validated", () => {
  const manifest = "D:\\runs\\1\\manifest.json";
  assert.equal(importSource(view({ canImport: true, manifestPath: manifest })), manifest);
  // Nothing to preview without a path, even if the flag is set.
  assert.equal(importSource(view({ canImport: true, manifestPath: null })), null);
  assert.equal(importSource(view({ canImport: false, manifestPath: manifest })), null);
});

test("running is possible only from the prepared phase; cancelling also from running", () => {
  assert.equal(canRun(view({ phase: "prepared" })), true);
  for (const phase of ["idle", "running", "finished"]) assert.equal(canRun(view({ phase })), false);
  assert.equal(canCancel(view({ phase: "prepared" })), true);
  assert.equal(canCancel(view({ phase: "running" })), true);
  assert.equal(canCancel(view({ phase: "finished" })), false);
  assert.equal(canOpen(view({ runDir: "D:\\runs\\1" })), true);
  assert.equal(canOpen(view()), false);
});

test("the summary always carries the ending, the log tail and the log path", () => {
  const finished = view({
    phase: "finished", game: 12, status: "failed", exitCode: 1, durationMs: 4200,
    logPath: "D:\\runs\\1\\agent.log", runDir: "D:\\runs\\1",
    logTail: ["line one", "line two"], hint: "看日志末尾", error: "Agent 返回非零",
  });
  const text = summaryText(finished);
  for (const part of ["状态：运行失败", "返回码：1", "耗时：4.2 秒", "说明：Agent 返回非零",
    "建议：看日志末尾", "日志：D:\\runs\\1\\agent.log", "运行目录：D:\\runs\\1",
    "line one", "line two", "游戏 #12"]) {
    assert.ok(text.includes(part), part + " in\n" + text);
  }
});

test("each failure still copies a nonempty summary, so 复制 works with nothing produced", () => {
  for (const status of Object.keys(statusLabels)) {
    const text = summaryText(view({ phase: "finished", status, hint: statusLabels[status] }));
    assert.ok(text.trim().length > 0, status);
    assert.ok(text.includes("状态："), status);
  }
});

test("a passing validation is summarised as passing and a failing one lists each problem", () => {
  const passed = summaryText(view({
    phase: "finished", status: "succeeded", manifestPath: "D:\\runs\\1\\manifest.json",
    validation: { schemaVersion: 1, items: [], errors: [] },
  }));
  assert.ok(passed.includes("校验：通过"), passed);
  const failed = summaryText(view({
    phase: "finished", status: "failed",
    validation: { schemaVersion: 1, items: [], errors: [{ code: "rejected", message: "缺少 name", item: "x" }] },
  }));
  assert.ok(failed.includes("校验：未通过，共 1 项"), failed);
  assert.ok(failed.includes("rejected · 缺少 name"), failed);
});

test("a finished run can be prepared again, so a failure is never a dead end", () => {
  assert.equal(canPrepare(view()), true);
  assert.equal(canPrepare(view({ phase: "finished", status: "failed" })), true);
  assert.equal(canPrepare(view({ phase: "finished", status: "cancelled" })), true);
  // A preparation already waiting is not replaced, and a running one certainly is not.
  assert.equal(canPrepare(view({ phase: "prepared" })), false);
  assert.equal(canPrepare(view({ phase: "running" })), false);
});

test("another game's run never blanks this panel: it reads as untouched here", () => {
  const finished = view({ phase: "finished", game: 12, status: "failed", logTail: ["x"],
    runDir: String.raw`D:\runs\1`, command: "agent", hint: "看日志" });
  // The same game sees its own summary.
  assert.equal(viewForGame(finished, 12).phase, "finished");
  assert.equal(viewForGame(finished, 12).hint, "看日志");
  // Another game sees an untouched launcher, so its buttons still work.
  const other = viewForGame(finished, 99);
  assert.equal(other.phase, "idle");
  assert.equal(other.game, null);
  assert.deepEqual(other.logTail, []);
  assert.equal(canPrepare(other), true);
  // Nothing read yet is nothing for any game.
  assert.equal(viewForGame(null, 12), null);
});

test("the panel has a body from the first frame of a run, and none before", () => {
  assert.equal(hasBody(view()), false);
  for (const phase of ["prepared", "running", "finished"]) {
    assert.equal(hasBody(view({ phase })), true, phase);
  }
});

test("duration shows a decimal so a fast run is not reported as zero seconds", () => {
  assert.equal(duration(4200), "4.2 秒");
  assert.equal(duration(50), "0.1 秒");
  assert.equal(duration(null), "");
});
