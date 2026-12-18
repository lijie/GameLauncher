import type { LaunchOutcome, ToolState } from "desktop-native";
import { formatPlayedTime } from "./format";

/** How a launch with tools reports each tool's state. "Opened" only means Windows started the tool. */
export const toolStates: Record<ToolState, string> = {
  opened: "已打开",
  failed: "未能打开",
  scheduled: "将延迟打开",
  manual: "仅手动打开",
};

/** What a successful launch reports after `已启动 <title>`: save notices, the restore point and the tools. */
export function launchSummary(
  outcome: Extract<LaunchOutcome, { status: "launched" }>,
  formatTime?: (timestamp: number) => string,
): string[] {
  const notes = outcome.save_notice ? [outcome.save_notice] : [];
  const point = outcome.restore_point;
  if (point?.status === "created") {
    notes.push("已保留使用前恢复点 " + formatPlayedTime(point.version.created_unix_ms, formatTime));
  }
  if (point?.notice) notes.push(point.notice);
  for (const tool of outcome.tools ?? []) {
    notes.push(tool.name + " " + toolStates[tool.state] + (tool.message ? "（" + tool.message + "）" : ""));
  }
  return notes;
}

/** A rejected call's message, without the `Error: ` prefix some engines add. */
export function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
