/**
 * The about-and-updates page logic, ported from `ui/updates.ts`: the
 * automatic-update preference, update checks with download progress, waiting
 * for an idle moment before installing, and the log-level controls beside it.
 */
import { appInfo, signal, Storage } from "nsh";
import { Application } from "nsh/desktop";
import { errorText } from "./launch";
import { nativeLogsApi, type LogsApi } from "./logs-api";
import { nativeUpdatesApi, type UpdatesApi } from "./updates-api";
import { appIsBusy } from "./activity";

/** The `Storage` key of the automatic-update preference, as the old page kept it. */
export const automaticUpdatesKey = "automatic-updates";

/** Whether the automatic-update toggle starts on. */
export function automaticPreference(saved: string | null, enabled: boolean): boolean {
  return enabled && saved !== "off";
}

export interface InitialUpdateStatus {
  text: string;
  toast: boolean;
}

/** The status line reported by the last launch's update attempt, if any. */
export function initialUpdateStatus(
  enabled: boolean,
  result: string,
  version: string,
): InitialUpdateStatus | null {
  if (!enabled) return { text: "当前构建未启用更新", toast: false };
  if (result === "updated") {
    return { text: "已更新至 v" + version + " · 查看更新日志", toast: true };
  }
  if (result === "failed") {
    return { text: "安装失败，已保留原版本 · 手动下载", toast: true };
  }
  return null;
}

/** Whether a failed update check shows the toast notice besides the status line. */
export function updateFailureToast(manual: boolean, error: unknown): boolean {
  return manual || !errorText(error).includes("sending request");
}

export interface UpdatesOptions {
  /** Whether the player is doing something an automatic restart has to wait for. */
  isBusy?: () => boolean;
  /** Milliseconds on the monotonic clock used for idle detection. */
  now?: () => number;
}

export interface UpdatesController {
  version: () => string;
  enabled: () => boolean;
  automatic: () => boolean;
  status: () => string;
  notice: () => string;
  checking: () => boolean;
  progress: () => number;
  ready: () => string | null;
  installing: () => boolean;
  logLevel: () => string;
  logFolder: () => string;
  /** Reads the launch state, the saved preference and the log settings; checks automatically when on. */
  start(): Promise<void>;
  /** Records user activity, resetting the 15-second idle wait before an automatic install. */
  touch(): void;
  /** Turns automatic updates on or off and remembers it. */
  setAutomatic(on: boolean): void;
  /** Saves the verbose-logging choice. */
  setVerbose(on: boolean): Promise<void>;
  openLogs(): Promise<void>;
  openReleasePage(): Promise<void>;
  /** Checks for an update; manually by default. */
  check(manual?: boolean): Promise<void>;
  /** Installs a ready update at once, without waiting for idle. */
  installNow(): Promise<void>;
  dismissNotice(): void;
}

const delay = (ms: number): Promise<void> =>
  new Promise((resolve) => {
    setTimeout(resolve, ms);
  });

/** Creates the update controller over its two API seams. */
export function createUpdatesController(
  updates: UpdatesApi,
  logs: LogsApi,
  options: UpdatesOptions = {},
): UpdatesController {
  const isBusy = options.isBusy ?? (() => false);
  const now = options.now ?? (() => Date.now());

  const version = signal(appInfo().version ?? "");
  const enabled = signal(false);
  const automatic = signal(false);
  const status = signal("");
  const notice = signal("");
  const checking = signal(false);
  const progress = signal(0);
  const ready = signal<string | null>(null);
  const installing = signal(false);
  const logLevel = signal("info");
  const logFolder = signal("");

  let started = false;
  let lastInput = -Infinity;
  let installRequested = false;
  let loopGeneration = 0;

  function show(text: string, toast = true): void {
    status.set(text);
    notice.set(toast ? text : "");
  }

  const idle = (): boolean => !isBusy() && now() - lastInput > 15_000;

  /** The install loop shared by automatic restarts and the immediate install button. */
  async function installLoop(
    next: string,
    generation: number,
    immediate: boolean,
    manual: boolean,
  ): Promise<void> {
    const active = () => generation === loopGeneration && ready() === next;
    const wanted = () => manual || automatic();
    while (active() && (immediate || wanted())) {
      if (immediate) {
        show("即将自动重启，安装 v" + next);
      } else {
        while (active() && wanted() && !installRequested && !idle()) await delay(1000);
        if (!active() || !wanted()) break;
        show("即将自动重启，安装 v" + next);
        if (!installRequested) {
          await delay(2500);
          if (!active() || !wanted()) continue;
          if (!installRequested && !idle()) continue;
        }
      }
      if (!active()) return;
      installRequested = false;
      installing.set(true);
      let installed: boolean;
      try {
        installed = await updates.installUpdate();
      } catch {
        if (generation === loopGeneration) {
          installing.set(false);
          show("更新未完成，可重试或从发布页手动下载", true);
        }
        return;
      }
      if (installed) {
        // The updater worker replaces the files once the launcher exits:
        // quit now so it can take the launcher lock.
        Application.quit();
        return;
      }
      if (generation !== loopGeneration) return;
      installing.set(false);
      show("正在等待游玩会话或其他窗口结束");
      await delay(15_000);
    }
    if (!immediate && active() && !wanted()) show("已暂停自动更新", false);
    if (generation === loopGeneration) installing.set(false);
  }

  async function autoInstall(next: string, manual: boolean): Promise<void> {
    const generation = ++loopGeneration;
    await installLoop(next, generation, false, manual);
  }

  async function check(manual = true): Promise<void> {
    if (checking() || !enabled()) return;
    checking.set(true);
    progress.set(0);
    show("正在检查更新…", false);
    let timer: ReturnType<typeof setInterval> | undefined;
    try {
      timer = setInterval(() => {
        void updates
          .updateProgress()
          .then((value) => {
            const percent = Math.max(0, Math.min(100, Math.round(value)));
            progress.set(percent);
            if (percent > 0 && checking()) show("正在下载更新 · " + percent + "%", false);
          })
          .catch(() => undefined);
      }, 500);
      const next = await updates.checkUpdate();
      if (timer !== undefined) {
        clearInterval(timer);
        timer = undefined;
      }
      if (!next) {
        show("已是最新版本", false);
        return;
      }
      ready.set(next);
      show("v" + next + " 已就绪，空闲时自动重启");
      void autoInstall(next, manual);
    } catch (error) {
      show("更新未完成，可重试或从发布页手动下载", updateFailureToast(manual, error));
    } finally {
      if (timer !== undefined) clearInterval(timer);
      checking.set(false);
    }
  }

  async function start(): Promise<void> {
    if (started) return;
    started = true;
    let info;
    try {
      info = await updates.updateStart();
    } catch {
      show("更新未完成，可重试或从发布页手动下载", true);
      return;
    }
    version.set(info.version || appInfo().version || "");
    enabled.set(info.enabled);

    try {
      const log = await logs.logSettings();
      logLevel.set(log.level);
      logFolder.set(log.folder);
    } catch {
      // The log controls keep their defaults; a failure surfaces when used.
    }

    let storageOk = true;
    let saved: string | null = null;
    try {
      saved = await Storage.getItem(automaticUpdatesKey);
    } catch {
      storageOk = false;
    }
    const auto = storageOk && automaticPreference(saved, info.enabled);
    automatic.set(auto);

    const initial = initialUpdateStatus(info.enabled, info.result, version());
    if (initial) show(initial.text, initial.toast);
    else if (auto) void check(false);
  }

  function setAutomatic(on: boolean): void {
    if (!enabled()) return;
    automatic.set(on);
    void Storage.setItem(automaticUpdatesKey, on ? "on" : "off").catch(() => {
      show("无法保存更新偏好", false);
    });
  }

  async function setVerbose(on: boolean): Promise<void> {
    try {
      const level = await logs.saveLogLevel(on ? "debug" : "info");
      logLevel.set(level);
      show(level === "debug" ? "已开启详细日志" : "已恢复常规日志", false);
    } catch (error) {
      show("无法保存日志设置 · " + errorText(error), false);
    }
  }

  async function openLogs(): Promise<void> {
    try {
      await logs.openLogs();
    } catch (error) {
      show("无法打开日志文件夹 · " + errorText(error), false);
    }
  }

  async function openReleasePage(): Promise<void> {
    try {
      await updates.releasePage();
    } catch (error) {
      show("无法打开发布页 · " + errorText(error), false);
    }
  }

  async function installNow(): Promise<void> {
    const next = ready();
    if (!next || installing()) return;
    const generation = ++loopGeneration;
    installRequested = false;
    await installLoop(next, generation, true, true);
  }

  return {
    version,
    enabled,
    automatic,
    status,
    notice,
    checking,
    progress,
    ready,
    installing,
    logLevel,
    logFolder,
    start,
    touch: () => {
      lastInput = now();
    },
    setAutomatic,
    setVerbose,
    openLogs,
    openReleasePage,
    check,
    installNow,
    dismissNotice: () => notice.set(""),
  };
}

let shared: UpdatesController | null = null;

/** The app's one update controller, wired to the native core and nsh's storage. */
export function nativeUpdates(): UpdatesController {
  return (shared ??= createUpdatesController(nativeUpdatesApi(), nativeLogsApi(), {
    isBusy: appIsBusy,
  }));
}
