import { expect, test } from "nsh/test";
import {
  busyGame,
  canCancel,
  canOpen,
  canPrepare,
  canRun,
  duration,
  hasBody,
  importSource,
  phaseLabel,
  resultLine,
  runStatusLabels,
  summaryText,
  validationLine,
  viewForGame,
  type RunView,
  type Status,
} from "./agent-run";

const view = (over: Partial<RunView> = {}): RunView => ({
  phase: "idle",
  game: null,
  template: "find-game-cheats",
  command: "",
  viaStdin: false,
  promptPath: null,
  runDir: null,
  logPath: null,
  timeoutMs: 1200000,
  logTail: [],
  status: null,
  exitCode: null,
  durationMs: null,
  manifestPath: null,
  validation: null,
  canImport: false,
  hint: "",
  notice: null,
  error: null,
  ...over,
});

test("every phase reads as a word, and every ending has a label", () => {
  for (const phase of ["idle", "prepared", "running"] as const) {
    expect(phaseLabel(view({ phase })).length > 0).toBe(true);
  }
  for (const status of Object.keys(runStatusLabels) as Status[]) {
    expect(runStatusLabels[status].length > 0).toBe(true);
    expect(phaseLabel(view({ phase: "finished", status }))).toBe(runStatusLabels[status]);
  }
  // A finished run with no status is still not blank.
  expect(phaseLabel(view({ phase: "finished" })).length > 0).toBe(true);
});

test("only the running game's import entry is greyed out, and only while it runs", () => {
  expect(busyGame(view({ phase: "running", game: 12 }))).toBe(12);
  for (const phase of ["idle", "prepared", "finished"] as const) {
    expect(busyGame(view({ phase, game: 12 }))).toBe(null);
  }
});

test("a package may be brought into the import preview only when it validated", () => {
  const manifest = "D:\\runs\\1\\manifest.json";
  expect(importSource(view({ canImport: true, manifestPath: manifest }))).toBe(manifest);
  // Nothing to preview without a path, even if the flag is set.
  expect(importSource(view({ canImport: true, manifestPath: null }))).toBe(null);
  expect(importSource(view({ canImport: false, manifestPath: manifest }))).toBe(null);
});

test("running is possible only from the prepared phase; cancelling also from running", () => {
  expect(canRun(view({ phase: "prepared" }))).toBe(true);
  for (const phase of ["idle", "running", "finished"] as const) {
    expect(canRun(view({ phase }))).toBe(false);
  }
  expect(canCancel(view({ phase: "prepared" }))).toBe(true);
  expect(canCancel(view({ phase: "running" }))).toBe(true);
  expect(canCancel(view({ phase: "finished" }))).toBe(false);
  expect(canOpen(view({ runDir: "D:\\runs\\1" }))).toBe(true);
  expect(canOpen(view())).toBe(false);
});

test("the summary always carries the ending, the log tail and the log path", () => {
  const finished = view({
    phase: "finished",
    game: 12,
    status: "failed",
    exitCode: 1,
    durationMs: 4200,
    logPath: "D:\\runs\\1\\agent.log",
    runDir: "D:\\runs\\1",
    logTail: ["line one", "line two"],
    hint: "看日志末尾",
    error: "Agent 返回非零",
  });
  const text = summaryText(finished);
  for (const part of [
    "状态：运行失败",
    "返回码：1",
    "耗时：4.2 秒",
    "说明：Agent 返回非零",
    "建议：看日志末尾",
    "日志：D:\\runs\\1\\agent.log",
    "运行目录：D:\\runs\\1",
    "line one",
    "line two",
    "游戏 #12",
  ]) {
    expect(text.includes(part)).toBe(true);
  }
});

test("each failure still copies a nonempty summary, so 复制 works with nothing produced", () => {
  for (const status of Object.keys(runStatusLabels) as Status[]) {
    const text = summaryText(view({ phase: "finished", status, hint: runStatusLabels[status] }));
    expect(text.trim().length > 0).toBe(true);
    expect(text.includes("状态：")).toBe(true);
  }
});

test("a passing validation is summarised as passing and a failing one lists each problem", () => {
  const passed = summaryText(
    view({
      phase: "finished",
      status: "succeeded",
      manifestPath: "D:\\runs\\1\\manifest.json",
      validation: { schemaVersion: 1, items: [], errors: [] },
    }),
  );
  expect(passed.includes("校验：通过")).toBe(true);
  const failed = summaryText(
    view({
      phase: "finished",
      status: "failed",
      validation: {
        schemaVersion: 1,
        items: [],
        errors: [{ code: "rejected", message: "缺少 name", item: "x" }],
      },
    }),
  );
  expect(failed.includes("校验：未通过，共 1 项")).toBe(true);
  expect(failed.includes("rejected · 缺少 name")).toBe(true);
});

test("a finished run can be prepared again, so a failure is never a dead end", () => {
  expect(canPrepare(view())).toBe(true);
  expect(canPrepare(view({ phase: "finished", status: "failed" }))).toBe(true);
  expect(canPrepare(view({ phase: "finished", status: "cancelled" }))).toBe(true);
  // A preparation already waiting is not replaced, and a running one certainly is not.
  expect(canPrepare(view({ phase: "prepared" }))).toBe(false);
  expect(canPrepare(view({ phase: "running" }))).toBe(false);
});

test("another game's run never blanks this panel: it reads as untouched here", () => {
  const finished = view({
    phase: "finished",
    game: 12,
    status: "failed",
    logTail: ["x"],
    runDir: String.raw`D:\runs\1`,
    command: "agent",
    hint: "看日志",
  });
  // The same game sees its own summary.
  expect(viewForGame(finished, 12)!.phase).toBe("finished");
  expect(viewForGame(finished, 12)!.hint).toBe("看日志");
  // Another game sees an untouched launcher, so its buttons still work.
  const other = viewForGame(finished, 99)!;
  expect(other.phase).toBe("idle");
  expect(other.game).toBe(null);
  expect(other.logTail).toEqual([]);
  expect(canPrepare(other)).toBe(true);
  // Nothing read yet is nothing for any game.
  expect(viewForGame(null, 12)).toBe(null);
});

test("the panel has a body from the first frame of a run, and none before", () => {
  expect(hasBody(view())).toBe(false);
  for (const phase of ["prepared", "running", "finished"] as const) {
    expect(hasBody(view({ phase }))).toBe(true);
  }
});

test("duration shows a decimal so a fast run is not reported as zero seconds", () => {
  expect(duration(4200)).toBe("4.2 秒");
  expect(duration(50)).toBe("0.1 秒");
  expect(duration(null)).toBe("");
});

test("the result and validation lines are shared by the panel and the summary", () => {
  const finished = view({ phase: "finished", status: "succeeded", exitCode: 0, durationMs: 2300 });
  expect(resultLine(finished)).toBe("运行成功，校验通过 · 返回码 0 · 2.3 秒");
  expect(resultLine(view({ phase: "running" }))).toBe("运行中");
  expect(validationLine(view())).toBe("");
  expect(validationLine(view({ validation: { schemaVersion: 1, items: [], errors: [] } }))).toBe(
    "校验：通过",
  );
  expect(
    validationLine(
      view({
        validation: { schemaVersion: 1, items: [], errors: [{ code: "x", message: "y", item: null }] },
      }),
    ),
  ).toBe("校验：未通过，共 1 项");
});
