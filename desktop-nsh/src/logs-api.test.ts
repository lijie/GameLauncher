import { expect, test } from "nsh/test";
import { createLogsApi, type LogsClient, type LogSettings } from "./logs-api";

test("the logs API forwards each command to the matching native method", async () => {
  const calls: string[] = [];
  const settings: LogSettings = { level: "info", folder: "C:\\Data\\logs" };
  const client = {
    logSettings: () => {
      calls.push("logSettings");
      return settings;
    },
    saveLogLevel: (level: string) => {
      calls.push("saveLogLevel:" + level);
      return level.trim().toLowerCase();
    },
    openLogs: () => {
      calls.push("openLogs");
    },
    uiLog: (level: string, message: string) => {
      calls.push("uiLog:" + level + ":" + message);
    },
  } as unknown as LogsClient;
  const api = createLogsApi(() => client);

  expect(await api.logSettings()).toEqual(settings);
  expect(await api.saveLogLevel("debug")).toBe("debug");
  await api.openLogs();
  await api.uiLog("warn", "无法打开设置");

  expect(calls).toEqual([
    "logSettings",
    "saveLogLevel:debug",
    "openLogs",
    "uiLog:warn:无法打开设置",
  ]);
});
