import { expect, test } from "nsh/test";
import type { SaveStatus, SaveVersion } from "desktop-native";
import {
  checkDrive,
  driveConfiguredMessage,
  driveDialogState,
  linkInstallationItems,
  linkMessage,
  saveActions,
  saveLocalText,
  saveRestoredMessage,
  saveSourceLabel,
  saveStatusNotices,
  saveStatusText,
  saveVersionLabel,
  saveVersionsEmptyNotice,
} from "./saves";
import type { SavesApi } from "./saves-api";

const baseStatus: SaveStatus = {
  directory: null,
  local_directory: null,
  drive_configured: false,
  legacy_folder_id: null,
  latest_local: null,
  pending: 0,
  local_error: null,
  drive_error: null,
};

const version = (id: string, device: string, created: number): SaveVersion => ({
  id,
  device,
  created_unix_ms: created,
});

test("the local save line names the folder or asks for one", () => {
  expect(saveLocalText(baseStatus)).toBe("请先在「编辑」中设置本机存档位置。");
  expect(saveLocalText({ ...baseStatus, local_directory: "C:\\Saves" })).toBe(
    "本机存档位置 · C:\\Saves",
  );
});

const localNotice = (text: string): boolean => text.startsWith("已保存到本机 · ") && text !== "已保存到本机 · 尚未游玩";

test("save status notices cover snapshots, pending versions, errors, legacy folders and drive setup", () => {
  expect(saveStatusNotices(baseStatus)).toEqual(["可在「Drive 设置」中启用同步。"]);
  const synced = saveStatusNotices({
    ...baseStatus,
    directory: "G:\\Drive\\GameLauncher",
    local_directory: "C:\\Saves",
    latest_local: version("v1", "PC", 1_700_000_000_000),
  });
  expect(synced).toHaveLength(3);
  expect(localNotice(synced[0])).toBe(true);
  expect(synced.slice(1)).toEqual(["已写入 Drive 目录", "传输进度请在 Drive 桌面端查看。"]);
  const pending = saveStatusNotices({
    ...baseStatus,
    directory: "G:\\Drive\\GameLauncher",
    legacy_folder_id: "folder-1",
    pending: 2,
    latest_local: version("v1", "PC", 1_700_000_000_000),
    local_error: "磁盘已满",
    drive_error: "网络断开",
  });
  expect(pending).toHaveLength(6);
  expect(localNotice(pending[0])).toBe(true);
  expect(pending.slice(1)).toEqual([
    "2 份版本等待写入 Drive",
    "本机保存失败 · 磁盘已满",
    "写入 Drive 失败 · 网络断开",
    "旧版 Drive 文件夹 ID · folder-1。在资源管理器中找到对应文件夹后，可将原版本迁移到新目录。",
    "传输进度请在 Drive 桌面端查看。",
  ]);
  expect(saveStatusText(baseStatus)).toBe("可在「Drive 设置」中启用同步。");
});

test("save actions follow the status the old dialog checked", () => {
  expect(saveActions(baseStatus)).toEqual({
    listSync: false,
    listLocal: false,
    listBackup: false,
    snapshot: false,
    legacyVisible: false,
    legacy: false,
    retryVisible: false,
  });
  const full = saveActions({
    ...baseStatus,
    directory: "G:\\Drive\\GameLauncher",
    local_directory: "C:\\Saves",
    drive_configured: true,
    legacy_folder_id: "folder-1",
    latest_local: version("v1", "PC", 1_700_000_000_000),
    pending: 1,
  });
  expect(full).toEqual({
    listSync: true,
    listLocal: true,
    listBackup: true,
    snapshot: true,
    legacyVisible: true,
    legacy: true,
    retryVisible: true,
  });
  // A legacy folder without a local save is shown disabled; a snapshot needs both folders.
  const partial = saveActions({ ...baseStatus, directory: "G:\\Drive", legacy_folder_id: "folder-1" });
  expect(partial.legacyVisible).toBe(true);
  expect(partial.legacy).toBe(false);
  expect(partial.snapshot).toBe(false);
  expect(partial.listSync).toBe(true);
  expect(partial.listBackup).toBe(false);
  // Pending versions need Drive to be configured for the retry button.
  expect(
    saveActions({ ...baseStatus, drive_configured: false, pending: 3 }).retryVisible,
  ).toBe(false);
});

test("version lists name their source and each version, and say when they are empty", () => {
  expect(saveSourceLabel("sync")).toBe("云端存档版本");
  expect(saveSourceLabel("local")).toBe("本机保存版本");
  expect(saveSourceLabel("backup")).toBe("本机备份");
  const label = saveVersionLabel(version("v1", "PC", 1_700_000_000_000));
  expect(label.startsWith("PC · ")).toBe(true);
  expect(label).not.toContain("尚未游玩");
  expect(saveVersionsEmptyNotice("sync")).toBe("暂无存档版本。换机时请确认 Drive 已同步。");
  expect(saveVersionsEmptyNotice("local")).toBe("暂无本机版本。");
  expect(saveVersionsEmptyNotice("backup")).toBe("暂无本机版本。");
  expect(saveRestoredMessage("Alpha")).toBe("已恢复存档并启动 Alpha");
});

test("the drive dialog starts from the saved root or the candidate and picks its buttons", () => {
  expect(driveDialogState({ root: null, confirmed: false, candidate: "G:\\Drive" })).toEqual({
    root: "G:\\Drive",
    firstSetup: true,
    skipHidden: false,
    skipLabel: "暂时跳过",
    cancelHidden: true,
  });
  expect(driveDialogState({ root: "G:\\Drive", confirmed: true, candidate: null })).toEqual({
    root: "G:\\Drive",
    firstSetup: false,
    skipHidden: false,
    skipLabel: "停用同步",
    cancelHidden: false,
  });
  expect(driveDialogState({ root: null, confirmed: true, candidate: null })).toEqual({
    root: "",
    firstSetup: false,
    skipHidden: true,
    skipLabel: "暂时跳过",
    cancelHidden: false,
  });
  expect(driveConfiguredMessage("G:\\Drive")).toBe("已启用 Drive 同步。");
  expect(driveConfiguredMessage(null)).toBe("Drive 同步已停用。");
});

test("linking names the target and its warnings, and offers both installations", () => {
  expect(linkMessage("Beta", [])).toBe("已关联到 Beta。");
  expect(linkMessage("Beta", ["旧版本已合并", "另一条警告"])).toBe(
    "已关联到 Beta。旧版本已合并。另一条警告",
  );
  expect(linkInstallationItems("C:\\A\\a.exe", "D:\\B\\b.exe")).toEqual([
    { value: "source", title: "原条目 · C:\\A\\a.exe" },
    { value: "target", title: "目标条目 · D:\\B\\b.exe" },
  ]);
});

test("checkDrive joins warnings and turns a failure into a warning, never rejecting", async () => {
  const api = (sync: () => Promise<{ warnings: string[] }>) =>
    ({ driveSync: sync }) as unknown as SavesApi;
  expect(await checkDrive(api(async () => ({ warnings: [] })))).toBeUndefined();
  expect(await checkDrive(api(async () => ({ warnings: ["一", "二"] })))).toBe("一。二");
  expect(
    await checkDrive(
      api(async () => {
        throw new Error("网络断开");
      }),
    ),
  ).toBe("无法同步 Drive · 网络断开");
});
