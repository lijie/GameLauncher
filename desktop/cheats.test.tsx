import { expect, open, test } from "nsh/test";
import type { Catalog } from "./src/cheats-api";
import type { FakeCheatsConfig } from "./test/fake-cheats";
import {
  catalogOf,
  cheatGame,
  cheatResource,
  cheatVersion,
  idleRunView,
  textEntry,
} from "./test/fake-cheats";

function openCheats(config: FakeCheatsConfig, initialGame?: number, openReferenceError?: string) {
  return open("./test/cheats-harness.tsx", {
    platform: "windows",
    width: 1100,
    height: 780,
    host: {
      params: {
        fakeCheats: config,
        initialGame: initialGame ?? null,
        openReferenceError: openReferenceError ?? null,
      },
    },
  });
}

test("the catalog lists games and orphan resources, filters and focuses on one game", async () => {
  const catalog = catalogOf(
    [
      cheatResource("A", {
        entry_id: "entry-1",
        metadata: { name: "资源甲", author: "Rose", source_url: "https://example.org/a" },
        versions: [cheatVersion("v1", { release: "1.0", entries: [textEntry("give gold", "加钱", "金钱")] })],
      }),
      cheatResource("C", {
        metadata: { name: "未关联表", kind: "ct", author: "李", source_url: "" },
        versions: [cheatVersion("v2", { files: [{ path: "T.CT" }] })],
      }),
    ],
    [cheatGame(1, "甲"), cheatGame(2, "乙")],
  );
  const app = await openCheats({ catalog });
  await app.waitFor("id:cheats-coverage");
  expect(app.texts()).toContain("覆盖 1 / 2 款游戏（50%）· 2 份资源 · 1 份未关联");
  await app.waitFor("id:resource-A");
  expect(app.shows("id:resource-C")).toBe(true);
  expect(app.texts()).toContain("甲 #1 · 1 份资源");
  expect(app.texts()).toContain("乙 #2 · 未收录");
  expect(app.texts()).toContain("未关联 · 1 份资源");

  // Search filters resources and groups.
  await app.type("id:cheats-search", "未关联表");
  await app.waitUntil(() => app.shows("id:resource-C") && !app.shows("id:resource-A"));
  await app.clear("id:cheats-search");
  await app.waitUntil(() => app.shows("id:resource-A"));

  // The unassociated filter (index 5 of `filters`).
  await app.press("id:filter-5");
  await app.waitUntil(() => app.shows("id:resource-C") && !app.shows("id:resource-A"));
  await app.press("id:filter-0");
  await app.waitUntil(() => app.shows("id:resource-A"));

  // Managing one game focuses the page on it; "全部游戏" returns to the whole library.
  await app.press("id:manage-game-1");
  await app.waitUntil(() => app.shows("id:cheats-heading >> text:甲 #1 · 金手指"));
  expect(app.shows("id:resource-C")).toBe(false);
  expect(app.shows("id:resource-A")).toBe(true);
  await app.press("id:cheats-all-games");
  await app.waitUntil(() => app.shows("id:cheats-heading >> text:金手指"));
  expect(app.shows("id:resource-C")).toBe(true);
});

test("version history sets the default and marks compatibility on non-current versions", async () => {
  const catalog = catalogOf(
    [
      cheatResource("A", {
        entry_id: "entry-1",
        metadata: { name: "表", author: "Rose" },
        versions: [
          cheatVersion("v1", { release: "1.0", entries: [textEntry("a")] }),
          cheatVersion("v2", { release: "2.0", entries: [textEntry("b")] }),
        ],
        availability: { v1: "complete", v2: "complete" },
      }),
    ],
    [cheatGame(1, "Alpha")],
  );
  const app = await openCheats({ catalog });
  await app.waitFor("id:resource-A");
  await app.press("id:version-history");
  await app.waitFor("id:version-v1");
  // Without a default the latest version is shown; v1 gets the compatibility actions.
  expect(app.shows("id:version-v2 >> id:mark-verified")).toBe(false);
  await app.press("id:version-v1 >> id:mark-verified");
  await app.waitUntil(() => app.shows("id:version-v1 >> id:clear-compatibility"));

  await app.press("id:version-v1 >> id:default-shared-v1");
  await app.waitUntil(() => app.shows("id:version-v1 >> text:★ 当前默认"));
  expect(app.shows("id:version-v1 >> text:取消共享默认")).toBe(true);
  // v2 is no longer the current version, so it now offers compatibility marks.
  await app.waitUntil(() => app.shows("id:version-v2 >> id:mark-verified"));
  await app.waitUntil(() => app.shows("id:resource-A >> text:/1\\.0 · 1 项功能/"));
});

test("a tool version reviews local trust, confirms and revokes it, checks the run and saves timing", async () => {
  const catalog = catalogOf(
    [
      cheatResource("T", {
        entry_id: "entry-1",
        metadata: { name: "训练器", kind: "ct", author: "Rose", source_url: "https://example.org/t" },
        versions: [cheatVersion("v1", { files: [{ path: "T.CT" }] })],
        timing: { mode: "after_game" },
        availability: { v1: "complete" },
      }),
    ],
    [cheatGame(1, "Alpha")],
  );
  const app = await openCheats({
    catalog,
    trust: {
      author: "Rose",
      author_url: "",
      source_url: "https://example.org/t",
      fingerprint: "0123456789abcdef0123456789abcdef",
      entry: "T.CT",
      files: ["T.CT"],
      trusted: false,
    },
  });
  await app.waitFor("id:resource-T");
  await app.press("id:tool-panel-toggle");
  await app.waitFor("id:review-trust");

  await app.press("id:review-trust");
  await app.waitFor("id:trust-review");
  expect(app.shows("id:trust-review >> text:/作者：Rose/")).toBe(true);
  expect(app.shows("id:trust-review >> text:/内容指纹：0123456789abcdef/")).toBe(true);

  await app.press("id:confirm-trust");
  await app.waitUntil(() => app.shows("id:tool-status >> text:/已确认 · 本机已信任此内容/"));
  expect(app.shows("id:revoke-trust")).toBe(true);
  expect(app.shows("id:confirm-trust")).toBe(false);

  await app.press("id:revoke-trust");
  await app.waitUntil(() =>
    app.shows("id:tool-status >> text:/已撤销本机信任 · 本机尚未信任此内容，请核对后确认/"),
  );
  expect(app.shows("id:confirm-trust")).toBe(true);

  await app.press("id:check-tool");
  await app.waitUntil(() => app.shows("id:tool-status >> text:/可以运行：Trainer\\.exe 打开 T\\.CT · 游戏启动后打开/"));

  expect(app.enabled("id:save-timing")).toBe(false);
  await app.press("id:timing-mode");
  await app.press("text:游戏启动前打开");
  await app.waitUntil(() => app.enabled("id:save-timing"));
  await app.press("id:save-timing");
  await app.waitUntil(() => !app.enabled("id:save-timing"));
});

test("importing previews a file, edits the revision, associates a game and confirms", async () => {
  const preview = {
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
  const app = await openCheats({
    catalog: catalogOf([], [cheatGame(1, "Alpha")]),
    paths: { cheat_file: "C:\\Games\\Tool.CT" },
    previews: { "C:\\Games\\Tool.CT": preview },
  });
  await app.waitFor("id:open-import");
  await app.press("id:open-import");
  await app.waitFor("id:import-panel");
  await app.press("id:import-choose-file");
  await app.waitFor("id:import-preview");
  expect(app.shows("id:import-preview >> text:预览 · 文本秘籍 · Tool.CT")).toBe(true);
  expect(app.shows("id:import-preview >> text:内容指纹 ef1234567890")).toBe(true);
  expect(app.value("id:revision-name")).toBe("旧名字");
  expect(app.texts()).toContain("启动入口：Tool.CT（仅记录，导入时不会运行）");

  // The suggested game (by its title) is offered and chosen.
  await app.press("id:suggest-game-1");
  await app.clear("id:revision-name");
  await app.type("id:revision-name", "新名字");
  await app.press("id:confirm-import");
  await app.waitUntil(() => app.texts().includes("已导入「新名字」，未运行任何文件"));
  // The refreshed catalog shows the imported resource under the chosen game.
  await app.waitUntil(() => app.texts().includes("Alpha #1 · 1 份资源"));
  await app.waitUntil(() => app.texts().includes("新名字"));
  expect(app.shows("id:import-preview")).toBe(false);
});

test("the prompts panel fills fields, previews a prompt and copies it", async () => {
  const app = await openCheats({ catalog: catalogOf([], [cheatGame(1, "Alpha")]) }, 1);
  await app.waitFor("id:open-prompts");
  await app.press("id:open-prompts");
  await app.waitFor("id:prompts-panel");
  await app.waitFor("id:prompt-item-find-game-cheats");
  expect(app.shows("id:prompts-heading >> text:Agent 提示词 · Alpha")).toBe(true);

  await app.press("id:prompt-preview-find-game-cheats");
  await app.waitUntil(() =>
    app.texts().some((text) => text.startsWith("PROMPT:find-game-cheats:1:")),
  );

  await app.clear("id:prompt-field-gameName");
  await app.type("id:prompt-field-gameName", "MyGame");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes('"gameName":"MyGame"')),
  );

  await app.press("id:prompt-copy-find-game-cheats");
  await app.waitUntil(() => (app.clipboard() ?? "").includes("PROMPT:find-game-cheats:1:"));
  expect(app.clipboard()).toContain('"gameName":"MyGame"');
  await app.waitUntil(() => app.shows("id:prompts-notice >> text:已复制，未执行、未导入任何内容"));

  // 「运行…」 opens the run panel for this game, which fills the prompt straight away.
  await app.press("id:prompts-run");
  await app.waitFor("id:run-panel");
  await app.waitUntil(() => app.shows("id:run-command >> text:/agent\\.exe/"));
});

test("authors are added, edited and removed; the trash restores and purges", async () => {
  const day = 24 * 60 * 60 * 1000;
  const catalog: Catalog = {
    games: [cheatGame(1, "Alpha")],
    resources: [
      cheatResource("A", { entry_id: "entry-1", metadata: { name: "资源甲", author: "Rose" } }),
    ],
    authors: [],
    trash: [
      {
        id: "X",
        entry_id: "entry-1",
        metadata: { name: "旧表", kind: "ct", author: "", source_url: "", notes: "", tags: [] },
        deleted_unix_ms: 1_700_000_000_000,
        expires_unix_ms: Date.now() + day,
      },
      {
        id: "Y",
        entry_id: null,
        metadata: { name: "待清除", kind: "link", author: "", source_url: "", notes: "", tags: [] },
        deleted_unix_ms: 1_700_000_000_000,
        expires_unix_ms: Date.now() + day,
      },
    ],
    trash_days: 30,
  };
  const app = await openCheats({ catalog });
  await app.waitFor("id:open-authors");

  await app.press("id:open-authors");
  await app.waitFor("id:authors-panel");
  await app.type("id:author-name", "Rose");
  await app.type("id:author-homepage", "https://rose.example");
  await app.press("id:add-author");
  await app.waitUntil(() => app.shows("id:open-authors >> text:收藏作者（1）"));
  await app.waitFor("id:author-0");
  await app.type("id:author-website", "https://rose.example/site");
  await app.press("id:save-author");
  await app.press("id:remove-author");
  await app.waitUntil(() => app.shows("id:open-authors >> text:收藏作者（0）"));

  await app.press("id:open-trash");
  await app.waitFor("id:trash-panel");
  await app.waitFor("id:trash-X");
  expect(app.shows("id:trash-X >> text:/旧表/")).toBe(true);
  await app.press("id:restore-X");
  await app.waitUntil(() => !app.shows("id:trash-X"));
  await app.waitUntil(() => app.texts().includes("旧表"));

  app.onDialog((dialog) => (dialog.title?.includes("永久删除") ? "永久删除" : null));
  await app.press("id:purge-Y");
  await app.waitUntil(() => !app.shows("id:trash-Y"));
  await app.waitUntil(() => app.texts().includes("回收站是空的。"));
});

test("cheat engine settings detect, choose, return to automatic discovery and export", async () => {
  const app = await openCheats({
    catalog: catalogOf([], [cheatGame(1, "Alpha")]),
    paths: {
      cheat_engine: "C:\\CE\\cheatengine.exe",
      cheat_export: "C:\\Exports",
      cheat_migration: "C:\\Pack",
    },
  });
  await app.waitFor("id:ce-toggle");
  await app.press("id:ce-toggle");
  await app.waitUntil(() => app.shows("id:ce-status >> text:已自动发现"));
  expect(app.shows("id:ce-auto")).toBe(false);

  await app.press("id:ce-choose");
  await app.waitUntil(() => app.shows("id:ce-status >> text:使用本机手动选择的路径"));
  expect(app.texts()).toContain("本机选择：C:\\CE\\cheatengine.exe");
  await app.waitFor("id:ce-auto");
  await app.press("id:ce-auto");
  await app.waitUntil(() => app.shows("id:ce-status >> text:已自动发现"));

  await app.press("id:export-cheats");
  await app.waitUntil(() =>
    app.texts().some((text) => text.includes("已导出 2 份资源、3 个版本、4 个原件和 README 到 C:\\Exports\\金手指导出 · library")),
  );
});

test("importing a migration package previews the summary, confirms and imports", async () => {
  const app = await openCheats({
    catalog: catalogOf([]),
    paths: { cheat_migration: "C:\\Pack" },
  });
  await app.waitFor("id:import-migration");
  app.onDialog((dialog) => (dialog.title === "导入迁移包" ? "导入" : null));
  await app.press("id:import-migration");
  await app.waitUntil(() =>
    app.texts().some((text) =>
      text.includes("全库迁移包：新增 1 份资源") && text.includes("本机信任不随迁移，使用前请重新确认。"),
    ),
  );
  // The dialog's check ran before confirm; the done notice carries no "将".
});

test("notes are edited in the version history and deleting moves a resource to the trash", async () => {
  const catalog = catalogOf(
    [
      cheatResource("A", {
        entry_id: "entry-1",
        metadata: { name: "表", author: "Rose" },
        versions: [
          cheatVersion("v1", {
            release: "1.0",
            instructions: "旧说明",
            features: [
              { original: "Infinite HP", zh: "无限生命", hotkey: "F1", note: "", source: "" },
            ],
          }),
        ],
      }),
    ],
    [cheatGame(1, "Alpha")],
  );
  const app = await openCheats({ catalog });
  await app.waitFor("id:resource-A");
  await app.press("id:version-history");
  await app.waitFor("id:version-v1");
  expect(app.shows("id:version-v1 >> text:/旧说明/")).toBe(true);
  await app.press("id:notes-toggle-v1");
  await app.waitFor("id:notes-instructions");
  await app.clear("id:notes-instructions");
  await app.type("id:notes-instructions", "新说明");
  await app.clear("id:notes-hotkey-0");
  await app.type("id:notes-hotkey-0", "F2");
  await app.press("id:save-notes");
  await app.waitUntil(() => app.texts().some((text) => text.includes("新说明")));
  expect(app.shows("id:version-v1 >> text:/F2 · Infinite HP · 无限生命/")).toBe(true);

  app.onDialog((dialog) => (dialog.title?.includes("移到回收站") ? "删除资源" : null));
  await app.press("id:resource-edit-toggle");
  await app.waitFor("id:delete-resource");
  await app.press("id:delete-resource");
  await app.waitUntil(() => !app.shows("id:resource-A"));
  await app.waitUntil(() => app.shows("id:open-trash >> text:回收站（1）"));
});

test("a new text cheat is created from the text editor", async () => {
  const app = await openCheats({ catalog: catalogOf([], [cheatGame(1, "Alpha")]) }, 1);
  await app.waitFor("id:open-text");
  await app.press("id:open-text");
  await app.waitFor("id:text-cheat-form");
  expect(app.value("id:text-cheat-name")).toBe("Alpha 秘籍");
  expect(app.enabled("id:save-text-cheat")).toBe(false);
  await app.type("id:entry-0-name", "加钱");
  await app.type("id:entry-0-content", "give gold 1000");
  await app.waitUntil(() => app.enabled("id:save-text-cheat"));
  await app.press("id:save-text-cheat");
  await app.waitUntil(() => app.texts().includes("Alpha #1 · 1 份资源"));
  await app.waitUntil(() => app.texts().includes("Alpha 秘籍"));
  expect(app.shows("id:text-cheat-form")).toBe(false);
});

test("the cheats page opens the reference window for the focused game", async () => {
  const app = await openCheats({ catalog: catalogOf([], [cheatGame(1, "Alpha")]) }, 1);
  await app.waitFor("id:open-reference");
  expect(app.texts()).toContain("速查");
  await app.press("id:open-reference");
  await app.waitUntil(() => app.shows("id:opened-reference >> text:1"));

  // A failed open is reported on the page's error line.
  const failing = await openCheats(
    { catalog: catalogOf([], [cheatGame(1, "Alpha")]) },
    1,
    "窗口无法显示",
  );
  await failing.waitFor("id:open-reference");
  await failing.press("id:open-reference");
  await failing.waitUntil(() =>
    failing.texts().some((text) => text.includes("无法打开金手指速查 · 窗口无法显示")),
  );
});

test("the agent command template is saved and a detected suggestion can be filled in", async () => {
  const app = await openCheats({
    catalog: catalogOf([], [cheatGame(1, "Alpha")]),
    agentSuggestions: [
      { agent: "codex", path: "C:\\Tools\\codex.exe", command: '"C:\\Tools\\codex.exe" exec -' },
    ],
  });
  await app.waitFor("id:agent-settings-toggle");
  expect(app.shows("id:agent-settings-toggle >> text:/示例，未验证/")).toBe(true);
  await app.press("id:agent-settings-toggle");
  await app.waitFor("id:agent-settings");
  expect(app.value("id:agent-command")).toBe("codex exec --skip-git-repo-check -");
  expect(app.shows("id:agent-example-note")).toBe(true);
  expect(app.enabled("id:agent-save")).toBe(false);

  await app.press("id:agent-detect");
  await app.waitFor("id:agent-found");
  expect(app.shows("id:agent-found >> text:/codex · C:\\\\Tools\\\\codex\\.exe/")).toBe(true);
  await app.press("id:agent-fill-0");
  expect(app.value("id:agent-command")).toBe('"C:\\Tools\\codex.exe" exec -');
  await app.waitUntil(() => app.enabled("id:agent-save"));
  await app.press("id:agent-save");
  await app.waitUntil(() => app.shows("id:agent-settings-status >> text:已保存，仅本机生效"));
  await app.waitUntil(() => app.shows("id:agent-settings-toggle >> text:/已保存/"));
  expect(app.shows("id:agent-saved-note")).toBe(true);
  expect(app.shows("id:agent-example-note")).toBe(false);
});

test("the run panel prepares, runs, cancels, copies the summary and discards it", async () => {
  const app = await openCheats({ catalog: catalogOf([], [cheatGame(1, "Alpha")]) }, 1);
  await app.waitFor("id:open-run");
  await app.press("id:open-run");
  await app.waitFor("id:run-panel");
  // Opening the panel fills the prompt for this game without starting anything.
  await app.waitUntil(() => app.shows("id:run-command >> text:/agent\.exe/"));
  expect(app.shows("id:run-heading >> text:代跑 · Alpha · 待运行")).toBe(true);
  expect(app.enabled("id:run-prepare")).toBe(false);
  expect(app.enabled("id:run-start")).toBe(true);
  expect(app.enabled("id:run-cancel")).toBe(true);
  expect(app.enabled("id:run-copy")).toBe(true);
  expect(app.enabled("id:run-import")).toBe(false);
  expect(app.enabled("id:run-open")).toBe(true);
  await app.press("id:run-open");

  await app.press("id:run-start");
  await app.waitUntil(() => app.shows("id:run-heading >> text:代跑 · Alpha · 运行中"));
  expect(app.shows("id:run-log >> text:/日志末尾（运行中）/")).toBe(true);
  expect(app.shows("id:run-log-tail >> text:/agent started/")).toBe(true);

  await app.press("id:run-cancel");
  await app.waitUntil(() => app.shows("id:run-heading >> text:代跑 · Alpha · 已取消"));
  expect(app.shows("id:run-result-line >> text:已取消 · 1.2 秒")).toBe(true);
  expect(app.enabled("id:run-start")).toBe(false);
  expect(app.enabled("id:run-discard")).toBe(true);

  await app.press("id:run-copy");
  await app.waitUntil(() => app.shows("id:run-status >> text:已复制摘要，未导入、未执行任何内容"));
  expect(app.clipboard()).toContain("代跑摘要 · 游戏 #1");
  expect(app.clipboard()).toContain("状态：已取消");

  await app.press("id:run-discard");
  await app.waitUntil(() => app.shows("id:run-empty"));
  expect(app.enabled("id:run-prepare")).toBe(true);

  // Leaving the game and coming back fills the prompt again, as opening it for the first time did.
  await app.press("id:run-close");
  await app.press("id:cheats-all-games");
  await app.waitFor("id:manage-game-1");
  await app.press("id:manage-game-1");
  await app.waitFor("id:open-run");
  await app.press("id:open-run");
  await app.waitUntil(() => app.shows("id:run-command >> text:/agent\.exe/"));
  expect(app.shows("id:run-heading >> text:代跑 · Alpha · 待运行")).toBe(true);
});

test("a running Agent greys out only its own game's import entry", async () => {
  const app = await openCheats(
    {
      catalog: catalogOf([], [cheatGame(1, "Alpha"), cheatGame(2, "Beta")]),
      agentView: idleRunView({
        phase: "running",
        game: 1,
        command: '"agent.exe"',
        logTail: ["working"],
        hint: "运行中，可随时取消",
      }),
    },
    1,
  );
  await app.waitFor("id:open-import");
  expect(app.enabled("id:open-import")).toBe(false);

  // Another game's import entry stays usable.
  await app.press("id:cheats-all-games");
  await app.waitFor("id:manage-game-2");
  await app.press("id:manage-game-2");
  await app.waitUntil(() => app.shows("id:cheats-heading >> text:Beta #2 · 金手指"));
  expect(app.enabled("id:open-import")).toBe(true);

  // Once the run ends, the running game's import entry is usable again.
  await app.press("id:cheats-all-games");
  await app.waitFor("id:manage-game-1");
  await app.press("id:manage-game-1");
  await app.waitFor("id:open-run");
  await app.press("id:open-run");
  await app.waitFor("id:run-panel");
  await app.press("id:run-cancel");
  await app.waitUntil(() => app.enabled("id:open-import"));
});

test("a validated package from a finished run is brought into the import preview", async () => {
  const manifest = "C:\\runs\\1\\manifest.json";
  const app = await openCheats(
    {
      catalog: catalogOf([], [cheatGame(1, "Alpha")]),
      agentView: idleRunView({
        phase: "finished",
        game: 1,
        status: "succeeded",
        exitCode: 0,
        durationMs: 2300,
        command: '"agent.exe" --prompt "C:\\runs\\prompt.md"',
        promptPath: "C:\\runs\\prompt.md",
        runDir: "C:\\runs\\1",
        logPath: "C:\\runs\\1\\agent.log",
        manifestPath: manifest,
        validation: { schemaVersion: 1, items: [], errors: [] },
        canImport: true,
        hint: "校验通过，可带入导入预览",
        logTail: ["done"],
      }),
      previews: {
        [manifest]: {
          status: "ready",
          fingerprint: "abcdef1234567890abcdef1234567890",
          kind: "text",
          entry: "Tool.CT",
          files: [["Tool.CT", 2048]],
          readme: null,
          features: 0,
          revision: {
            name: "Agent 资源",
            author: "",
            author_url: "",
            source_url: "",
            notes: "",
            tags: [],
            release: "1.0",
            game_name: "Alpha",
            game_version: "",
            channel: "",
            instructions: "",
            entries: [],
          },
          game: null,
          resource: null,
          duplicates: [],
        },
      },
    },
    1,
  );
  await app.waitFor("id:open-run");
  await app.press("id:open-run");
  await app.waitFor("id:run-panel");
  expect(app.shows("id:run-heading >> text:代跑 · Alpha · 运行成功，校验通过")).toBe(true);
  expect(app.shows("id:run-result-line >> text:运行成功，校验通过 · 返回码 0 · 2.3 秒")).toBe(true);
  expect(app.shows("id:run-validation >> text:校验：通过，可带入导入预览")).toBe(true);
  expect(app.shows("id:run-log-tail >> text:done")).toBe(true);

  await app.press("id:run-import");
  await app.waitFor("id:import-panel");
  await app.waitFor("id:import-preview");
  expect(app.shows("id:import-preview >> text:/预览 · 文本秘籍 · manifest\\.json/")).toBe(true);
  expect(app.shows("id:import-preview >> text:/启动入口：Tool\\.CT/")).toBe(true);
  expect(app.shows("id:run-panel")).toBe(false);
});

test("the enable cheats checkbox only appears in the single-game view and toggles the preference", async () => {
  const app = await openCheats({
    catalog: catalogOf([], [cheatGame(1, "Alpha")]),
    cheatPlans: {
      "1": {
        always: false,
        tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
    },
  });
  await app.waitFor("id:cheats-coverage");
  expect(app.shows("id:cheat-enable-toggle")).toBe(false);

  await app.press("id:manage-game-1");
  await app.waitFor("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled !== true);
  expect(app.accessibility("id:cheat-enable-toggle")?.checked).toBe("false");
  expect(app.shows("id:cheat-enable-status >> text:/默认表/")).toBe(true);

  await app.press("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.checked === "true");
  expect(
    app.shows("id:cheat-enable-status >> text:/启动游戏时自动拉起 · 默认表（仅本机）/"),
  ).toBe(true);

  await app.press("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.checked === "false");

  await app.press("id:cheats-all-games");
  await app.waitUntil(() => !app.shows("id:cheat-enable-toggle"));
});

test("enabling cheats without a default tool explains why and refreshes when a default is chosen", async () => {
  const catalog = catalogOf(
    [
      cheatResource("T", {
        entry_id: "entry-1",
        metadata: { name: "训练器", kind: "ct", author: "Rose" },
        versions: [cheatVersion("v1", { release: "1.0", files: [{ path: "T.CT" }] })],
        availability: { v1: "complete" },
      }),
    ],
    [cheatGame(1, "Alpha")],
  );
  const app = await openCheats(
    {
      catalog,
      cheatPlans: {
        "1": {
          always: false,
          tool: null,
          reason: "尚未设置默认金手指，请在管理中为此游戏选择默认版本",
        },
      },
    },
    1,
  );
  await app.waitFor("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled !== true);
  await app.press("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.checked === "true");
  expect(app.shows("id:cheat-enable-status >> text:/已启用，但尚未设置默认金手指/")).toBe(true);

  await app.press("id:version-history");
  await app.waitFor("id:version-v1");
  await app.press("id:version-v1 >> id:default-shared-v1");
  await app.waitUntil(() =>
    app.shows("id:cheat-enable-status >> text:/启动游戏时自动拉起 · 训练器（仅本机）/"),
  );
});

test("an archived game disables the enable cheats checkbox and prioritizes the archived label", async () => {
  const app = await openCheats(
    {
      catalog: catalogOf([], [cheatGame(1, "Alpha", { archived: true })]),
      cheatPlans: {
        "1": {
          always: true,
          tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
          reason: null,
        },
      },
    },
    1,
  );
  await app.waitFor("id:cheat-enable-toggle");
  await app.waitUntil(() => app.shows("id:cheat-enable-status >> text:游戏已归档"));
  expect(app.accessibility("id:cheat-enable-toggle")?.disabled).toBe(true);
  expect(app.shows("id:cheat-enable-status >> text:/启动游戏时自动拉起/")).toBe(false);
});

test("cheat plan load failure disables the checkbox and save failure keeps it unchecked", async () => {
  const loadFailed = await openCheats(
    {
      catalog: catalogOf([], [cheatGame(1, "Alpha")]),
      cheatPlanError: "数据库损坏",
    },
    1,
  );
  await loadFailed.waitFor("id:cheat-enable-toggle");
  await loadFailed.waitUntil(() =>
    loadFailed.shows("id:cheat-enable-status >> text:/无法读取本机启动偏好 · 数据库损坏/"),
  );
  expect(loadFailed.accessibility("id:cheat-enable-toggle")?.disabled).toBe(true);
  loadFailed.dispose();

  const saveFailed = await openCheats(
    {
      catalog: catalogOf([], [cheatGame(1, "Alpha")]),
      cheatPlans: {
        "1": { always: false, tool: null, reason: null },
      },
      cheatPreferenceError: "请先配置本机安装",
    },
    1,
  );
  await saveFailed.waitFor("id:cheat-enable-toggle");
  await saveFailed.waitUntil(() => saveFailed.accessibility("id:cheat-enable-toggle")?.disabled !== true);
  expect(saveFailed.accessibility("id:cheat-enable-toggle")?.checked).toBe("false");
  await saveFailed.press("id:cheat-enable-toggle");
  await saveFailed.waitUntil(() =>
    saveFailed.shows("id:cheats-error >> text:/无法保存启动偏好 · 请先配置本机安装/"),
  );
  expect(saveFailed.accessibility("id:cheat-enable-toggle")?.checked).toBe("false");
});

test("a delayed cheat plan from a previous game is discarded after switching games", async () => {
  const app = await openCheats({
    catalog: catalogOf([], [cheatGame(1, "Alpha"), cheatGame(2, "Beta")]),
    cheatPlanDelayedGames: [1],
    cheatPlans: {
      "1": {
        always: true,
        tool: { resource: "r1", version: "v1", name: "旧表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
      "2": {
        always: false,
        tool: { resource: "r2", version: "v2", name: "新表", kind: "ct", timing: { mode: "after_game" } },
        reason: null,
      },
    },
  });
  await app.waitFor("id:manage-game-1");
  await app.press("id:manage-game-1");
  await app.waitUntil(() => app.shows("id:cheat-enable-status >> text:正在读取本机启动偏好…"));
  await app.waitUntil(() => app.shows("id:cheat-plan-calls >> text:1"));

  await app.press("id:cheats-all-games");
  await app.waitFor("id:manage-game-2");
  await app.press("id:manage-game-2");
  await app.waitFor("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled !== true);
  expect(app.accessibility("id:cheat-enable-toggle")?.checked).toBe("false");
  expect(app.shows("id:cheat-enable-status >> text:/新表/")).toBe(true);
  expect(app.shows("id:cheat-plan-calls >> text:2")).toBe(true);

  await app.press("id:release-cheat-plan");
  await new Promise((resolve) => setTimeout(resolve, 30));
  expect(app.accessibility("id:cheat-enable-toggle")?.checked).toBe("false");
  expect(app.shows("id:cheat-enable-status >> text:/新表/")).toBe(true);
  expect(app.shows("id:cheat-enable-status >> text:/旧表/")).toBe(false);
});

test("an import refresh during an in-flight preference save queues a follow-up plan reload without dropping the save", async () => {
  const app = await openCheats(
    {
      catalog: catalogOf([], [cheatGame(1, "Alpha")]),
      cheatPreferenceDelayed: true,
      cheatPlans: {
        "1": {
          always: false,
          tool: { resource: "r1", version: "v1", name: "默认表", kind: "ct", timing: { mode: "after_game" } },
          reason: null,
        },
      },
      paths: { cheat_file: "C:\\Games\\Tool.CT" },
      previews: {
        "C:\\Games\\Tool.CT": {
          status: "ready",
          fingerprint: "abcdef1234567890abcdef1234567890",
          kind: "text",
          entry: "Tool.CT",
          files: [["Tool.CT", 2048]],
          readme: null,
          features: 0,
          revision: {
            name: "导入工具",
            author: "",
            author_url: "",
            source_url: "",
            notes: "",
            tags: [],
            release: "1.0",
            game_name: "Alpha",
            game_version: "",
            channel: "",
            instructions: "",
            entries: [],
          },
          game: null,
          resource: null,
          duplicates: [],
        },
      },
    },
    1,
  );
  await app.waitFor("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled !== true);
  await app.waitUntil(() => app.shows("id:cheat-plan-calls >> text:1"));

  await app.press("id:cheat-enable-toggle");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled === true);

  await app.press("id:open-import");
  await app.waitFor("id:import-choose-file");
  await app.press("id:import-choose-file");
  await app.waitFor("id:import-preview");
  await app.press("id:confirm-import");
  await app.waitUntil(() => app.texts().some((text) => text.includes("已导入")));
  expect(app.shows("id:cheat-plan-calls >> text:1")).toBe(true);

  await app.press("id:release-cheat-preference");
  await app.waitUntil(() => app.shows("id:cheat-plan-calls >> text:2"));
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.checked === "true");
  await app.waitUntil(() => app.accessibility("id:cheat-enable-toggle")?.disabled !== true);
});
