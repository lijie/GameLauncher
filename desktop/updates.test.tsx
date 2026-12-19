import { expect, open, test } from "nsh/test";
import type { FakeCoversConfig } from "./test/fake-covers";
import type { FakeUpdatesConfig } from "./test/fake-updates";

function openSettings(options: {
  updates?: FakeUpdatesConfig;
  covers?: FakeCoversConfig;
  storage?: Record<string, string>;
} = {}) {
  return open("./test/settings-harness.tsx", {
    platform: "windows",
    width: 900,
    height: 900,
    clock: {},
    storage: options.storage ?? null,
    host: {
      params: {
        fakeUpdates: options.updates ?? {},
        fakeCovers: options.covers ?? {},
      },
    },
  });
}

const hasText = (app: { texts: () => string[] }, needle: string): boolean =>
  app.texts().some((text) => text.includes(needle));

const checked = (app: { accessibility: (selector: string) => { checked?: string | null } | null }, id: string) =>
  app.accessibility("id:" + id)?.checked === "true";

const off = { "automatic-updates": "off" };

test("the settings page shows the version and log settings and saves the verbose choice", async () => {
  const app = await openSettings({
    storage: off,
    updates: { logs: { level: "info", folder: "C:\\Data\\logs" } },
  });
  await app.waitFor("id:page-settings");
  await app.waitUntil(() => app.shows("id:log-folder >> text:C:\\Data\\logs"));
  expect(app.shows("id:update-version >> text:游戏启动器 v0.4.0")).toBe(true);
  expect(checked(app, "verbose-logging")).toBe(false);

  await app.press("id:verbose-logging");
  await app.waitUntil(() => hasText(app, "saveLogLevel:debug"));
  await app.waitUntil(() => app.shows("id:update-status >> text:已开启详细日志"));
  expect(checked(app, "verbose-logging")).toBe(true);

  await app.press("id:verbose-logging");
  await app.waitUntil(() => hasText(app, "saveLogLevel:info"));
  await app.waitUntil(() => app.shows("id:update-status >> text:已恢复常规日志"));
  expect(checked(app, "verbose-logging")).toBe(false);

  await app.press("id:open-logs");
  await app.waitUntil(() => hasText(app, "openLogs"));
  await app.press("id:release-page");
  await app.waitUntil(() => hasText(app, "releasePage"));
});

test("a failed log-level save keeps the previous choice and reports the error", async () => {
  const app = await openSettings({
    storage: off,
    updates: { saveLogError: "磁盘只读" },
  });
  await app.waitFor("id:verbose-logging");
  await app.press("id:verbose-logging");
  await app.waitUntil(() => app.shows("id:update-status >> text:无法保存日志设置 · 磁盘只读"));
  expect(checked(app, "verbose-logging")).toBe(false);
});

test("automatic updates start on and the toggle is remembered", async () => {
  const app = await openSettings();
  await app.waitFor("id:automatic-updates");
  await app.waitUntil(() => app.shows("id:update-version"));
  expect(checked(app, "automatic-updates")).toBe(true);

  await app.press("id:automatic-updates");
  await app.waitUntil(() => app.storage()["automatic-updates"] === "off");
  expect(checked(app, "automatic-updates")).toBe(false);
  await app.press("id:automatic-updates");
  await app.waitUntil(() => app.storage()["automatic-updates"] === "on");
  expect(checked(app, "automatic-updates")).toBe(true);
});

test("a turned-off preference skips the automatic check at launch", async () => {
  const app = await openSettings({
    storage: off,
    updates: { next: "0.5.0" },
  });
  await app.waitFor("id:automatic-updates");
  await app.waitUntil(() => app.shows("id:update-version"));
  expect(checked(app, "automatic-updates")).toBe(false);
  expect(hasText(app, "checkUpdate")).toBe(false);
  expect(app.shows("id:install-update")).toBe(false);
});

test("a build without updates disables the toggle and check button", async () => {
  const app = await openSettings({
    updates: { start: { version: "0.4.0", enabled: false, result: "" } },
  });
  await app.waitFor("id:automatic-updates");
  await app.waitUntil(() => app.shows("id:update-status >> text:当前构建未启用更新"));
  expect(app.enabled("id:automatic-updates")).toBe(false);
  expect(app.enabled("id:check-update")).toBe(false);
  expect(hasText(app, "checkUpdate")).toBe(false);
});

test("previous update results are reported at launch", async () => {
  const updated = await openSettings({
    storage: off,
    updates: { start: { version: "0.4.0", enabled: true, result: "updated" } },
  });
  await updated.waitUntil(() =>
    updated.shows("id:update-status >> text:已更新至 v0.4.0 · 查看更新日志"),
  );
  updated.dispose();

  const failed = await openSettings({
    storage: off,
    updates: { start: { version: "0.4.0", enabled: true, result: "failed" } },
  });
  await failed.waitUntil(() =>
    failed.shows("id:update-status >> text:安装失败，已保留原版本 · 手动下载"),
  );
});

test("a manual check shows download progress and installs the ready update at once", async () => {
  const app = await openSettings({
    storage: off,
    updates: { next: "0.5.0", checkDelay: 1500, progress: [30, 60], install: true },
  });
  await app.waitFor("id:check-update");
  await app.press("id:check-update");
  await app.waitUntil(() => app.shows("id:update-status >> text:正在检查更新…"));
  expect(app.enabled("id:check-update")).toBe(false);

  await app.clock!.runFor(600);
  await app.waitUntil(() => app.shows("id:update-status >> text:正在下载更新 · 30%"));
  expect(app.shows("id:update-progress")).toBe(true);

  await app.clock!.runFor(1000);
  await app.waitUntil(() => app.shows("id:install-update"));
  expect(hasText(app, "checkUpdate")).toBe(true);
  expect(app.shows("id:install-update >> text:立即安装 v0.5.0")).toBe(true);

  await app.press("id:install-update");
  await app.waitUntil(() => hasText(app, "installUpdate"));
});

test("a successful install quits the launcher so the updater can take the lock", async () => {
  const app = await openSettings({
    storage: off,
    updates: { next: "0.5.0", install: true },
  });
  await app.waitFor("id:check-update");
  await app.press("id:check-update");
  await app.waitUntil(() => app.shows("id:install-update"));
  expect(app.quit()).toBe(false);
  await app.press("id:install-update");
  await app.waitUntil(() => hasText(app, "installUpdate"));
  await app.waitUntil(() => app.quit());
  expect(app.quit()).toBe(true);
});

test("a busy install leaves the launcher running", async () => {
  const app = await openSettings({
    storage: off,
    updates: { next: "0.5.0", install: false },
  });
  await app.waitFor("id:check-update");
  await app.press("id:check-update");
  await app.waitUntil(() => app.shows("id:install-update"));
  await app.press("id:install-update");
  await app.waitUntil(() => hasText(app, "installUpdate"));
  await app.waitUntil(() => app.shows("id:update-status >> text:正在等待游玩会话或其他窗口结束"));
  expect(app.quit()).toBe(false);
});

test("an idle app installs a ready update after the delay", async () => {
  const app = await openSettings({
    storage: off,
    updates: { next: "0.5.0", install: true },
  });
  await app.waitFor("id:check-update");
  await app.press("id:check-update");
  await app.waitUntil(() => hasText(app, "checkUpdate"));
  expect(hasText(app, "installUpdate")).toBe(false);
  await app.waitUntil(() => app.shows("id:update-status >> text:即将自动重启，安装 v0.5.0"));
  await app.clock!.runFor(2600);
  await app.waitUntil(() => hasText(app, "installUpdate"));
});

test("an up-to-date check and a failed check both keep the check button usable", async () => {
  const current = await openSettings({
    storage: off,
    updates: { next: null },
  });
  await current.waitFor("id:check-update");
  await current.press("id:check-update");
  await current.waitUntil(() => current.shows("id:update-status >> text:已是最新版本"));
  expect(current.enabled("id:check-update")).toBe(true);
  expect(hasText(current, "installUpdate")).toBe(false);
  current.dispose();

  const failing = await openSettings({
    storage: off,
    updates: { checkError: "更新签名验证失败" },
  });
  await failing.waitFor("id:check-update");
  await failing.press("id:check-update");
  await failing.waitUntil(() =>
    failing.shows("id:update-status >> text:更新未完成，可重试或从发布页手动下载"),
  );
  expect(failing.enabled("id:check-update")).toBe(true);
});

test("the online-cover settings section saves, clears and reports key errors", async () => {
  const app = await openSettings({ covers: { configured: false }, storage: off });
  await app.waitFor("id:cover-settings-open");
  await app.waitUntil(() => hasText(app, "未配置 SteamGridDB API Key"));
  await app.press("id:cover-settings-open");
  await app.waitFor("id:cover-settings");
  expect(app.shows("id:cover-key-clear")).toBe(false);
  await app.press("id:cover-key-page");
  await app.waitUntil(() => hasText(app, "openCoverKeyPage"));

  await app.type("id:cover-key", "key-1");
  await app.press("id:cover-key-save");
  await app.waitUntil(() => !app.shows("id:cover-settings"));
  await app.waitUntil(() =>
    app.shows("id:cover-settings-saved >> text:已保存 SteamGridDB API Key。"),
  );
  await app.waitUntil(() => hasText(app, "configureCoverKey:key-1"));
  await app.waitUntil(() => hasText(app, "已配置 SteamGridDB API Key"));

  await app.press("id:cover-settings-open");
  await app.waitFor("id:cover-settings");
  await app.waitFor("id:cover-key-clear");
  await app.press("id:cover-key-clear");
  await app.waitUntil(() => !app.shows("id:cover-settings"));
  await app.waitUntil(() =>
    app.shows("id:cover-settings-saved >> text:已清除 SteamGridDB API Key。"),
  );

  const failing = await openSettings({
    storage: off,
    covers: {
      configured: true,
      errors: { configureCoverKey: "无法更新本机 API Key · 拒绝访问" },
    },
  });
  await failing.waitFor("id:cover-settings-open");
  await failing.press("id:cover-settings-open");
  await failing.waitFor("id:cover-settings");
  await failing.type("id:cover-key", "new-key");
  await failing.press("id:cover-key-save");
  await failing.waitUntil(() =>
    failing.shows("id:cover-key-error >> text:无法更新本机 API Key · 拒绝访问"),
  );
  expect(failing.shows("id:cover-settings")).toBe(true);
});

test("an automatic install waits while an operation is running", async () => {
  const app = await openSettings({
    storage: off,
    updates: { next: "0.5.0", install: true },
  });
  await app.waitFor("id:hold-busy");
  await app.press("id:hold-busy");
  await app.waitUntil(() => app.shows("id:hold-busy >> text:busy"));
  await app.press("id:check-update");
  await app.waitUntil(() => hasText(app, "checkUpdate"));
  await app.waitFor("id:install-update");
  await app.clock!.runFor(5000);
  expect(hasText(app, "installUpdate")).toBe(false);
  expect(app.shows("id:update-status >> text:v0.5.0 已就绪，空闲时自动重启")).toBe(true);

  await app.press("id:hold-busy");
  await app.waitUntil(() => app.shows("id:hold-busy >> text:idle"));
  await app.clock!.runFor(1200);
  await app.waitUntil(() => app.shows("id:update-status >> text:即将自动重启，安装 v0.5.0"));
  await app.clock!.runFor(2600);
  await app.waitUntil(() => hasText(app, "installUpdate"));
});
