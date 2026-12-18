import { signal } from "nsh";
import type { LogSettings } from "desktop-native";
import type { LogsApi } from "../src/logs-api";
import type { UpdatesApi, UpdateStart } from "../src/updates-api";

/** The fake updater and log core's seed, given to the harness through `host.params.fakeUpdates`. */
export interface FakeUpdatesConfig {
  /** What `updateStart` reports (default: enabled, no previous result, version 0.4.0). */
  start?: UpdateStart;
  startError?: string;
  /** The version `checkUpdate` reports (default none: up to date). */
  next?: string | null;
  /** Milliseconds `checkUpdate` takes (for observing progress with a manual clock). */
  checkDelay?: number;
  checkError?: string;
  /** Successive `updateProgress` values (default 0). */
  progress?: number | number[];
  /** Whether `installUpdate` succeeds (default true). */
  install?: boolean;
  installError?: string;
  releaseError?: string;
  /** Log settings the app starts with. */
  logs?: LogSettings;
  saveLogError?: string;
  openLogsError?: string;
}

/** Creates the fake updater and logs APIs sharing one call log. */
export function createFakeUpdatesApis(config: FakeUpdatesConfig): {
  updates: UpdatesApi;
  logs: LogsApi;
  calls: () => string;
} {
  const log = signal("");
  const record = (entry: string) => log.set(log() === "" ? entry : log() + "|" + entry);
  const progressValues = Array.isArray(config.progress)
    ? [...config.progress]
    : [config.progress ?? 0];
  let progressIndex = 0;
  let logSettings: LogSettings = config.logs ?? { level: "info", folder: "C:\\Data\\logs" };

  const updates: UpdatesApi = {
    async updateStart() {
      record("updateStart");
      if (config.startError) throw new Error(config.startError);
      return config.start ?? { version: "0.4.0", enabled: true, result: "" };
    },
    async checkUpdate() {
      record("checkUpdate");
      if (config.checkDelay) {
        await new Promise<void>((resolve) => {
          setTimeout(resolve, config.checkDelay);
        });
      }
      if (config.checkError) throw new Error(config.checkError);
      return config.next ?? null;
    },
    async updateProgress() {
      const value =
        progressIndex < progressValues.length
          ? progressValues[progressIndex++]
          : progressValues[progressValues.length - 1];
      return value;
    },
    async installUpdate() {
      record("installUpdate");
      if (config.installError) throw new Error(config.installError);
      return config.install ?? true;
    },
    async releasePage() {
      record("releasePage");
      if (config.releaseError) throw new Error(config.releaseError);
    },
  };

  const logs: LogsApi = {
    async logSettings() {
      record("logSettings");
      return { ...logSettings };
    },
    async saveLogLevel(level) {
      record("saveLogLevel:" + level);
      if (config.saveLogError) throw new Error(config.saveLogError);
      const label = level.trim().toLowerCase();
      logSettings = { ...logSettings, level: label };
      return label;
    },
    async openLogs() {
      record("openLogs");
      if (config.openLogsError) throw new Error(config.openLogsError);
    },
    async uiLog(level, message) {
      record("uiLog:" + level + ":" + message);
    },
  };

  return { updates, logs, calls: () => log() };
}
