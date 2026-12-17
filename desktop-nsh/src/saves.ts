/**
 * Pure logic of the save dialog, the Drive settings dialog and the link-game
 * dialog: the texts and availability rules the old Tauri page computed inline.
 */
import type { DriveSettings, SaveSource, SaveStatus, SaveVersion } from "desktop-native";
import { formatPlayedTime } from "./format";
import { errorText } from "./launch";
import type { SavesApi } from "./saves-api";

/** Which save-dialog actions are enabled or shown for a game's status. */
export interface SaveActions {
  /** "云端存档版本": lists synced versions. */
  listSync: boolean;
  /** "本机保存版本": lists this device's snapshots. */
  listLocal: boolean;
  /** "本机备份": lists backups. */
  listBackup: boolean;
  /** "立即保存版本": takes a snapshot. */
  snapshot: boolean;
  /** "选择旧版存档目录" is shown for a legacy Drive folder ID. */
  legacyVisible: boolean;
  legacy: boolean;
  /** "重试写入 Drive" is shown while versions are pending. */
  retryVisible: boolean;
}

/** The local save location line under the heading. */
export function saveLocalText(status: SaveStatus): string {
  return status.local_directory
    ? "本机存档位置 · " + status.local_directory
    : "请先在「编辑」中设置本机存档位置。";
}

/** The status notices of a game's save, in the order the old dialog listed them. */
export function saveStatusNotices(status: SaveStatus): string[] {
  const notices: string[] = [];
  if (status.latest_local) {
    notices.push("已保存到本机 · " + formatPlayedTime(status.latest_local.created_unix_ms));
    if (!status.pending) notices.push("已写入 Drive 目录");
  }
  if (status.pending) notices.push(status.pending + " 份版本等待写入 Drive");
  if (status.local_error) notices.push("本机保存失败 · " + status.local_error);
  if (status.drive_error) notices.push("写入 Drive 失败 · " + status.drive_error);
  if (status.legacy_folder_id) {
    notices.push(
      "旧版 Drive 文件夹 ID · " +
        status.legacy_folder_id +
        "。在资源管理器中找到对应文件夹后，可将原版本迁移到新目录。",
    );
  }
  if (status.directory) notices.push("传输进度请在 Drive 桌面端查看。");
  if (!notices.length) notices.push("可在「Drive 设置」中启用同步。");
  return notices;
}

/** The status notices joined into one block, as the old dialog showed them. */
export function saveStatusText(status: SaveStatus): string {
  return saveStatusNotices(status).join("\n");
}

/** Which actions the dialog enables for a loaded save status. */
export function saveActions(status: SaveStatus): SaveActions {
  const local = Boolean(status.local_directory);
  return {
    listSync: Boolean(status.directory),
    listLocal: Boolean(status.latest_local),
    listBackup: local,
    snapshot: Boolean(status.directory) && local,
    legacyVisible: Boolean(status.legacy_folder_id),
    legacy: local,
    retryVisible: status.drive_configured && status.pending > 0,
  };
}

/** The label of each version list: the button and the choices heading. */
const saveSourceLabels: Record<SaveSource, string> = {
  backup: "本机备份",
  sync: "云端存档版本",
  local: "本机保存版本",
};

export function saveSourceLabel(source: SaveSource): string {
  return saveSourceLabels[source];
}

/** One version as the choices list reads it: the device and when it was saved. */
export function saveVersionLabel(version: SaveVersion): string {
  return version.device + " · " + formatPlayedTime(version.created_unix_ms);
}

/** The notice shown instead of the choices when a version list is empty. */
export function saveVersionsEmptyNotice(source: SaveSource): string {
  return source === "sync" ? "暂无存档版本。换机时请确认 Drive 已同步。" : "暂无本机版本。";
}

/** The status line after restoring a version and launching the game. */
export function saveRestoredMessage(title: string): string {
  return "已恢复存档并启动 " + title;
}

/** What the Drive settings dialog shows for the saved settings. */
export interface DriveDialogState {
  /** The path field starts from: the root, else the candidate, else empty. */
  root: string;
  /** Nothing was confirmed yet: closing the dialog skips Drive sync instead of cancelling. */
  firstSetup: boolean;
  skipHidden: boolean;
  skipLabel: string;
  cancelHidden: boolean;
}

export function driveDialogState(settings: DriveSettings): DriveDialogState {
  return {
    root: settings.root ?? settings.candidate ?? "",
    firstSetup: !settings.confirmed,
    skipHidden: settings.confirmed && !settings.root,
    skipLabel: settings.root ? "停用同步" : "暂时跳过",
    cancelHidden: !settings.confirmed,
  };
}

/** The message after confirming the Drive settings. */
export function driveConfiguredMessage(root: string | null): string {
  return root ? "已启用 Drive 同步。" : "Drive 同步已停用。";
}

/**
 * Syncs Drive for the library and the pickers: the warnings joined, or the failure in words.
 * Never rejects, so callers always refresh with whatever they have.
 */
export async function checkDrive(api: SavesApi): Promise<string | undefined> {
  try {
    const result = await api.driveSync();
    return result.warnings.length ? result.warnings.join("。") : undefined;
  } catch (error) {
    return "无法同步 Drive · " + errorText(error);
  }
}

/** The message after linking an entry to another. */
export function linkMessage(targetTitle: string, warnings: string[]): string {
  return "已关联到 " + targetTitle + "。" + warnings.join("。");
}

/** The choices for which local installation to keep when both entries have one. */
export function linkInstallationItems(
  sourceExecutable: string,
  targetExecutable: string,
): { value: string; title: string }[] {
  return [
    { value: "source", title: "原条目 · " + sourceExecutable },
    { value: "target", title: "目标条目 · " + targetExecutable },
  ];
}
