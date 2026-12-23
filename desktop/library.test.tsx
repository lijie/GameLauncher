import { expect, open, test } from "nsh/test";
import type { FakeCoversConfig } from "./test/fake-covers";
import type { FakeLibraryConfig } from "./test/fake-library";
import type { FakeSavesConfig } from "./test/fake-saves";
import type { Catalog } from "./src/cheats-api";
import { carouselWheelTarget } from "./src/library";

function openLibrary(
  config: FakeLibraryConfig,
  cheatCatalog?: Catalog,
  options: { saves?: FakeSavesConfig; covers?: FakeCoversConfig; height?: number } = {},
) {
  return open("./test/library-harness.tsx", {
    platform: "windows",
    width: 1100,
    height: options.height ?? 780,
    host: {
      params: {
        fakeLibrary: config,
        fakeCheats: cheatCatalog ? { catalog: cheatCatalog } : {},
        ...(options.saves ? { fakeSaves: options.saves } : {}),
        ...(options.covers ? { fakeCovers: options.covers } : {}),
      },
    },
  });
}

test("an empty library shows the empty state and an import entry", async () => {
  const app = await openLibrary({});
  await app.waitFor("id:library-empty");
  expect(app.texts()).toContain("游戏库为空");
  expect(app.shows("id:empty-import-game")).toBe(true);
  expect(app.texts()).toContain("游戏库为空");
  expect(app.shows("id:library-status >> text:游戏库为空")).toBe(true);
});

test("the library lists entries, selects the first and shows its details and stats", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true, added_unix_ms: 1_700_000_000_000 },
      { id: 2, title: "Beta", installed: false, added_unix_ms: null },
    ],
    stats: { "1": { last_played_unix_ms: 1_700_003_600_000, total_played_ms: 3_661_000 } },
  });
  await app.waitFor("id:game-card-1");
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.texts()).toContain("2 个游戏条目");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha"));
  expect(app.enabled("id:play-game")).toBe(true);
  expect(app.shows("id:play-reason")).toBe(false);
  await app.waitFor("text:1 小时 1 分钟 1 秒");

  await app.press("id:game-card-2");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Beta"));
  expect(app.enabled("id:play-game")).toBe(false);
  expect(app.shows("id:play-reason >> text:未配置本机安装")).toBe(true);
  expect(app.shows("id:game-added >> text:未知")).toBe(true);
  expect(app.shows("id:game-last-played >> text:尚未游玩")).toBe(true);
  expect(app.shows("id:game-total-played >> text:0 秒")).toBe(true);
});

test("selecting a game without a local installation keeps the page layout in place", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true, added_unix_ms: 1_700_000_000_000 },
      { id: 2, title: "Beta", installed: false, added_unix_ms: null },
    ],
  });
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha"));
  const installedPanel = app.layout("id:selected-game");
  const installedList = app.layout("id:library-list");
  expect(installedPanel).not.toBeNull();
  expect(installedList).not.toBeNull();

  await app.press("id:game-card-2");
  await app.waitUntil(() => app.shows("id:play-reason >> text:未配置本机安装"));
  expect(app.layout("id:selected-game")).toMatchObject({
    y: installedPanel!.y,
    height: installedPanel!.height,
  });
  expect(app.layout("id:library-list")).toMatchObject({ height: installedList!.height });
});

test("selecting a game with an always-cheat notice keeps the page layout in place", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true },
      { id: 2, title: "Beta", installed: true },
    ],
    cheatPlans: {
      "1": {
        always: true,
        tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
    },
  });
  await app.waitFor("id:game-card-2");
  await app.press("id:game-card-2");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Beta"));
  const plainPanel = app.layout("id:selected-game");
  const plainList = app.layout("id:library-list");
  expect(plainPanel).not.toBeNull();
  expect(plainList).not.toBeNull();

  await app.press("id:game-card-1");
  await app.waitFor("id:cheat-notice");
  expect(app.layout("id:selected-game")).toMatchObject({
    y: plainPanel!.y,
    height: plainPanel!.height,
  });
  expect(app.layout("id:library-list")).toMatchObject({ height: plainList!.height });
});

test("search filters entries and reports matches and empty states", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true },
      { id: 2, title: "Beta", installed: true },
    ],
  });
  await app.waitFor("id:game-card-1");

  await app.type("id:library-search", "bet");
  await app.waitUntil(() => app.texts().includes("“bet” · 1 个游戏条目"));
  expect(app.shows("id:game-card-1")).toBe(false);
  expect(app.shows("id:game-card-2")).toBe(true);
  await app.waitUntil(() => app.shows("id:selected-title >> text:Beta"));

  await app.clear("id:library-search");
  await app.type("id:library-search", "zzz");
  await app.waitUntil(() => app.texts().includes("“zzz” · 没有匹配的游戏条目"));
  expect(app.shows("id:library-empty")).toBe(true);
  expect(app.shows("id:library-empty >> text:没有匹配的游戏条目")).toBe(true);

  await app.clear("id:library-search");
  await app.waitUntil(() => app.texts().includes("2 个游戏条目"));
  expect(app.shows("id:game-card-1")).toBe(true);
});

test("filter popover combines installed, cheats and guide conditions with AND logic", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true, has_cheats: false, guide_kind: null },
      { id: 2, title: "Alpha Plus", installed: true, has_cheats: true, guide_kind: "walkthrough" },
      { id: 3, title: "Beta", installed: false, has_cheats: true, guide_kind: "reference" },
      { id: 4, title: "Gamma", installed: true, has_cheats: true, guide_kind: null },
    ],
  });
  await app.waitFor("id:game-card-1");
  expect(app.shows("id:library-filter-button >> text:筛选")).toBe(true);

  await app.press("id:library-filter-button");
  await app.waitFor("id:library-filter-menu");
  expect(app.enabled("id:filter-clear")).toBe(false);

  // Toggle installed and keep popover open for consecutive selection.
  await app.press("id:filter-installed");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 1"));
  expect(app.shows("id:library-filter-menu")).toBe(true);
  expect(app.enabled("id:filter-clear")).toBe(true);
  expect(app.shows("id:game-card-3")).toBe(false);
  expect(app.shows("id:game-card-1")).toBe(true);
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-4")).toBe(true);
  await app.waitUntil(() => app.texts().includes("本机已安装 · 3 个游戏条目"));

  // AND with has cheats.
  await app.press("id:filter-has-cheats");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 2"));
  expect(app.shows("id:library-filter-menu")).toBe(true);
  expect(app.shows("id:game-card-1")).toBe(false);
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-4")).toBe(true);
  await app.waitUntil(() => app.texts().includes("本机已安装、已配置金手指 · 2 个游戏条目"));

  // AND with has guide.
  await app.press("id:filter-has-guide");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 3"));
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-4")).toBe(false);
  await app.waitUntil(() =>
    app.texts().includes("本机已安装、已配置金手指、已有攻略 · 1 个游戏条目"),
  );

  // Uncheck one condition independently.
  await app.press("id:filter-installed");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 2"));
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-3")).toBe(true);
  await app.waitUntil(() => app.texts().includes("已配置金手指、已有攻略 · 2 个游戏条目"));

  // Close popover, combine with title search, then reopen to clear filters while keeping search text.
  await app.press("id:library-filter-button");
  await app.waitUntil(() => !app.shows("id:library-filter-menu"));
  await app.type("id:library-search", "alpha");
  await app.waitUntil(() =>
    app.texts().includes("“alpha” · 已配置金手指、已有攻略 · 1 个游戏条目"),
  );
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-3")).toBe(false);

  // Clear filters from popover while keeping search text.
  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-clear");
  await app.press("id:filter-clear");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选"));
  expect(app.value("id:library-search")).toBe("alpha");
  await app.waitUntil(() => app.texts().includes("“alpha” · 2 个游戏条目"));
  expect(app.shows("id:game-card-1")).toBe(true);
  expect(app.shows("id:game-card-2")).toBe(true);
});

test("empty state with search and filters hides import and clears only filters", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true, has_cheats: false, guide_kind: null },
      { id: 2, title: "Beta", installed: true, has_cheats: true, guide_kind: "walkthrough" },
    ],
  });
  await app.waitFor("id:game-card-1");

  await app.type("id:library-search", "alpha");
  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-has-cheats");
  await app.press("id:filter-has-cheats");

  await app.waitFor("id:library-empty");
  expect(app.shows("id:library-empty >> text:没有匹配的游戏条目")).toBe(true);
  expect(app.shows("id:empty-import-game")).toBe(false);
  expect(app.shows("id:empty-clear-filters")).toBe(true);
  await app.waitUntil(() =>
    app.texts().includes("“alpha” · 已配置金手指 · 没有匹配的游戏条目"),
  );

  await app.press("id:empty-clear-filters");
  await app.waitFor("id:game-card-1");
  expect(app.value("id:library-search")).toBe("alpha");
  expect(app.shows("id:library-filter-button >> text:筛选")).toBe(true);
  expect(app.shows("id:game-card-2")).toBe(false);
  await app.waitUntil(() => app.texts().includes("“alpha” · 1 个游戏条目"));
});

test("toggling archive view preserves active filters", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Live Plain", installed: true, has_cheats: false },
      { id: 2, title: "Live Cheat", installed: true, has_cheats: true },
      { id: 3, title: "Archived Plain", installed: true, has_cheats: false, archived: true },
      { id: 4, title: "Archived Cheat", installed: true, has_cheats: true, archived: true },
    ],
  });
  await app.waitFor("id:game-card-1");

  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-has-cheats");
  await app.press("id:filter-has-cheats");
  await app.waitUntil(() => app.texts().includes("已配置金手指 · 1 个游戏条目"));
  expect(app.shows("id:game-card-2")).toBe(true);

  await app.press("id:show-archive");
  await app.waitFor("id:game-card-4");
  expect(app.shows("id:game-card-3")).toBe(false);
  expect(app.shows("id:library-filter-button >> text:筛选 · 1")).toBe(true);
  await app.waitUntil(() => app.texts().includes("已配置金手指 · 1 个已归档条目"));
});

test("saving an added or edited game clears active filters and search text", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true, has_cheats: false, guide_kind: "reference" },
      { id: 2, title: "Beta", installed: true, has_cheats: false, guide_kind: null },
    ],
    paths: {
      executable: "C:\\Games\\New\\new.exe",
    },
  });
  await app.waitFor("id:game-card-1");

  // Activate guide filter and search, then add a game (no guide).
  await app.type("id:library-search", "alpha");
  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-has-guide");
  await app.press("id:filter-has-guide");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 1"));

  await app.press("id:add-game");
  await app.waitFor("id:entry-picker");
  await app.press("id:entry-create");
  await app.waitFor("id:game-dialog");
  await app.type("id:game-title", "Fresh Game");
  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\New\\new.exe");
  await app.press("id:save-game");

  await app.waitUntil(() => app.texts().includes("已添加 Fresh Game"));
  expect(app.value("id:library-search")).toBe("");
  expect(app.shows("id:library-filter-button >> text:筛选")).toBe(true);
  expect(app.shows("id:game-card-3")).toBe(true);
  await app.waitUntil(() => app.shows("id:selected-title >> text:Fresh Game"));

  // Activate guide filter and search with Alpha selected, then edit Alpha and verify both clear.
  await app.type("id:library-search", "alpha");
  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-has-guide");
  await app.press("id:filter-has-guide");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 1"));
  await app.waitFor("id:game-card-1");
  await app.press("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha"));
  await app.press("id:game-more");
  await app.waitFor("id:action-edit");
  await app.press("id:action-edit");
  await app.waitFor("id:game-dialog");
  await app.clear("id:game-title");
  await app.type("id:game-title", "Alpha Edited");
  await app.press("id:save-game");

  await app.waitUntil(() => app.texts().includes("已保存 Alpha Edited"));
  expect(app.value("id:library-search")).toBe("");
  expect(app.shows("id:library-filter-button >> text:筛选")).toBe(true);
  expect(app.shows("id:game-card-1")).toBe(true);
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-3")).toBe(true);
});

test("leaving library closes the filter popover and returning refreshes has_cheats immediately", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true, has_cheats: false }],
  });
  await app.waitFor("id:game-card-1");

  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-has-cheats");
  await app.press("id:filter-has-cheats");
  await app.waitFor("id:library-empty");
  await app.waitUntil(() => app.texts().includes("已配置金手指 · 没有匹配的游戏条目"));
  expect(app.shows("id:library-filter-menu")).toBe(true);

  await app.press("id:test-leave-library");
  await app.waitUntil(() => !app.shows("id:library-filter-menu"));

  await app.press("id:test-grant-cheat-1");
  await app.press("id:test-return-library");

  await app.waitFor("id:game-card-1", { timeout: 600 });
  await app.waitUntil(() => app.texts().includes("已配置金手指 · 1 个游戏条目"), { timeout: 600 });
});

test("filter popover and game actions popover close each other", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true, has_cheats: false }],
  });
  await app.waitFor("id:game-card-1");

  await app.press("id:library-filter-button");
  await app.waitFor("id:library-filter-menu");

  await app.press("id:game-more");
  await app.waitFor("id:action-history");
  expect(app.shows("id:library-filter-menu")).toBe(false);

  await app.press("id:library-filter-button");
  await app.waitFor("id:library-filter-menu");
  expect(app.shows("id:action-history")).toBe(false);
});

test("adding a game opens the picker, fills the form with the path pickers and saves", async () => {
  const app = await openLibrary({
    paths: {
      executable: "C:\\Games\\New\\new.exe",
      working_directory: "C:\\Games\\New",
      save_directory: "C:\\Games\\New\\saves",
      cover: "C:\\Games\\cover.png",
    },
  });
  await app.waitFor("id:add-game");
  await app.press("id:add-game");
  await app.waitFor("id:entry-picker");
  expect(app.shows("id:entry-picker >> text:按名称查找已有游戏条目")).toBe(true);
  await app.press("id:entry-create");
  await app.waitFor("id:game-dialog");
  expect(app.shows("id:game-heading >> text:新建游戏条目")).toBe(true);

  await app.type("id:game-title", "New Game");
  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\New\\new.exe");
  await app.press("id:browse-cwd");
  await app.waitUntil(() => app.value("id:game-cwd") === "C:\\Games\\New");
  await app.press("id:browse-save-dir");
  await app.waitUntil(() => app.value("id:game-save-dir") === "C:\\Games\\New\\saves");
  await app.press("id:browse-cover");
  await app.waitUntil(() => app.value("id:game-cover") === "C:\\Games\\cover.png");
  await app.type("id:game-args", "-windowed");
  await app.press("id:save-game");

  await app.waitUntil(() => app.texts().includes("已添加 New Game"));
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:New Game"));
  expect(app.shows("id:game-dialog")).toBe(false);
  expect(app.shows("id:game-card-1")).toBe(true);

  // The saved installation comes back in the edit form.
  await app.press("id:game-more");
  await app.waitFor("id:action-edit");
  await app.press("id:action-edit");
  await app.waitFor("id:game-dialog");
  await app.waitUntil(() => app.value("id:game-title") === "New Game");
  expect(app.value("id:game-executable")).toBe("C:\\Games\\New\\new.exe");
  expect(app.value("id:game-args")).toBe("-windowed");
  expect(app.value("id:game-cwd")).toBe("C:\\Games\\New");
  expect(app.value("id:game-save-dir")).toBe("C:\\Games\\New\\saves");
});

test("the add form requires a title and an executable", async () => {
  const app = await openLibrary({});
  await app.waitFor("id:add-game");
  await app.press("id:add-game");
  await app.waitFor("id:entry-picker");
  await app.press("id:entry-create");
  await app.waitFor("id:game-dialog");

  await app.press("id:save-game");
  await app.waitUntil(() => app.shows("id:game-form-error >> text:请填写游戏名称"));
  await app.type("id:game-title", "No Exe");
  await app.press("id:save-game");
  await app.waitUntil(() => app.shows("id:game-form-error >> text:请选择游戏程序"));
  expect(app.shows("id:game-card-1")).toBe(false);
});

test("editing a game saves the changed title and shows it in the library", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true, added_unix_ms: 1_700_000_000_000 }],
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-edit");
  await app.press("id:action-edit");
  await app.waitFor("id:game-dialog");
  await app.waitUntil(() => app.value("id:game-title") === "Alpha");
  expect(app.shows("id:game-heading >> text:编辑游戏")).toBe(true);

  await app.clear("id:game-title");
  await app.type("id:game-title", "Alpha Remastered");
  await app.press("id:save-game");
  await app.waitUntil(() => app.texts().includes("已保存 Alpha Remastered"));
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha Remastered"));
  expect(app.shows("id:game-dialog")).toBe(false);
});

test("archiving moves a game to the archive, where it cannot be launched or edited", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-archive");
  await app.press("id:action-archive");
  await app.waitUntil(() => app.texts().includes("已归档 Alpha"));
  await app.waitUntil(() => app.shows("id:library-empty"));
  expect(app.shows("id:game-card-1")).toBe(false);

  await app.press("id:show-archive");
  await app.waitFor("id:game-card-1");
  expect(app.texts()).toContain("1 个已归档条目");
  expect(app.shows("id:add-game")).toBe(false);
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha"));
  expect(app.enabled("id:play-game")).toBe(false);
  expect(app.shows("id:play-reason >> text:游戏已归档")).toBe(true);

  await app.press("id:game-more");
  await app.waitFor("id:action-archive");
  expect(app.shows("id:action-edit")).toBe(false);
  expect(app.shows("id:action-archive >> text:恢复")).toBe(true);
  await app.press("id:action-archive");
  await app.waitUntil(() => app.texts().includes("已恢复 Alpha"));
  await app.waitUntil(() => app.shows("id:library-empty"));
  expect(app.texts()).toContain("没有已归档的游戏条目");
});

test("the add picker finds an archived entry and configures its local installation", async () => {
  const app = await openLibrary({
    paths: { executable: "C:\\Games\\Old\\old.exe" },
    games: [{ id: 5, title: "Old Game", installed: false, archived: true }],
  });
  await app.waitFor("id:add-game");
  await app.press("id:add-game");
  await app.waitFor("id:entry-result-5");
  expect(app.shows("id:entry-result-5 >> text:未配置本机安装 · 已归档")).toBe(true);

  await app.press("id:entry-result-5");
  await app.waitFor("id:game-dialog");
  expect(app.shows("id:game-heading >> text:配置本机安装")).toBe(true);
  await app.waitUntil(() => app.value("id:game-title") === "Old Game");
  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\Old\\old.exe");
  await app.press("id:save-game");

  await app.waitUntil(() => app.texts().includes("已保存 Old Game"));
  await app.waitFor("id:game-card-5");
  expect(app.shows("id:add-game")).toBe(false);
  expect(app.shows("id:play-reason >> text:游戏已归档")).toBe(true);
});

test("launching asks for a save choice and reports the chosen continuation", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: {
      "1": [
        {
          status: "needs_choice",
          message: "本机存档与云端不一致",
          local_save: true,
          can_share: true,
          versions: [{ id: "v2", device: "PC", created_unix_ms: 1_700_000_000_000 }],
          heads: ["h1"],
        },
        "echo",
        {
          status: "needs_choice",
          message: "本机存档与云端不一致",
          local_save: true,
          can_share: true,
          versions: [{ id: "v2", device: "PC", created_unix_ms: 1_700_000_000_000 }],
          heads: ["h1"],
        },
        "echo",
      ],
    },
  });
  await app.waitFor("id:play-game");
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  expect(app.shows("id:launch-heading >> text:Alpha · 存档接续")).toBe(true);
  expect(app.shows("id:launch-message >> text:本机存档与云端不一致")).toBe(true);
  expect(app.shows("id:launch-local")).toBe(true);
  expect(app.shows("id:launch-share-local")).toBe(true);
  expect(app.shows("id:launch-new")).toBe(false);

  await app.press("id:launch-local");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice continue_local"));
  expect(app.shows("id:launch-dialog")).toBe(false);

  // The dialog offers restoring a listed version once one is chosen.
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  expect(app.enabled("id:launch-restore")).toBe(false);
  await app.press("id:launch-version-v2");
  expect(app.enabled("id:launch-restore")).toBe(true);
  expect(app.enabled("id:launch-share-version")).toBe(true);
  await app.press("id:launch-restore");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice restore:sync:v2"));
});

test("a new save starts fresh when there is no local save", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: {
      "1": [
        { status: "needs_choice", message: "云端有存档", local_save: false, can_share: false, versions: [], heads: [] },
        "echo",
      ],
    },
  });
  await app.waitFor("id:play-game");
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  expect(app.shows("id:launch-local")).toBe(false);
  expect(app.shows("id:launch-new")).toBe(true);
  await app.press("id:launch-new");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice start_new"));
});

test("a blocked tool launch offers a normal launch instead", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: {
      "1": [
        { status: "tool_blocked", message: "默认金手指不可用" },
        "echo",
      ],
    },
  });
  await app.waitFor("id:play-game");
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  expect(app.shows("id:launch-heading >> text:Alpha · 无法使用金手指启动")).toBe(true);
  expect(app.shows("id:launch-message >> text:/默认金手指不可用/")).toBe(true);
  expect(app.shows("id:launch-retry >> text:重试")).toBe(true);
  expect(app.shows("id:launch-normal")).toBe(true);
  await app.press("id:launch-normal");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic"));
});

test("a launch failure is shown in the status line and the dialog", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: {
      "1": [
        { status: "needs_choice", message: "选择进度", local_save: true, can_share: false, versions: [], heads: [] },
        "error:游戏文件不存在",
      ],
    },
  });
  await app.waitFor("id:play-game");
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  await app.press("id:launch-retry");
  await app.waitUntil(() => app.texts().includes("无法启动 Alpha · 游戏文件不存在"));
  expect(app.shows("id:launch-error >> text:游戏文件不存在")).toBe(true);
  expect(app.shows("id:launch-dialog")).toBe(true);
});

test("the play statistics refresh after a launch records a session", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    stats: { "1": { total_played_ms: 0 } },
    statsAfterLaunch: { "1": { total_played_ms: 3_600_000 } },
    launch: { "1": "echo" },
  });
  await app.waitFor("id:game-total-played >> text:0 秒");
  await app.press("id:play-game");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic"));
  await app.waitUntil(() => app.shows("id:game-total-played >> text:1 小时 0 秒"));
});

test("the play history dialog shows first, last and total play", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    stats: { "1": { first_played_unix_ms: null, last_played_unix_ms: 1_700_003_600_000, total_played_ms: 3_661_000 } },
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-history");
  await app.press("id:action-history");
  await app.waitFor("id:history-dialog");
  expect(app.shows("id:history-heading >> text:Alpha · 游玩记录")).toBe(true);
  await app.waitUntil(() => app.shows("id:history-total >> text:1 小时 1 分钟 1 秒"));
  expect(app.shows("id:history-first >> text:尚未游玩")).toBe(true);
  expect(app.shows("id:history-last")).toBe(true);
  expect(app.shows("id:history-last >> text:尚未游玩")).toBe(false);
  await app.press("id:history-close");
  await app.waitUntil(() => !app.shows("id:history-dialog"));
});

test("the game menu removes legacy launch entries while keeping running open and manage cheats", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: { "1": "echo" },
    cheatPlans: {
      "1": {
        always: false,
        tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
    },
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-cheat-open");
  expect(app.shows("id:action-cheat-launch")).toBe(false);
  expect(app.shows("id:action-cheat-always")).toBe(false);
  expect(app.shows("id:action-reference-cheat")).toBe(false);
  expect(app.shows("id:action-manage-cheats")).toBe(true);
  await app.press("id:action-cheat-open");
  await app.waitUntil(() => app.texts().includes("默认表 已打开"));

  // With the preference off, the play button launches normally without a tool.
  await app.press("id:play-game");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic"));

  await app.press("id:game-more");
  await app.waitFor("id:action-manage-cheats");
  await app.press("id:action-manage-cheats");
  await app.waitUntil(() => app.shows("id:opened-cheats >> text:1"));
});

test("when cheats are enabled for a game, the play button launches with the default tool and shows the notice", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: { "1": "echo" },
    cheatPlans: {
      "1": {
        always: true,
        tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
    },
  });
  await app.waitFor("id:cheat-notice");
  expect(
    app.shows("id:cheat-notice >> text:/已启用金手指 · 默认表（本机，启动游戏时自动拉起）/"),
  ).toBe(true);
  await app.press("id:play-game");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic tool:r1:v1"));
});

test("when cheats are enabled without a usable tool, the notice explains why and play launches normally", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: { "1": "echo" },
    cheatPlans: {
      "1": {
        always: true,
        tool: null,
        reason: "尚未设置默认金手指，请在管理中为此游戏选择默认版本",
      },
    },
  });
  await app.waitFor("id:cheat-notice");
  expect(
    app.shows(
      "id:cheat-notice >> text:/已启用金手指，但尚未设置默认金手指，请在管理中为此游戏选择默认版本，将正常启动。/",
    ),
  ).toBe(true);
  await app.press("id:play-game");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic"));
  expect(app.texts().some((text) => text.includes("tool:"))).toBe(false);
});

test("clicking play while the cheat plan is still loading waits for the plan and launches with the tool", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: { "1": "echo" },
    cheatPlanDelayed: true,
    cheatPlans: {
      "1": {
        always: true,
        tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
    },
  });
  await app.waitFor("id:play-game");
  expect(app.shows("id:cheat-notice")).toBe(false);
  await app.press("id:play-game");
  await app.press("id:release-library-plan");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic tool:r1:v1"));
});

test("a disabled action row dims its label and says why", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: false }],
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-history");
  expect(app.enabled("id:action-history")).toBe(true);
  expect(app.enabled("id:action-cheat-open")).toBe(false);
  const enabledLabel = app.spanStyle("id:action-history >> text:游玩记录");
  const disabledLabel = app.spanStyle(
    "id:action-cheat-open >> text:打开金手指（游戏运行中）",
  );
  expect(disabledLabel.color).not.toBe(enabledLabel.color);
  expect(app.shows("id:action-cheat-open-reason")).toBe(true);
  expect(app.shows("id:action-history-reason")).toBe(false);
});

test("the play history dialog lists cheat sessions, restore points and exit saves", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    stats: { "1": { first_played_unix_ms: 1_700_000_000_000, last_played_unix_ms: 1_700_000_000_000, total_played_ms: 60_000 } },
    cheatHistory: {
      "1": [
        {
          session_id: 7,
          started_unix_ms: 1_700_000_000_000,
          duration_ms: 60_000,
          running: false,
          restore_point: "rp1",
          exit_save: "es1",
          runs: [
            {
              name: "表",
              release: "1.0",
              version_id: "v1",
              requested_unix_ms: 1,
              while_running: false,
              outcome: "opened",
              detail: null,
              end: "closed",
            },
          ],
        },
        {
          session_id: null,
          started_unix_ms: 1_700_000_000_000,
          duration_ms: null,
          running: false,
          restore_point: null,
          exit_save: null,
          runs: [],
        },
      ],
    },
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-history");
  await app.press("id:action-history");
  await app.waitFor("id:history-cheats");
  await app.waitUntil(() =>
    app.shows("id:cheat-session-0 >> text:/已打开 表 · 1\\.0 · 游戏退出后已请求关闭/"),
  );
  expect(app.shows("id:cheat-session-0 >> text:/使用前恢复点 rp1/")).toBe(true);
  expect(app.shows("id:cheat-session-0 >> text:/退出存档 es1/")).toBe(true);
  expect(app.shows("id:cheat-session-1 >> text:/使用金手指启动 · 仅手动打开/")).toBe(true);
  expect(app.shows("id:cheat-session-1 >> text:/游戏未启动/")).toBe(true);
});

test("a blocked tool launch can open the cheats page to repair", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: {
      "1": [{ status: "tool_blocked", message: "默认金手指不可用" }, "echo"],
    },
  });
  await app.waitFor("id:play-game");
  await app.press("id:play-game");
  await app.waitFor("id:launch-dialog");
  await app.press("id:launch-repair");
  await app.waitUntil(() => app.shows("id:opened-cheats >> text:1"));
  expect(app.shows("id:launch-dialog")).toBe(false);
});

test("a game card shows a cheat summary badge when the game has cheat resources", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true }] },
    {
      games: [
        {
          id: 1,
          entry_id: "entry-1",
          title: "Alpha",
          archived: false,
          defaults: { shared: null, local: null },
          conflicts: [],
        },
      ],
      resources: [
        {
          id: "r1",
          entry_id: "entry-1",
          metadata: { name: "默认表", kind: "ct", author: "", source_url: "", notes: "", tags: [] },
          versions: [],
          timing: null,
        },
      ],
    },
  );
  await app.waitFor("id:game-card-1");
  await app.waitFor("id:cheat-badge-1");
  expect(app.shows("id:cheat-badge-1 >> text:✦")).toBe(true);
});

test("a passing launch follows the game in the reference window", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true }],
    launch: { "1": "echo" },
  });
  await app.waitFor("id:play-game");
  expect(app.shows("id:followed-reference >> text:1")).toBe(false);
  await app.press("id:play-game");
  await app.waitUntil(() => app.texts().includes("已启动 Alpha · choice automatic"));
  await app.waitUntil(() => app.shows("id:followed-reference >> text:1"));
});

test("cover cards are not clipped at 1100x780 with multi-line drive sync warnings", async () => {
  const warnings = [
    "无法同步游戏库 · 无法访问「我的云端硬盘」：G:\\我的云端硬盘",
    "无法同步金手指 · 无法访问「我的云端硬盘」：G:\\我的云端硬盘",
    "无法同步攻略 · 无法访问「我的云端硬盘」：G:\\我的云端硬盘",
  ];
  const app = await openLibrary(
    {
      games: [
        {
          id: 1,
          title: "FINAL FANTASY RESONANCE",
          installed: true,
          has_cover: true,
          added_unix_ms: 1_700_000_000_000,
        },
      ],
    },
    undefined,
    {
      saves: {
        drive: { root: "G:\\我的云端硬盘", confirmed: true, candidate: null },
        driveSyncWarnings: warnings,
      },
      covers: { configured: true, images: { "1": "data:image/png;base64,AAA" } },
    },
  );
  await app.waitFor("id:game-card-1");
  await app.waitFor("id:card-cover-1");
  await app.waitUntil(() =>
    app.shows("id:library-status >> text:/无法同步游戏库/"),
  );
  await app.waitUntil(() =>
    app.shows("id:library-status >> text:/无法同步攻略/"),
  );

  const list = app.layout("id:library-list");
  const card = app.layout("id:game-card-1");
  const cover = app.layout("id:card-cover-1");
  const panel = app.layout("id:selected-game");
  const page = app.layout("id:page-library");
  expect(list).not.toBeNull();
  expect(card).not.toBeNull();
  expect(cover).not.toBeNull();
  expect(panel).not.toBeNull();
  expect(page).not.toBeNull();

  expect(card!.y).toBeGreaterThanOrEqual(list!.y);
  expect(card!.y + card!.height).toBeLessThanOrEqual(list!.y + list!.height);
  expect(cover!.y).toBeGreaterThanOrEqual(card!.y);
  expect(cover!.y + cover!.height).toBeLessThanOrEqual(card!.y + card!.height);
  // library-harness.tsx renders 6 probe lines beneath LibraryPage (~101px), so compare against the
  // real 780px window height plus page-library's 24px bottom padding (py-6).
  expect(panel!.y + panel!.height + 24).toBeLessThanOrEqual(page!.y + 780);
});

test("cover cards keep their full height when the window is shorter", async () => {
  const app = await openLibrary(
    {
      games: [
        {
          id: 1,
          title: "FINAL FANTASY RESONANCE",
          installed: true,
          has_cover: true,
          added_unix_ms: 1_700_000_000_000,
        },
      ],
    },
    undefined,
    {
      height: 600,
      covers: { configured: true, images: { "1": "data:image/png;base64,AAA" } },
    },
  );
  await app.waitFor("id:game-card-1");
  await app.waitFor("id:card-cover-1");

  const list = app.layout("id:library-list");
  const card = app.layout("id:game-card-1");
  const cover = app.layout("id:card-cover-1");
  expect(list).not.toBeNull();
  expect(card).not.toBeNull();
  expect(cover).not.toBeNull();

  expect(card!.y).toBeGreaterThanOrEqual(list!.y);
  expect(card!.y + card!.height).toBeLessThanOrEqual(list!.y + list!.height);
  expect(cover!.y + cover!.height).toBeLessThanOrEqual(list!.y + list!.height);
});

function manyGames(count: number, prefix = "Game") {
  return Array.from({ length: count }, (_, index) => ({
    id: index + 1,
    title: `${prefix} ${index + 1}`,
    installed: true,
    added_unix_ms: 1_700_000_000_000,
  }));
}

test("carouselWheelTarget converts lines and points, respects control and clamps bounds", () => {
  const plain = { control: false, alt: false, shift: false, platform: false, altGraph: false };
  expect(
    carouselWheelTarget(0, 400, {
      delta: { x: 0, y: 3 },
      deltaMode: "lines",
      modifiers: plain,
    }),
  ).toBe(48);
  expect(
    carouselWheelTarget(100, 400, {
      delta: { x: 0, y: 80 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBe(180);
  expect(
    carouselWheelTarget(100, 400, {
      delta: { x: 0, y: 80 },
      deltaMode: "points",
      modifiers: { ...plain, control: true },
    }),
  ).toBeNull();
  expect(
    carouselWheelTarget(100, 400, {
      delta: { x: -60, y: 10 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBe(40);
  expect(
    carouselWheelTarget(20, 400, {
      delta: { x: 0, y: -80 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBe(0);
  expect(
    carouselWheelTarget(380, 400, {
      delta: { x: 0, y: 80 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBe(400);
  expect(
    carouselWheelTarget(0, 400, {
      delta: { x: 0, y: -80 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBeNull();
  expect(
    carouselWheelTarget(400, 400, {
      delta: { x: 0, y: 80 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBeNull();
  expect(
    carouselWheelTarget(0, 0.5, {
      delta: { x: 0, y: 80 },
      deltaMode: "points",
      modifiers: plain,
    }),
  ).toBeNull();
});

test("vertical mouse wheel scrolls the game carousel horizontally at 1100x780", async () => {
  const app = await openLibrary({ games: manyGames(10) });
  await app.waitFor("id:game-card-1");
  const before = app.layout("id:game-card-1");
  expect(before).not.toBeNull();

  await app.wheel("id:game-card-2", { y: 80 });
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && current.x < before!.x - 60;
  });

  await app.wheel("id:game-card-2", { y: -80 });
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && Math.abs(current.x - before!.x) <= 2;
  });
});

test("vertical mouse wheel scrolls only the carousel horizontally in a short window with overflow", async () => {
  const app = await openLibrary({ games: manyGames(10) }, undefined, { height: 600 });
  await app.waitFor("id:game-card-1");
  const beforeCard = app.layout("id:game-card-1");
  const beforePanel = app.layout("id:selected-game");
  expect(beforeCard).not.toBeNull();
  expect(beforePanel).not.toBeNull();

  await app.wheel("id:game-card-2", { y: 80 });
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && current.x < beforeCard!.x - 60;
  });
  expect(app.layout("id:selected-game")!.y).toBe(beforePanel!.y);
});

test("vertical mouse wheel scrolls the outer library body in a short window without overflow", async () => {
  const app = await openLibrary({ games: manyGames(2) }, undefined, { height: 600 });
  await app.waitFor("id:game-card-1");
  const beforeCard = app.layout("id:game-card-1");
  const beforePanel = app.layout("id:selected-game");
  expect(beforeCard).not.toBeNull();
  expect(beforePanel).not.toBeNull();

  await app.wheel("id:game-card-1", { y: 80 });
  await app.waitUntil(() => {
    const panel = app.layout("id:selected-game");
    return panel !== null && panel.y < beforePanel!.y - 20;
  });
  expect(app.layout("id:game-card-1")!.x).toBe(beforeCard!.x);
});

test("filtering an overflowing carousel down to fit unbinds wheel interception in a short window", async () => {
  const games = [
    { id: 1, title: "Keep Alpha", installed: true, added_unix_ms: 1_700_000_000_000 },
    { id: 2, title: "Keep Beta", installed: true, added_unix_ms: 1_700_000_000_000 },
    ...Array.from({ length: 8 }, (_, index) => ({
      id: index + 3,
      title: `Other ${index + 1}`,
      installed: true,
      added_unix_ms: 1_700_000_000_000,
    })),
  ];
  const app = await openLibrary({ games }, undefined, { height: 600 });
  await app.waitFor("id:game-card-1");
  const beforeCard = app.layout("id:game-card-1");
  const beforePanel = app.layout("id:selected-game");
  expect(beforeCard).not.toBeNull();
  expect(beforePanel).not.toBeNull();

  await app.wheel("id:game-card-2", { y: 80 });
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && current.x < beforeCard!.x - 60;
  });
  expect(app.layout("id:selected-game")!.y).toBe(beforePanel!.y);

  await app.type("id:library-search", "Keep");
  await app.waitUntil(() => !app.shows("id:game-card-3"));
  const panelAfterFilter = app.layout("id:selected-game");
  expect(panelAfterFilter).not.toBeNull();

  await app.wheel("id:game-card-1", { y: 80 });
  await app.waitUntil(() => {
    const panel = app.layout("id:selected-game");
    return panel !== null && panel.y < panelAfterFilter!.y - 20;
  });
});

test("clearing a search that unmounted the carousel resets wheel scrolling to 0", async () => {
  const app = await openLibrary({ games: manyGames(10) });
  await app.waitFor("id:game-card-1");
  const x0 = app.layout("id:game-card-1")!.x;

  await app.wheel("id:game-card-2", { y: 200 });
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && current.x < x0 - 150;
  });

  await app.type("id:library-search", "zzz");
  await app.waitFor("id:library-empty");

  await app.clear("id:library-search");
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && Math.abs(current.x - x0) <= 2;
  });

  await app.wheel("id:game-card-2", { y: 80 });
  await app.waitUntil(() => {
    const current = app.layout("id:game-card-1");
    return current !== null && current.x < x0 - 60;
  });
  const afterRemountWheel = app.layout("id:game-card-1");
  expect(afterRemountWheel).not.toBeNull();
  expect(Math.abs(afterRemountWheel!.x - (x0 - 80))).toBeLessThan(10);
});

test("toggle-like updates cover badge on covered and coverless cards without shifting panel layout", async () => {
  const app = await openLibrary(
    {
      games: [
        { id: 1, title: "With Cover", installed: true, has_cover: true, liked: false },
        { id: 2, title: "No Cover", installed: true, has_cover: false, liked: true },
      ],
    },
    undefined,
    { covers: { images: { "1": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=" } } },
  );
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:With Cover"));
  const initialPanel = app.layout("id:selected-game");
  expect(initialPanel).not.toBeNull();
  expect(app.shows("id:like-badge-1")).toBe(false);
  expect(app.shows("id:like-badge-2")).toBe(true);

  await app.press("id:toggle-like");
  await app.waitFor("id:like-badge-1");
  await app.waitUntil(() => app.texts().includes("已收藏 With Cover"));
  expect(app.layout("id:selected-game")).toMatchObject({
    y: initialPanel!.y,
    height: initialPanel!.height,
  });

  await app.press("id:toggle-like");
  await app.waitUntil(() => !app.shows("id:like-badge-1"));
  await app.waitUntil(() => app.texts().includes("已取消收藏 With Cover"));
  expect(app.layout("id:selected-game")).toMatchObject({
    y: initialPanel!.y,
    height: initialPanel!.height,
  });

  // Also works on a coverless entry.
  await app.press("id:game-card-2");
  await app.waitUntil(() => app.shows("id:selected-title >> text:No Cover"));
  expect(app.shows("id:like-badge-2")).toBe(true);
  await app.press("id:toggle-like");
  await app.waitUntil(() => !app.shows("id:like-badge-2"));
  await app.waitUntil(() => app.texts().includes("已取消收藏 No Cover"));
});

test("like failure surfaces status error without mutating card badge", async () => {
  const app = await openLibrary({
    games: [{ id: 1, title: "Alpha", installed: true, liked: false }],
    likeError: "disk locked",
  });
  await app.waitFor("id:game-card-1");
  expect(app.shows("id:like-badge-1")).toBe(false);

  await app.press("id:toggle-like");
  await app.waitUntil(() => app.texts().includes("无法收藏 Alpha · disk locked"));
  expect(app.shows("id:like-badge-1")).toBe(false);
});

test("liked filter combines with search and other filters and unliking filters out smoothly", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha One", installed: true, has_cheats: true, liked: true },
      { id: 2, title: "Alpha Two", installed: false, has_cheats: true, liked: true },
      { id: 3, title: "Beta", installed: true, has_cheats: false, liked: false },
    ],
  });
  await app.waitFor("id:game-card-1");

  await app.type("id:library-search", "alpha");
  await app.press("id:library-filter-button");
  await app.waitFor("id:filter-liked");
  await app.press("id:filter-liked");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 1"));
  expect(app.shows("id:game-card-1")).toBe(true);
  expect(app.shows("id:game-card-2")).toBe(true);
  expect(app.shows("id:game-card-3")).toBe(false);

  // AND with installed filter.
  await app.press("id:filter-installed");
  await app.waitUntil(() => app.shows("id:library-filter-button >> text:筛选 · 2"));
  expect(app.shows("id:game-card-1")).toBe(true);
  expect(app.shows("id:game-card-2")).toBe(false);

  // Close popover, drop installed filter so both liked Alpha games match, then unlike Alpha One.
  await app.press("id:filter-installed");
  await app.press("id:library-filter-button");
  await app.waitUntil(() => !app.shows("id:library-filter-menu"));
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha One"));

  await app.press("id:toggle-like");
  await app.waitUntil(() => !app.shows("id:game-card-1"));
  expect(app.shows("id:game-card-2")).toBe(true);
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha Two"));
  expect(app.value("id:library-search")).toBe("alpha");
  expect(app.shows("id:library-filter-button >> text:筛选 · 1")).toBe(true);

  // Unlike the last remaining match: enters empty state without clearing search/filter.
  await app.press("id:toggle-like");
  await app.waitFor("id:library-empty");
  expect(app.shows("id:library-empty >> text:没有匹配的游戏条目")).toBe(true);
  expect(app.value("id:library-search")).toBe("alpha");
  expect(app.shows("id:library-filter-button >> text:筛选 · 1")).toBe(true);
});

test("toggling like works in archived view", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Live", installed: true, liked: false },
      { id: 2, title: "Old Favorite", installed: true, archived: true, liked: false },
    ],
  });
  await app.waitFor("id:game-card-1");
  await app.press("id:show-archive");
  await app.waitFor("id:game-card-2");
  expect(app.shows("id:like-badge-2")).toBe(false);

  await app.press("id:toggle-like");
  await app.waitFor("id:like-badge-2");
  await app.waitUntil(() => app.texts().includes("已收藏 Old Favorite"));
});

test("switching selection while setLiked is in flight keeps the new selection and disables toggle-like while pending", async () => {
  const app = await openLibrary({
    games: [
      { id: 1, title: "Alpha", installed: true, liked: false },
      { id: 2, title: "Beta", installed: true, liked: false },
    ],
    likeDelayed: true,
  });
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Alpha"));

  await app.press("id:toggle-like");
  await app.waitUntil(() => !app.enabled("id:toggle-like"));

  await app.press("id:game-card-2");
  await app.waitUntil(() => app.shows("id:selected-title >> text:Beta"));

  await app.press("id:release-like");
  await app.waitFor("id:like-badge-1");
  await app.waitUntil(() => app.enabled("id:toggle-like"));
  expect(app.shows("id:selected-title >> text:Beta")).toBe(true);
});
