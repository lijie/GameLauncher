/** One launcher-run Agent as the cheats page draws it. Mirrors the Rust `agent::session::View`. */
export type Phase = "idle" | "prepared" | "running" | "finished";

export type Status =
  | "succeeded" | "failed" | "cancelled" | "timeout"
  | "no_manifest" | "ambiguous_manifest"
  /** The Agent finished and left a package, but `cheats validate` rejected it. */
  | "rejected";

export interface Problem { code: string; message: string; item: unknown }

export interface Validation {
  schemaVersion: number;
  items: unknown[];
  errors: Problem[];
}

export interface RunView {
  phase: Phase;
  game: number | null;
  template: string;
  command: string;
  viaStdin: boolean;
  promptPath: string | null;
  runDir: string | null;
  logPath: string | null;
  timeoutMs: number;
  logTail: string[];
  status: Status | null;
  exitCode: number | null;
  durationMs: number | null;
  manifestPath: string | null;
  validation: Validation | null;
  canImport: boolean;
  hint: string;
  notice: string | null;
  error: string | null;
}

export const runStatusLabels: Record<Status, string> = {
  succeeded: "运行成功，校验通过",
  failed: "运行失败",
  cancelled: "已取消",
  timeout: "运行超时",
  no_manifest: "没有找到资源包",
  ambiguous_manifest: "找到多个资源包",
  rejected: "做了资源包，但没通过校验",
};

/** Seconds as the summary reads them: one decimal, so a fast run is not shown as 0 秒. */
export function duration(ms: number | null) {
  if (ms === null) return "";
  return (ms / 1000).toFixed(1) + " 秒";
}

/** Where the run is, in one word, for the panel heading. */
export function phaseLabel(view: RunView) {
  switch (view.phase) {
    case "idle": return "未运行";
    case "prepared": return "待运行";
    case "running": return "运行中";
    case "finished": return view.status ? runStatusLabels[view.status] : "已结束";
  }
}

/**
 * The game whose import entry is greyed out: the one being run, and only while it runs. Every
 * other part of the page stays usable, as does every other game.
 */
export function busyGame(view: RunView) {
  return view.phase === "running" ? view.game : null;
}

/** The package the existing import panel may open with, once and only once it passed validation. */
export function importSource(view: RunView): string | null {
  return view.canImport ? view.manifestPath : null;
}

/**
 * The view a panel for `game` may draw. A run for another game belongs to that panel, so this one
 * shows its own empty state and stays usable; only an untouched launcher is shared by all games.
 */
export function viewForGame(view: RunView | null, game: number): RunView | null {
  if (!view) return null;
  if (view.phase === "idle" || view.game === game) return view;
  return {
    ...idleView(),
    template: view.template,
    viaStdin: view.viaStdin,
    timeoutMs: view.timeoutMs,
  };
}

/** A launcher that has not prepared a run: the empty shape the panel's idle state reads from. */
export function idleView(over: Partial<RunView> = {}): RunView {
  return {
    phase: "idle", game: null, template: "", command: "", viaStdin: false,
    promptPath: null, runDir: null, logPath: null, timeoutMs: 1200000, logTail: [],
    status: null, exitCode: null, durationMs: null, manifestPath: null, validation: null,
    canImport: false, hint: "", notice: null, error: null, ...over,
  };
}

/** True when 「运行」 is the useful next action. */
export function canRun(view: RunView) {
  return view.phase === "prepared";
}

/**
 * True when a run may be prepared: with nothing prepared, and again after one has finished, so a
 * cancelled or failed run is never a dead end. A preparation already waiting is left alone.
 */
export function canPrepare(view: RunView) {
  return view.phase === "idle" || view.phase === "finished";
}

/** The result in one line for the panel: status, exit code and duration when known. */
export function resultLine(view: RunView) {
  return (
    phaseLabel(view) +
    (view.exitCode !== null ? " · 返回码 " + view.exitCode : "") +
    (view.durationMs !== null ? " · " + duration(view.durationMs) : "")
  );
}

/** How validation went, or empty when there was nothing to validate. */
export function validationLine(view: RunView) {
  if (!view.validation) return "";
  return view.validation.errors.length
    ? "校验：未通过，共 " + view.validation.errors.length + " 项"
    : "校验：通过";
}

/** True when there is something to cancel: a preparation given up, or a run ended. */
export function canCancel(view: RunView) {
  return view.phase === "prepared" || view.phase === "running";
}

/** True when a finished run leaves something worth opening. */
export function canOpen(view: RunView) {
  return !!view.runDir;
}

/**
 * The summary as plain text for 「复制」. Always produced once a run has finished, whatever the
 * ending, so copying never depends on the run having produced a package.
 */
export function summaryText(view: RunView) {
  const lines: string[] = [];
  const title = view.game === null ? "代跑摘要" : `代跑摘要 · 游戏 #${view.game}`;
  lines.push(title, "状态：" + phaseLabel(view));
  if (view.exitCode !== null) lines.push("返回码：" + view.exitCode);
  if (view.durationMs !== null) lines.push("耗时：" + duration(view.durationMs));
  if (view.error) lines.push("说明：" + view.error);
  if (view.hint) lines.push("建议：" + view.hint);
  if (view.logPath) lines.push("日志：" + view.logPath);
  if (view.runDir) lines.push("运行目录：" + view.runDir);
  if (view.manifestPath) lines.push("资源包：" + view.manifestPath);
  if (view.validation) {
    lines.push(validationLine(view));
    for (const problem of view.validation.errors) lines.push(`  ${problem.code} · ${problem.message}`);
  }
  if (view.logTail.length) {
    lines.push("日志末尾：", ...view.logTail);
  }
  return lines.join("\n");
}

/** A run leaves its panel nonempty from the first frame: what it will do, or what it did. */
export function hasBody(view: RunView) {
  return view.phase !== "idle";
}
