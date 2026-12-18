import type { LogSettings } from "desktop-native";
import { nativeDesktop } from "./desktop-client";

export type { LogSettings };

/** The log level and log folder operations of the settings page. */
export interface LogsApi {
  /** The current log level and the log folder. */
  logSettings(): Promise<LogSettings>;
  /** Saves the level and returns its canonical label. */
  saveLogLevel(level: string): Promise<string>;
  /** Opens the log folder in Explorer. */
  openLogs(): Promise<void>;
  /** Writes a message to the shared desktop log. */
  uiLog(level: string, message: string): Promise<void>;
}

/** The part of `Desktop` the logs API calls, so its mapping can be tested with a stand-in. */
export type LogsClient = Pick<
  ReturnType<typeof nativeDesktop>,
  "logSettings" | "saveLogLevel" | "openLogs" | "uiLog"
>;

/** Maps each logs API call onto the native `Desktop` method with the same name. */
export function createLogsApi(client: () => LogsClient = nativeDesktop): LogsApi {
  const desktop = () => client();
  return {
    logSettings: async () => desktop().logSettings(),
    saveLogLevel: async (level) => desktop().saveLogLevel(level),
    openLogs: async () => {
      desktop().openLogs();
    },
    uiLog: async (level, message) => {
      desktop().uiLog(level, message);
    },
  };
}

let native: LogsApi | null = null;

/** The app's one native logs API; the library opens on its first call. */
export function nativeLogsApi(): LogsApi {
  return (native ??= createLogsApi());
}
