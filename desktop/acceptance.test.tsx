// End-to-end acceptance of the new nsh shell: the main window (library, cheats, settings)
// and the reference overlay, wired to the in-memory fake cores and fake global shortcut
// (the same stand-ins the core's fake tool and fake Agent produce).
import { expect, open, test } from "nsh/test";
import type { SaveStatus, SaveVersion } from "desktop-native";
import type { Sheet } from "./src/reference";
import { acceptanceParams, type AcceptanceConfig } from "./test/acceptance-config";
import { catalogOf, cheatGame, cheatResource, cheatVersion, textEntry } from "./test/fake-cheats";

function openAcceptance(
  config: AcceptanceConfig,
  options: { storage?: Record<string, string> } = {},
) {
  return open("./test/acceptance-harness.tsx", {
    platform: "windows",
    width: 1100,
    height: 780,
    clock: {},
    storage: options.storage ?? null,
    host: { params: acceptanceParams(config) },
  });
}

const hasText = (app: { texts: () => string[] }, needle: string): boolean =>
  app.texts().some((text) => text.includes(needle));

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

const sheet: Sheet = {
  game: 1,
  title: "Alpha",
  resources: [
    {
      id: "r1",
      name: "默认表",
      kind: "text",
      author: "作者",
      source_url: "",
      source_status: "unknown",
      notes: "",
      default: true,
      version: {
        id: "v1",
        release: "1.0",
        game_version: "1.2",
        instructions: "先备份存档",
        features: [
          { original: "Infinite HP", zh: "无限生命", hotkey: "F5", note: "按一下", source: "手册" },
        ],
        entries: [textEntry("give 100", "加钱", "金钱", "控制台")],
      },
    },
  ],
};

test("a player adds a game, launches it with the fake tool and reads the sheet in the reference overlay", async () => {
  const app = await openAcceptance({
    library: {
      paths: {
        executable: "C:\\Games\\Alpha\\alpha.exe",
        working_directory: "C:\\Games\\Alpha",
        save_directory: "C:\\Games\\Alpha\\saves",
      },
      stats: { "1": { total_played_ms: 0 } },
      statsAfterLaunch: { "1": { total_played_ms: 3_600_000 } },
      launch: { "1": "echo" },
      cheatPlans: {
        "1": {
          always: false,
          tool: { resource: "r1", version: "v1", name: "默认表", kind: "text", timing: { mode: "after_game" } },
          reason: null,
        },
      },
    },
    cheats: {
      catalog: catalogOf(
        [
          cheatResource("r1", {
            entry_id: "entry-1",
            metadata: { name: "默认表", kind: "text", author: "作者" },
            versions: [
              cheatVersion("v1", { entries: [textEntry("give 100", "加钱", "金钱", "控制台")] }),
            ],
          }),
        ],
        [cheatGame(1, "Alpha")],
      ),
    },
    reference: {
      games: [{ id: 1, title: "Alpha" }],
      sheets: { "1": sheet },
    },
  });

  await app.waitFor("id:library-empty");
  await app.press("id:empty-import-game");
  await app.waitFor("id:entry-picker");
  await app.press("id:entry-create");
  await app.waitFor("id:game-dialog");
  await app.type("id:game-title", "Alpha");
  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\Alpha\\alpha.exe");
  await app.press("id:browse-cwd");
  await app.waitUntil(() => app.value("id:game-cwd") === "C:\\Games\\Alpha");
  await app.press("id:browse-save-dir");
  await app.waitUntil(() => app.value("id:game-save-dir") === "C:\\Games\\Alpha\\saves");
  await app.press("id:save-game");

  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha"));
  await app.waitUntil(() => app.enabled("id:play-game"));
  await app.waitUntil(() => app.shows("id:cheat-badge-1"));
  expect(app.shows("id:game-total-played >> text:0 秒")).toBe(true);

  // The player opens "管理金手指" from the game menu, checks "启用金手指", returns to the library, then starts the game.
  await app.press("id:game-more");
  await app.waitFor("id:action-manage-cheats");
  await app.press("id:action-manage-cheats");
  await app.waitFor("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled !== true);
  await app.press("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.checked === "true");
  await app.press("id:cheats-back");
  await app.waitUntil(() => app.shows("id:cheat-notice >> text:/已启用金手指 · 默认表/"));
  await app.press("id:play-game");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic tool:r1:v1"));
  await app.waitUntil(() => app.shows("id:game-total-played >> text:1 小时 0 秒"));
  await app.waitUntil(() => hasText(app, "follow:1"));

  // The global toggle shows the overlay for the followed game without taking focus.
  await app.waitUntil(() => app.shows("id:accept-registered >> text:ctrl+alt+f1"));
  await app.press("id:accept-toggle-key");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => app.window("reference").state()?.visible === true);
  expect(app.window("reference").state()?.focused).toBe(false);
  await app.waitFor("id:reference-resource-r1");
  expect(app.texts()).toContain("默认表");
  expect(app.texts()).toContain("· 默认");
  expect(app.texts()).toContain("文本秘籍 · 1.0 · 适用 1.2 · 作者 作者");
  expect(app.texts()).toContain("无限生命");
  expect(app.texts()).toContain("F5");
  expect(app.texts()).toContain("加钱");
  await app.press("id:reference-entry-r1-0-copy");
  await app.waitUntil(() => app.clipboard() === "give 100");

  // Hiding it and opening it from "管理金手指" -> "速查" takes the focus; the game menu no longer shows it.
  await app.press("id:reference-hide");
  await app.waitUntil(() => app.window("reference").state() === null);
  await app.press("id:game-more");
  await app.waitFor("id:action-manage-cheats");
  expect(app.shows("id:action-reference-cheat")).toBe(false);
  await app.press("id:action-manage-cheats");
  await app.waitFor("id:open-reference");
  await app.press("id:open-reference");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => app.window("reference").state()?.focused === true);
});

test("the cheats page imports a file and a fake Agent's validated package", async () => {
  const filePreview = {
    status: "ready" as const,
    fingerprint: "abcdef1234567890abcdef1234567890",
    kind: "text" as const,
    entry: "Tool.CT",
    files: [["Tool.CT", 2048] as [string, number]],
    readme: "使用说明",
    features: 2,
    revision: {
      name: "旧名字",
      author: "作者",
      author_url: "",
      source_url: "https://example.org/tool",
      notes: "",
      tags: ["tag"],
      release: "1.0",
      game_name: "Alpha",
      game_version: "",
      channel: "Steam",
      instructions: "先备份",
      entries: [textEntry("god", "无敌", "战斗")],
    },
    game: null,
    resource: null,
    duplicates: [],
  };
  const manifest = "C:\\runs\\1\\manifest.json";
  const agentPreview = {
    ...filePreview,
    readme: null,
    features: 0,
    revision: {
      ...filePreview.revision,
      name: "Agent 资源",
      author: "",
      author_url: "",
      source_url: "",
      notes: "",
      tags: [],
      game_version: "",
      channel: "",
      instructions: "",
      entries: [],
    },
  };
  const app = await openAcceptance({
    library: { games: [{ id: 1, title: "Alpha", installed: true }] },
    cheats: {
      catalog: catalogOf([], [cheatGame(1, "Alpha")]),
      paths: { cheat_file: "C:\\Games\\Tool.CT" },
      previews: { "C:\\Games\\Tool.CT": filePreview, [manifest]: agentPreview },
      // The fake Agent starts when the panel's 「运行」 is pressed and finishes with a valid
      // package that can be brought into the import preview.
      agentStarted: {
        phase: "finished",
        status: "succeeded",
        exitCode: 0,
        durationMs: 2300,
        manifestPath: manifest,
        validation: { schemaVersion: 1, items: [], errors: [] },
        canImport: true,
        hint: "校验通过，可带入导入预览",
        logTail: ["done"],
      },
    },
  });

  await app.waitFor("id:game-card-1");
  await app.press("id:nav-cheats");
  await app.waitFor("id:manage-game-1");
  await app.press("id:manage-game-1");
  await app.waitFor("id:open-import");
  await app.press("id:open-import");
  await app.waitFor("id:import-panel");
  await app.press("id:import-choose-file");
  await app.waitFor("id:import-preview");
  expect(app.shows("id:import-preview >> text:预览 · 文本秘籍 · Tool.CT")).toBe(true);
  await app.clear("id:revision-name");
  await app.type("id:revision-name", "导入的秘籍");
  await app.press("id:confirm-import");
  await app.waitUntil(() => app.texts().includes("已导入「导入的秘籍」，未运行任何文件"));
  await app.waitUntil(() => hasText(app, "导入的秘籍"));

  // The Agent run prepares, starts, finishes with a validated package, and that package goes
  // through the same preview and confirm.
  await app.waitFor("id:open-run");
  await app.press("id:open-run");
  await app.waitFor("id:run-panel");
  await app.waitUntil(() => app.shows("id:run-heading >> text:代跑 · Alpha · 待运行"));
  await app.press("id:run-start");
  await app.waitUntil(() => app.shows("id:run-heading >> text:代跑 · Alpha · 运行成功，校验通过"));
  expect(app.shows("id:run-result-line >> text:运行成功，校验通过 · 返回码 0 · 2.3 秒")).toBe(true);
  expect(app.shows("id:run-validation >> text:校验：通过，可带入导入预览")).toBe(true);
  await app.press("id:run-import");
  await app.waitFor("id:import-panel");
  await app.waitFor("id:import-preview");
  expect(app.shows("id:import-preview >> text:/预览 · 文本秘籍 · manifest\\.json/")).toBe(true);
  await app.press("id:confirm-import");
  await app.waitUntil(() => app.texts().includes("已导入「Agent 资源」，未运行任何文件"));
  await app.waitUntil(() => hasText(app, "Agent 资源"));
});

test("the save dialog, screenshot settings, cover key, log level and a manual update all work in the shell", async () => {
  const app = await openAcceptance(
    {
      library: { games: [{ id: 1, title: "Alpha", installed: true }] },
      saves: {
        status: { "1": baseStatus },
        snapshot: { "1": snapshotVersion },
        statusAfterSnapshot: { "1": { ...baseStatus, latest_local: snapshotVersion } },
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
        drive: { root: "G:\\Drive", confirmed: true, candidate: null },
        driveSyncWarnings: ["有 1 个警告"],
      },
      covers: { configured: false },
      updates: { next: "0.5.0", install: true },
    },
    { storage: { "automatic-updates": "off" } },
  );

  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => hasText(app, "有 1 个警告"));

  // A save snapshot from the game menu.
  await app.press("id:game-more");
  await app.waitFor("id:action-saves");
  await app.press("id:action-saves");
  await app.waitFor("id:save-dialog");
  await app.waitFor("id:save-fields");
  expect(app.shows("id:save-heading >> text:Alpha · 云端存档")).toBe(true);
  await app.press("id:save-snapshot");
  await app.waitUntil(() => hasText(app, "已保存到本机 · "));
  await app.waitUntil(() => hasText(app, "已写入 Drive 目录"));
  await app.waitUntil(() => hasText(app, "saveSnapshot:1"));
  await app.press("id:save-close");
  await app.waitUntil(() => !app.shows("id:save-dialog"));

  // Settings: the SteamGridDB API key is saved.
  await app.press("id:nav-settings");
  await app.waitFor("id:cover-settings-open");
  await app.press("id:cover-settings-open");
  await app.waitFor("id:cover-settings");
  await app.type("id:cover-key", "key-1");
  await app.press("id:cover-key-save");
  await app.waitUntil(() => app.shows("id:cover-settings-saved >> text:已保存 SteamGridDB API Key。"));
  await app.waitUntil(() => hasText(app, "已配置 SteamGridDB API Key"));

  // Settings: screenshot capture settings are saved, including the browsed folder.
  await app.waitFor("id:screenshot-form");
  await app.press("id:screenshot-browse");
  await app.waitUntil(() => app.value("id:screenshot-root") === "D:\\Pics");
  await app.press("id:screenshot-save");
  await app.waitUntil(() => hasText(app, "已保存截图设置。"));
  await app.waitUntil(() => hasText(app, "saveScreenshotSettings:true:123:false:false:false:D:\\Pics:true"));

  // Settings: the log level and a manual update check + install.
  await app.press("id:verbose-logging");
  await app.waitUntil(() => hasText(app, "saveLogLevel:debug"));
  await app.waitUntil(() => app.shows("id:update-status >> text:已开启详细日志"));
  await app.waitFor("id:check-update");
  await app.press("id:check-update");
  await app.waitUntil(() => app.shows("id:install-update"));
  expect(app.shows("id:install-update >> text:立即安装 v0.5.0")).toBe(true);
  await app.press("id:install-update");
  await app.waitUntil(() => hasText(app, "installUpdate"));
});

test("a blocked cheat launch opens the cheats page focused on that game", async () => {
  const app = await openAcceptance({
    library: {
      games: [{ id: 1, title: "Alpha", installed: true }],
      launch: { "1": [{ status: "tool_blocked", message: "默认金手指不可用" }, "echo"] },
    },
    cheats: { catalog: catalogOf([], [cheatGame(1, "Alpha")]) },
  });

  await app.waitFor("id:game-card-1");
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  expect(app.shows("id:launch-heading >> text:Alpha · 无法使用金手指启动")).toBe(true);
  await app.press("id:launch-repair");
  await app.waitUntil(() => app.shows("id:page-cheats"));
  await app.waitFor("id:cheats-heading >> text:Alpha #1 · 金手指");
  expect(app.shows("id:launch-dialog")).toBe(false);
  await app.press("id:cheats-all-games");
  await app.waitUntil(() => app.shows("id:cheats-heading >> text:金手指"));
  expect(app.shows("id:manage-game-1")).toBe(true);
});

test("coming back from a game's cheats keeps the library selection and carousel position", async () => {
  const games = Array.from({ length: 12 }, (_, index) => ({
    id: index + 1,
    title: "Game " + (index + 1),
    installed: true,
  }));
  const app = await openAcceptance({
    library: { games },
    cheats: { catalog: catalogOf([], games.map((game) => cheatGame(game.id, game.title))) },
  });
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Game 1"));

  // Move the carousel along and pick a game further in than the first page.
  await app.scroll("id:library-list", 520);
  const card = app.layout("id:game-card-5");
  expect(card).not.toBeNull();
  await app.press("id:game-card-5");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Game 5"));

  // 管理金手指 opens the cheats sub-page for that game, with a way back to the library.
  await app.press("id:game-more");
  await app.waitFor("id:action-manage-cheats");
  await app.press("id:action-manage-cheats");
  await app.waitFor("id:cheats-back");
  await app.waitUntil(() => app.shows("id:cheats-heading >> text:Game 5 #5 · 金手指"));
  await app.press("id:cheats-back");
  await app.waitUntil(() => app.shows("id:page-library"));
  await app.waitUntil(() => app.shows("id:selected-title >> text:Game 5"));
  expect(app.layout("id:game-card-5")).toMatchObject({ x: card!.x, y: card!.y });

  // Clicking the 游戏库 tab keeps the same state too.
  await app.press("id:game-more");
  await app.waitFor("id:action-manage-cheats");
  await app.press("id:action-manage-cheats");
  await app.waitFor("id:cheats-back");
  await app.press("id:nav-library");
  await app.waitUntil(() => app.shows("id:page-library"));
  await app.waitUntil(() => app.shows("id:selected-title >> text:Game 5"));
  expect(app.layout("id:game-card-5")).toMatchObject({ x: card!.x, y: card!.y });
});
