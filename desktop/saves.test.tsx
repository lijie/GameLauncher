import { expect, open, test } from "nsh/test";
import type { SaveStatus, SaveVersion } from "desktop-native";
import { saveVersionLabel } from "./src/saves";
import type { FakeLibraryConfig } from "./test/fake-library";
import type { FakeSavesConfig } from "./test/fake-saves";

function openLibrary(library: FakeLibraryConfig, saves: FakeSavesConfig = {}) {
  return open("./test/library-harness.tsx", {
    platform: "windows",
    width: 1100,
    height: 780,
    host: { params: { fakeLibrary: library, fakeSaves: saves } },
  });
}

function openSettings(saves: FakeSavesConfig = {}) {
  return open("./test/settings-harness.tsx", {
    platform: "windows",
    width: 900,
    height: 780,
    host: { params: { fakeSaves: saves } },
  });
}

const hasText = (app: { texts: () => string[] }, needle: string): boolean =>
  app.texts().some((text) => text.includes(needle));

const allText = (app: { texts: () => string[] }): string => app.texts().join("\n");

const countOf = (app: { texts: () => string[] }, needle: string): number =>
  allText(app).split(needle).length - 1;

async function openGameAction(app: Awaited<ReturnType<typeof openLibrary>>, action: string) {
  await app.press("id:game-more");
  await app.waitFor("id:" + action);
  await app.press("id:" + action);
}

const baseStatus: SaveStatus = {
  directory: "G:\\Drive\\GameLauncher",
  local_directory: "C:\\Saves",
  drive_configured: true,
  legacy_folder_id: null,
  latest_local: null,
  pending: 0,
  local_error: null,
  drive_error: null,
};

const snapshotVersion: SaveVersion = {
  id: "v-snap",
  device: "PC",
  created_unix_ms: 1_700_000_000_000,
};

test("the save dialog reads the game's status, takes a snapshot and updates the status", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    {
      status: { "1": baseStatus },
      snapshot: { "1": snapshotVersion },
      statusAfterSnapshot: { "1": { ...baseStatus, latest_local: snapshotVersion } },
    },
  );
  await app.waitFor("id:game-card-1");
  await openGameAction(app, "action-saves");
  await app.waitFor("id:save-dialog");
  await app.waitFor("id:save-fields");

  expect(app.shows("id:save-heading >> text:Alpha · 云端存档")).toBe(true);
  expect(hasText(app, "本机存档位置 · C:\\Saves")).toBe(true);
  expect(hasText(app, "传输进度请在 Drive 桌面端查看。")).toBe(true);
  expect(app.enabled("id:save-snapshot")).toBe(true);
  expect(app.enabled("id:save-list-sync")).toBe(true);
  expect(app.enabled("id:save-list-backup")).toBe(true);
  // No local snapshot yet, and no legacy folder or pending versions.
  expect(app.enabled("id:save-list-local")).toBe(false);
  expect(app.shows("id:save-legacy")).toBe(false);
  expect(app.shows("id:save-retry")).toBe(false);

  await app.press("id:save-snapshot");
  await app.waitUntil(() => hasText(app, "已保存到本机 · "));
  await app.waitUntil(() => hasText(app, "已写入 Drive 目录"));
  await app.waitUntil(() => app.enabled("id:save-list-local"));
  expect(hasText(app, "传输进度请在 Drive 桌面端查看。")).toBe(true);
  expect(hasText(app, "saveStatus:1|saveSnapshot:1|saveStatus:1")).toBe(true);

  await app.press("id:save-close");
  await app.waitUntil(() => !app.shows("id:save-dialog"));
});

test("the save dialog imports a legacy folder, retries Drive, lists versions and restores one", async () => {
  const v1: SaveVersion = { id: "v1", device: "PC", created_unix_ms: 1_700_000_100_000 };
  const v2: SaveVersion = { id: "v2", device: "Laptop", created_unix_ms: 1_700_000_200_000 };
  const initial: SaveStatus = {
    ...baseStatus,
    legacy_folder_id: "legacy-1",
    latest_local: v1,
    pending: 2,
    drive_error: "写入失败",
  };
  const afterLegacy: SaveStatus = {
    ...baseStatus,
    legacy_folder_id: null,
    latest_local: v1,
    pending: 0,
  };
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    {
      status: { "1": initial },
      statusAfterLegacy: { "1": afterLegacy },
      legacyWarnings: { "1": ["旧版本已迁移"] },
      paths: { legacy_save_directory: "H:\\Legacy" },
      versions: { "1": { sync: [v1, v2], local: [], backup: [] } },
    },
  );
  await app.waitFor("id:game-card-1");
  await openGameAction(app, "action-saves");
  await app.waitFor("id:save-fields");

  expect(hasText(app, "2 份版本等待写入 Drive")).toBe(true);
  expect(hasText(app, "写入 Drive 失败 · 写入失败")).toBe(true);
  expect(
    hasText(app, "旧版 Drive 文件夹 ID · legacy-1。在资源管理器中找到对应文件夹后，可将原版本迁移到新目录。"),
  ).toBe(true);
  expect(app.shows("id:save-retry")).toBe(true);
  expect(app.shows("id:save-legacy")).toBe(true);

  // Retrying writes to Drive and re-reads the status.
  await app.press("id:save-retry");
  await app.waitUntil(() => hasText(app, "saveStatus:1|driveSync"));
  expect(hasText(app, "saveStatus:1")).toBe(true);

  // The legacy folder picker is cancelled by the fake? No: the path is chosen, then the folder is registered.
  await app.press("id:save-legacy");
  await app.waitUntil(() => hasText(app, "choosePath:legacy_save_directory"));
  await app.waitUntil(() => hasText(app, "saveLegacyFolder:1:H:\\Legacy"));
  await app.waitUntil(() => hasText(app, "旧版本已迁移"));
  await app.waitUntil(() => !app.shows("id:save-retry"));
  expect(app.shows("id:save-legacy")).toBe(false);

  // An empty local list says so instead of showing choices.
  await app.press("id:save-list-local");
  await app.waitUntil(() => hasText(app, "暂无本机版本。"));
  expect(app.shows("id:save-choices")).toBe(false);

  // The synced list offers its versions and restores the chosen one.
  await app.press("id:save-list-sync");
  await app.waitFor("id:save-choices");
  expect(app.shows("id:save-choices-label >> text:云端存档版本")).toBe(true);
  expect(app.enabled("id:save-restore-launch")).toBe(false);
  await app.press("id:save-versions");
  await app.press("text:" + saveVersionLabel(v2));
  await app.waitUntil(() => app.enabled("id:save-restore-launch"));
  await app.press("id:save-restore-launch");
  await app.waitUntil(() => hasText(app, "saveRestoreLaunch:1:sync:v2"));
  await app.waitUntil(() => !app.shows("id:save-dialog"));
  await app.waitUntil(() => hasText(app, "已恢复存档并启动 Alpha"));
  expect(app.shows("id:followed-reference >> text:1")).toBe(true);
  expect(app.shows("id:library-status >> text:已恢复存档并启动 Alpha")).toBe(true);
});

test("a failed status read shows the save dialog's error and hides the actions", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    { errors: { status: "无法读取存档状态" } },
  );
  await app.waitFor("id:game-card-1");
  await openGameAction(app, "action-saves");
  await app.waitFor("id:save-dialog");
  await app.waitUntil(() => app.shows("id:save-error"));
  expect(app.shows("id:save-error >> text:无法读取存档状态")).toBe(true);
  expect(app.shows("id:save-fields")).toBe(false);
  await app.press("id:save-close");
  await app.waitUntil(() => !app.shows("id:save-dialog"));
});

test("the game menu opens the screenshot folder and reports failures in the status line", async () => {
  const app = await openLibrary({ games: [{ id: 1, title: "Alpha", installed: false }] }, {});
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-open-screenshots");
  // Saves need a local installation, linking does too; screenshots are always available.
  expect(app.shows("id:action-saves")).toBe(false);
  expect(app.shows("id:action-link")).toBe(false);
  await app.press("id:action-open-screenshots");
  await app.waitUntil(() => hasText(app, "openScreenshots:1"));
  expect(app.shows("id:library-status >> text:1 个游戏条目")).toBe(true);

  const failing = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: false }] },
    { errors: { openScreenshots: "目录不存在" } },
  );
  await failing.waitFor("id:game-card-1");
  await failing.press("id:game-more");
  await failing.waitFor("id:action-open-screenshots");
  await failing.press("id:action-open-screenshots");
  await failing.waitUntil(() => hasText(failing, "无法打开截图文件夹 · 目录不存在"));
});

test("the first launch asks for the Drive folder, browses to it and configures sync", async () => {
  const app = await openLibrary(
    { games: [] },
    {
      drive: { root: null, confirmed: false, candidate: "G:\\My Drive" },
      paths: { drive_root: "H:\\MyDrive" },
      driveConfigureWarnings: ["已同步 2 个游戏"],
    },
  );
  await app.waitFor("id:drive-dialog");
  expect(app.shows("id:drive-heading >> text:Google Drive 设置")).toBe(true);
  expect(app.value("id:drive-root")).toBe("G:\\My Drive");
  // The first setup cannot be cancelled, only skipped.
  expect(app.shows("id:drive-cancel")).toBe(false);
  expect(app.shows("id:drive-skip >> text:暂时跳过")).toBe(true);
  expect(
    hasText(app, "每台电脑确认一次。游戏库和存档都放在此路径下的 GameLauncher 文件夹，由 Drive 桌面端传输。"),
  ).toBe(true);

  await app.press("id:drive-browse");
  await app.waitUntil(() => app.value("id:drive-root") === "H:\\MyDrive");
  await app.press("id:drive-submit");
  await app.waitUntil(() => hasText(app, "driveConfigure:H:\\MyDrive"));
  await app.waitUntil(() => !app.shows("id:drive-dialog"));
  await app.waitUntil(() => hasText(app, "已启用 Drive 同步。已同步 2 个游戏"));
});

test("a confirmed Drive root syncs on launch, from the toolbar and can be enabled on first launch", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    {
      drive: { root: "G:\\Drive", confirmed: true, candidate: null },
      driveSyncWarnings: ["有 1 个警告"],
    },
  );
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => hasText(app, "有 1 个警告"));
  expect(app.shows("id:drive-dialog")).toBe(false);
  await app.waitUntil(() => countOf(app, "driveSync") >= 1);

  await app.press("id:refresh-library");
  await app.waitUntil(() => countOf(app, "driveSync") >= 2);
  await app.waitUntil(() => hasText(app, "有 1 个警告"));

  // A failed sync still refreshes the library with its message.
  const failing = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    {
      drive: { root: "G:\\Drive", confirmed: true, candidate: null },
      errors: { driveSync: "网络断开" },
    },
  );
  await failing.waitFor("id:game-card-1");
  await failing.waitUntil(() => hasText(failing, "无法同步 Drive · 网络断开"));
  await failing.press("id:refresh-library");
  await failing.waitUntil(() => countOf(failing, "driveSync") >= 2);
  expect(hasText(failing, "无法同步 Drive · 网络断开")).toBe(true);
});

test("the entry picker shows the Drive sync warning before listing entries", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    { drive: { root: "G:\\Drive", confirmed: true, candidate: null }, driveSyncWarnings: ["需要同步"] },
  );
  await app.waitFor("id:add-game");
  await app.press("id:add-game");
  await app.waitFor("id:entry-picker");
  await app.waitUntil(() => hasText(app, "需要同步"));
  await app.waitFor("id:entry-result-1");
  expect(app.shows("id:entry-create")).toBe(true);
  expect(app.shows("id:entry-link")).toBe(false);
  expect(hasText(app, "driveSync")).toBe(true);
});

test("linking a game to another asks which local installation to keep and reloads the target's list", async () => {
  const app = await openLibrary(
    {
      games: [
        { id: 1, title: "Alpha", installed: true },
        { id: 2, title: "Beta", installed: true, archived: true },
      ],
    },
    { linkWarnings: ["旧版本已合并"], driveSyncWarnings: ["需要同步"] },
  );
  await app.waitFor("id:game-card-1");
  await openGameAction(app, "action-link");
  await app.waitFor("id:entry-picker");
  expect(app.shows("id:entry-picker-heading >> text:关联游戏条目 · Alpha")).toBe(true);
  expect(app.value("id:entry-search")).toBe("Alpha");
  expect(app.shows("id:entry-create")).toBe(false);
  expect(app.shows("id:entry-link")).toBe(true);
  expect(app.enabled("id:entry-link")).toBe(false);
  await app.waitUntil(() => hasText(app, "需要同步"));

  // The source is not offered as its own target; clearing the search shows the others.
  await app.clear("id:entry-search");
  await app.waitFor("id:entry-result-2");
  expect(app.shows("id:entry-result-1")).toBe(false);

  await app.press("id:entry-result-2");
  // Both entries have a local installation: the picker asks which one to keep.
  await app.waitFor("id:entry-installation");
  expect(app.enabled("id:entry-link")).toBe(false);
  // Choosing a target keeps the Drive sync warning visible.
  expect(hasText(app, "需要同步")).toBe(true);
  await app.press("id:entry-installation");
  await app.press("text:目标条目 · C:\\Games\\Beta\\game.exe");
  await app.waitUntil(() => app.enabled("id:entry-link"));
  await app.press("id:entry-link");
  await app.waitUntil(() => hasText(app, "linkGame:1:2:target"));
  await app.waitUntil(() => !app.shows("id:entry-picker"));
  await app.waitUntil(() => hasText(app, "已关联到 Beta。旧版本已合并"));
  // The library reloads the target's (archived) list.
  await app.waitFor("id:game-card-2");
  expect(app.shows("id:show-archive >> text:已归档")).toBe(true);
});

test("linking to an entry without a local installation needs no choice, and changing the search clears the target", async () => {
  const app = await openLibrary(
    {
      games: [
        { id: 1, title: "Alpha", installed: true },
        { id: 2, title: "Beta", installed: true },
        { id: 3, title: "Gamma", installed: false },
      ],
    },
    {},
  );
  await app.waitFor("id:game-card-1");
  await openGameAction(app, "action-link");
  await app.waitFor("id:entry-picker");
  await app.clear("id:entry-search");
  await app.waitFor("id:entry-result-2");

  await app.press("id:entry-result-2");
  await app.waitFor("id:entry-installation");
  // Typing a query that no longer matches the target forgets it and hides the installation choice.
  await app.type("id:entry-search", "Gam");
  await app.waitUntil(() => !app.shows("id:entry-installation"));
  expect(app.enabled("id:entry-link")).toBe(false);
  expect(app.shows("id:entry-result-2")).toBe(false);

  await app.press("id:entry-result-3");
  await app.waitUntil(() => app.enabled("id:entry-link"));
  expect(app.shows("id:entry-installation")).toBe(false);
  await app.press("id:entry-link");
  await app.waitUntil(() => hasText(app, "linkGame:1:3:null"));
  await app.waitUntil(() => !app.shows("id:entry-picker"));
  await app.waitUntil(() => hasText(app, "已关联到 Gamma。"));
});

test("the settings page saves screenshot settings, gating letter keys on Ctrl or Alt", async () => {
  const app = await openSettings({
    screenshot: {
      enabled: true,
      key: 123,
      ctrl: false,
      alt: false,
      shift: false,
      root: "C:\\Shots",
      sound: true,
    },
    paths: { screenshots: "D:\\Pics" },
  });
  await app.waitFor("id:screenshot-form");
  expect(app.value("id:screenshot-root")).toBe("C:\\Shots");
  expect(app.shows("id:screenshot-key >> text:F12")).toBe(true);

  // Without Ctrl or Alt only function keys are offered.
  await app.press("id:screenshot-key");
  expect(app.shows("text:F24")).toBe(true);
  expect(app.shows("text:A")).toBe(false);
  await app.press("text:F1");
  await app.waitUntil(() => app.shows("id:screenshot-key >> text:F1"));

  // Ctrl unlocks letters and digits; a letter stays while Ctrl is held.
  await app.press("id:screenshot-ctrl");
  await app.press("id:screenshot-key");
  expect(app.shows("text:A")).toBe(true);
  await app.press("text:A");
  await app.waitUntil(() => app.shows("id:screenshot-key >> text:A"));
  // Releasing Ctrl turns the letter back into F12.
  await app.press("id:screenshot-ctrl");
  await app.waitUntil(() => app.shows("id:screenshot-key >> text:F12"));

  // Alt also unlocks them; reset clears the modifiers and the key.
  await app.press("id:screenshot-alt");
  await app.press("id:screenshot-shift");
  await app.press("id:screenshot-key");
  await app.press("text:B");
  await app.waitUntil(() => app.shows("id:screenshot-key >> text:B"));
  await app.press("id:screenshot-reset");
  await app.waitUntil(() => app.shows("id:screenshot-key >> text:F12"));

  await app.press("id:screenshot-sound");
  await app.press("id:screenshot-browse");
  await app.waitUntil(() => app.value("id:screenshot-root") === "D:\\Pics");
  await app.clear("id:screenshot-root");
  await app.type("id:screenshot-root", " C:\\Shots2 ");
  await app.press("id:screenshot-save");
  await app.waitUntil(() => hasText(app, "saveScreenshotSettings:true:123:false:false:false:C:\\Shots2:false"));
  await app.waitUntil(() => hasText(app, "已保存截图设置。"));
});

test("a letter screenshot key loaded without Ctrl or Alt falls back to F12", async () => {
  const app = await openSettings({
    screenshot: {
      enabled: true,
      key: 65,
      ctrl: false,
      alt: false,
      shift: false,
      root: "C:\\Shots",
      sound: true,
    },
  });
  await app.waitFor("id:screenshot-form");
  expect(app.shows("id:screenshot-key >> text:F12")).toBe(true);
});

test("screenshot settings report load and save failures", async () => {
  const app = await openSettings({ errors: { screenshotSettings: "读取失败" } });
  await app.waitUntil(() => hasText(app, "无法读取截图设置 · 读取失败"));
  expect(app.shows("id:screenshot-form")).toBe(false);

  const failing = await openSettings({ errors: { saveScreenshot: "F12 已是金手指速查窗口的切换键，请换一个" } });
  await failing.waitFor("id:screenshot-form");
  await failing.press("id:screenshot-save");
  await failing.waitUntil(() => hasText(failing, "F12 已是金手指速查窗口的切换键，请换一个"));
  expect(failing.shows("id:screenshot-form")).toBe(true);
});

test("the settings page opens Drive settings, cancels, and can disable sync", async () => {
  const app = await openSettings({
    drive: { root: "G:\\Drive", confirmed: true, candidate: null },
  });
  await app.waitFor("id:drive-settings");
  await app.press("id:drive-settings");
  await app.waitFor("id:drive-dialog");
  expect(app.value("id:drive-root")).toBe("G:\\Drive");
  expect(app.shows("id:drive-cancel")).toBe(true);
  expect(app.shows("id:drive-skip >> text:停用同步")).toBe(true);
  await app.press("id:drive-cancel");
  await app.waitUntil(() => !app.shows("id:drive-dialog"));
  expect(hasText(app, "driveConfigure")).toBe(false);

  await app.press("id:drive-settings");
  await app.waitFor("id:drive-dialog");
  await app.press("id:drive-skip");
  await app.waitUntil(() => hasText(app, "driveConfigure:null"));
  await app.waitUntil(() => !app.shows("id:drive-dialog"));
  await app.waitUntil(() => app.shows("id:drive-status >> text:Drive 同步已停用。"));
});

test("Drive settings errors stay in the dialog and in the settings status line", async () => {
  const app = await openSettings({
    drive: { root: "G:\\Drive", confirmed: true, candidate: null },
    errors: { driveConfigure: "磁盘只读" },
  });
  await app.waitFor("id:drive-settings");
  await app.press("id:drive-settings");
  await app.waitFor("id:drive-dialog");
  await app.press("id:drive-submit");
  await app.waitUntil(() => hasText(app, "无法保存 Drive 设置 · 磁盘只读"));
  expect(app.shows("id:drive-dialog")).toBe(true);

  const failing = await openSettings({ errors: { driveSettings: "读不到设置" } });
  await failing.waitFor("id:drive-settings");
  await failing.press("id:drive-settings");
  await failing.waitUntil(() => failing.shows("id:drive-status >> text:无法读取 Drive 设置 · 读不到设置"));
  expect(failing.shows("id:drive-dialog")).toBe(false);
});
