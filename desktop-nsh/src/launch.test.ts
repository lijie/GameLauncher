import { expect, test } from "nsh/test";
import type { LaunchOutcome } from "desktop-native";
import { launchSummary } from "./launch";

const launched = (fields: Partial<Extract<LaunchOutcome, { status: "launched" }>> = {}): Extract<LaunchOutcome, { status: "launched" }> => ({
  status: "launched",
  session_id: 1,
  game_pid: 10,
  worker_pid: 11,
  tools: [],
  ...fields,
});

test("a plain launch has no extra notes", () => {
  expect(launchSummary(launched())).toEqual([]);
});

test("a save notice comes first, then the restore point", () => {
  const notes = launchSummary(
    launched({
      save_notice: "已保存退出存档",
      restore_point: { status: "created", version: { id: "v1", device: "pc", created_unix_ms: 42 }, shared: false },
    }),
    (timestamp) => "t" + timestamp,
  );
  expect(notes).toEqual(["已保存退出存档", "已保留使用前恢复点 t42"]);
});

test("a restore point notice without a created point is reported", () => {
  expect(launchSummary(launched({ restore_point: { status: "unconfigured", notice: "未配置云同步" } }))).toEqual([
    "未配置云同步",
  ]);
  expect(launchSummary(launched({ restore_point: { status: "no_local_save", notice: "没有本机存档" } }))).toEqual([
    "没有本机存档",
  ]);
});

test("tools report their state and optional message", () => {
  const notes = launchSummary(
    launched({
      tools: [
        { resource: "r1", version: "v1", name: "Trainer", timing: null, state: "opened" },
        { resource: "r2", version: "v2", name: "CT", timing: null, state: "failed", message: "文件不存在" },
        { resource: "r3", version: "v3", name: "Delayed", timing: null, state: "scheduled" },
        { resource: "r4", version: "v4", name: "Manual", timing: null, state: "manual" },
      ],
    }),
  );
  expect(notes).toEqual([
    "Trainer 已打开",
    "CT 未能打开（文件不存在）",
    "Delayed 将延迟打开",
    "Manual 仅手动打开",
  ]);
});
