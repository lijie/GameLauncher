import { expect, open, test } from "nsh/test";
import type { Sheet } from "./src/reference";
import type { FakeReferenceConfig } from "./test/fake-reference";

function openReference(config: FakeReferenceConfig) {
  return open("./test/reference-harness.tsx", {
    platform: "windows",
    width: 900,
    height: 600,
    host: { params: { fakeReference: config } },
  });
}

const sheetOf = (game: number, title: string, resources: Sheet["resources"] = []): Sheet => ({
  game,
  title,
  resources,
});

type Resource = Sheet["resources"][number];

function resource(id: string, overrides: Partial<Resource> = {}): Resource {
  return {
    id,
    name: id,
    kind: "text",
    author: "",
    source_url: "",
    source_status: "unknown",
    notes: "",
    default: false,
    version: {
      id: id + "-v1",
      release: "",
      game_version: "",
      instructions: "",
      features: [],
      entries: [],
    },
    ...overrides,
  };
}

const hasText = (app: { texts: () => string[] }, needle: string): boolean =>
  app.texts().some((text) => text.includes(needle));

const opacityPercent = (app: {
  viewStyle: (selector: string) => { opacity?: number } | null;
}): number => Math.round((app.viewStyle("id:reference-window")?.opacity ?? 0) * 100);

const games = [
  { id: 1, title: "Alpha" },
  { id: 2, title: "Beta" },
];

test("the reference window opens on its own with the followed game's sheet and switches games", async () => {
  const app = await openReference({
    games,
    sheets: {
      "1": sheetOf(1, "Alpha", [
        resource("mine", {
          name: "我的秘籍",
          default: true,
          version: {
            id: "v1",
            release: "1.0",
            game_version: "1.2",
            instructions: "先开控制台",
            features: [
              { original: "Infinite HP", zh: "无限生命", hotkey: "F5", note: "按一下", source: "手册" },
            ],
            entries: [{ category: "金钱", name: "加钱", content: "give 100", usage: "控制台" }],
          },
        }),
      ]),
      "2": sheetOf(2, "Beta"),
    },
  });
  await app.waitFor("id:main-open-1");
  expect(app.windowIds()).toEqual(["main"]);

  await app.press("id:main-open-1");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => app.window("reference").state()?.visible === true);
  expect(app.windowIds()).toContain("reference");
  expect(app.window("reference").state()?.focused).toBe(true);
  // Its own window at the declared starting size (restoreBounds keeps later moves and sizes).
  expect(app.window("reference").state()?.bounds.size.width).toBe(420);
  expect(app.window("reference").state()?.bounds.size.height).toBe(640);

  await app.waitFor("id:reference-resource-mine");
  expect(app.texts()).toContain("我的秘籍");
  expect(app.texts()).toContain("· 默认");
  expect(app.texts()).toContain("文本秘籍 · 1.0 · 适用 1.2");
  expect(app.texts()).toContain("先开控制台");
  expect(app.texts()).toContain("无限生命");
  expect(app.texts()).toContain("F5");
  expect(app.texts()).toContain("按一下");
  expect(app.texts()).toContain("出处：手册");
  expect(app.texts()).toContain("加钱");
  expect(app.texts()).toContain("give 100");
  expect(app.texts()).toContain("使用方式：控制台");
  expect(app.texts()).toContain("普通置顶窗口，不注入游戏。切换键 Ctrl+Alt+F1");

  // Switching games in the window remembers the pick and shows that game's cheats.
  await app.press("id:reference-game");
  await app.press("text:Beta");
  await app.waitUntil(() => app.shows("id:reference-no-resources"));
  expect(app.texts()).toContain("这款游戏还没有关联金手指。可在启动器的「金手指」页添加。");
  await app.waitUntil(() => hasText(app, '"game":2'));
  expect(app.shows("id:reference-resource-mine")).toBe(false);

  // Choosing the placeholder clears the game.
  await app.press("id:reference-game");
  await app.press("text:选择游戏");
  await app.waitUntil(() => app.shows("id:reference-empty"));
  expect(app.texts()).toContain("选择一款游戏查看它的金手指。");
  await app.waitUntil(() => hasText(app, '"game":null'));
});

test("the reference window pins and sets its opacity, remembering both", async () => {
  const app = await openReference({
    games,
    sheets: { "1": sheetOf(1, "Alpha") },
  });
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-window");
  expect(opacityPercent(app)).toBe(92);

  // Pinning toggles the saved layout (which drives the window's floating level).
  await app.press("id:reference-pin");
  await app.waitUntil(() => hasText(app, '"on_top":false'));
  await app.press("id:reference-pin");
  await app.waitUntil(() => hasText(app, '"on_top":true'));

  // Settings: the slider picks the opacity and saving applies it to the view.
  await app.press("id:reference-settings");
  await app.waitFor("id:reference-settings-panel");
  expect(app.shows("id:reference-opacity-value >> text:92%")).toBe(true);
  const frame = app.layout("id:reference-opacity");
  expect(frame).not.toBeNull();
  // The slider is 160 points wide over 30–100: dragging the thumb 62 points left is 27%.
  expect(frame?.width).toBe(160);
  await app.drag("label:透明度", { x: -62, y: 0 });
  await app.waitUntil(() => app.shows("id:reference-opacity-value >> text:65%"));
  // Sliding previews the opacity on the window before it is saved.
  await app.waitUntil(() => opacityPercent(app) === 65);
  // Cancelling reverts the preview to the saved opacity.
  await app.press("id:settings-cancel");
  await app.waitUntil(() => !app.shows("id:reference-settings-panel"));
  expect(opacityPercent(app)).toBe(92);

  await app.press("id:reference-settings");
  await app.waitFor("id:reference-settings-panel");
  await app.drag("label:透明度", { x: -62, y: 0 });
  await app.waitUntil(() => opacityPercent(app) === 65);
  await app.press("id:settings-save");
  await app.waitUntil(() => !app.shows("id:reference-settings-panel"));
  await app.waitUntil(() => hasText(app, "configure:0.65:true:Ctrl+Alt+F1"));
  expect(opacityPercent(app)).toBe(65);
});

test("the global toggle shows the window without focus and the launcher focuses it", async () => {
  const app = await openReference({
    games,
    sheets: { "1": sheetOf(1, "Alpha") },
  });
  await app.waitUntil(() => app.shows("id:main-registered >> text:ctrl+alt+f1"));

  // The toggle key shows the window without taking the focus from the game.
  await app.press("id:main-shortcut-press");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => app.window("reference").state()?.visible === true);
  expect(app.window("reference").state()?.focused).toBe(false);

  // Toggling again hides it.
  await app.press("id:main-shortcut-press");
  await app.waitUntil(() => app.window("reference").state() === null);
  expect(app.windowIds()).toEqual(["main"]);

  // Opened from the launcher, it takes the focus.
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => app.window("reference").state()?.focused === true);

  // A launcher open while the toggle has it open unfocused brings it to the front.
  await app.press("id:reference-hide");
  await app.waitUntil(() => app.window("reference").state() === null);
  await app.press("id:main-shortcut-press");
  await app.waitFor("id:reference-window");
  expect(app.window("reference").state()?.focused).toBe(false);
  await app.press("id:main-open-1");
  await app.waitUntil(() => app.window("reference").state()?.focused === true);

  // The shadowed launcher opens it for the game it names.
  await app.press("id:reference-hide");
  await app.waitUntil(() => app.window("reference").state() === null);
  await app.press("id:main-open-2");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => hasText(app, '"game":2'));
});

test("a taken toggle key is reported and the settings change the registered key", async () => {
  const taken = await openReference({ games, sheets: { "1": sheetOf(1, "Alpha") }, shortcutsTaken: true });
  await taken.waitUntil(() =>
    taken.shows("id:main-toggle-key-error >> text:Ctrl+Alt+F1 已被其他程序占用，请换一个"),
  );
  await taken.press("id:main-open-1");
  await taken.waitFor("id:reference-toggle-key-error");
  expect(taken.texts()).toContain(
    "切换键未生效：Ctrl+Alt+F1 已被其他程序占用，请换一个。请在「设置」中换一个。",
  );

  // A key the system also refuses shows the error and keeps the settings panel open.
  await taken.press("id:reference-settings");
  await taken.waitFor("id:reference-settings-panel");
  await taken.press("id:shortcut-ctrl");
  await taken.press("id:shortcut-alt");
  await taken.press("id:shortcut-key");
  await taken.press("text:F2");
  await taken.press("id:settings-save");
  await taken.waitFor("id:settings-error");
  expect(taken.texts()).toContain("F2 已被其他程序占用，请换一个");
  expect(taken.shows("id:reference-settings-panel")).toBe(true);

  const app = await openReference({ games, sheets: { "1": sheetOf(1, "Alpha") } });
  await app.waitUntil(() => app.shows("id:main-registered >> text:ctrl+alt+f1"));
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-window");

  // Changing the key registers the new one and gives the old one back.
  await app.press("id:reference-settings");
  await app.waitFor("id:reference-settings-panel");
  await app.press("id:shortcut-ctrl");
  await app.press("id:shortcut-alt");
  await app.press("id:shortcut-key");
  await app.press("text:F2");
  await app.press("id:settings-save");
  await app.waitUntil(() => app.shows("id:main-registered >> text:f2"));
  expect(app.shows("id:reference-settings-panel")).toBe(false);
  expect(hasText(app, '"key":113')).toBe(true);
  expect(app.shows("id:reference-toggle-key-error")).toBe(false);

  // A valid key is registered while the old one is still held.
  await app.press("id:reference-settings");
  await app.waitFor("id:reference-settings-panel");
  await app.press("id:shortcut-ctrl");
  await app.press("id:shortcut-key");
  await app.press("text:F3");
  await app.press("id:settings-save");
  await app.waitUntil(() => app.shows("id:main-registered >> text:ctrl+f3"));
  expect(app.shows("id:main-registered >> text:f2")).toBe(false);

  // Turning the toggle off gives the key back and saves no shortcut.
  await app.press("id:reference-settings");
  await app.waitFor("id:reference-settings-panel");
  await app.press("id:shortcut-enabled");
  await app.press("id:settings-save");
  await app.waitUntil(() => hasText(app, '"shortcut":null'));
  expect(app.shows("id:main-registered >> text:ctrl+f3")).toBe(false);
  expect(app.texts()).toContain("普通置顶窗口，不注入游戏。切换键 未启用");
});

test("a toggle key clashing with the screenshot key is refused", async () => {
  const app = await openReference({
    games,
    sheets: { "1": sheetOf(1, "Alpha") },
    screenshotShortcut: { key: 113, ctrl: true, alt: true, shift: false },
  });
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-window");
  await app.press("id:reference-settings");
  await app.waitFor("id:reference-settings-panel");
  await app.press("id:shortcut-key");
  await app.press("text:F2");
  await app.press("id:settings-save");
  await app.waitFor("id:settings-error");
  expect(app.texts()).toContain("Ctrl+Alt+F2 已是截图快捷键，请换一个");
  await app.waitUntil(() => app.shows("id:main-registered >> text:ctrl+alt+f1"));
});

test("the sheet marks hotkeys clashing with the toggle key and copies text cheats", async () => {
  const app = await openReference({
    games: [{ id: 1, title: "Alpha" }],
    sheets: {
      "1": sheetOf(1, "Alpha", [
        resource("mine", {
          name: "秘籍",
          version: {
            id: "v1",
            release: "1.0",
            game_version: "",
            instructions: "",
            features: [
              { original: "Gold", zh: "金币", hotkey: "Ctrl+Alt+F1", note: "", source: "" },
              { original: "HP", zh: "血量", hotkey: "F5", note: "", source: "" },
            ],
            entries: [{ category: "", name: "加钱", content: "give 100", usage: "" }],
          },
        }),
      ]),
    },
  });
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-resource-mine");
  await app.waitUntil(() => app.shows("id:reference-clashes"));
  expect(app.texts()).toContain(
    "切换键 Ctrl+Alt+F1 与 1 项金手指快捷键相同，按下时只会切换速查窗口，游戏收不到这次按键。",
  );
  expect(app.shows("label:Ctrl+Alt+F1（与速查窗口切换键相同）")).toBe(true);
  expect(app.shows("label:F5")).toBe(true);

  await app.press("id:reference-entry-mine-0-copy");
  await app.waitUntil(() => app.clipboard() === "give 100");
  expect(app.shows("id:reference-notice >> text:已复制")).toBe(true);
});

test("the window warns about exclusive fullscreen and a sheet that cannot load", async () => {
  const app = await openReference({
    games,
    sheets: { "1": sheetOf(1, "Alpha") },
    sheetErrors: { "3": "金手指库不可读" },
    fullscreen: true,
  });
  await app.press("id:main-shortcut-press");
  await app.waitFor("id:reference-fullscreen");
  expect(app.texts()).toContain(
    "当前游戏以独占全屏运行，速查窗口无法显示在游戏画面上方。请在游戏设置中改用窗口化或无边框窗口模式，或按 Alt+Tab 切换查看。",
  );
  await app.waitFor("id:reference-empty");

  // Opening from the launcher clears the fullscreen warning.
  await app.press("id:main-open-1");
  await app.waitUntil(() => !app.shows("id:reference-fullscreen"));

  // A sheet that cannot load shows the error instead of loading forever.
  await app.press("id:main-open-3");
  await app.waitFor("id:reference-error");
  expect(app.texts()).toContain("无法读取金手指 · 金手指库不可读");
  expect(app.shows("id:reference-loading")).toBe(false);
});

test("following a game from the launcher updates an open reference window", async () => {
  const app = await openReference({
    games,
    sheets: {
      "1": sheetOf(1, "Alpha", [resource("alpha-cheat", { name: "甲秘籍" })]),
      "2": sheetOf(2, "Beta", [resource("beta-cheat", { name: "乙秘籍" })]),
    },
  });
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-resource-alpha-cheat");
  // A launch in the main window follows the launched game.
  await app.press("id:main-follow-2");
  await app.waitFor("id:reference-resource-beta-cheat");
  expect(app.shows("id:reference-resource-alpha-cheat")).toBe(false);
  expect(app.texts()).toContain("乙秘籍");
  await app.waitUntil(() => hasText(app, '"game":2'));
});

test("a slow saved state cannot overwrite a game opened before it arrives", async () => {
  const app = await openReference({
    stateDelayed: true,
    layout: { game: 2 },
    games,
    sheets: {
      "1": sheetOf(1, "Alpha", [resource("alpha-cheat", { name: "甲秘籍" })]),
      "2": sheetOf(2, "Beta", [resource("beta-cheat", { name: "乙秘籍" })]),
    },
  });
  await app.waitFor("id:main-open-1");
  // The launcher opens game 1 while the saved state (game 2) is still on its way.
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-resource-alpha-cheat");
  await app.press("id:main-release-state");
  await app.waitUntil(() => app.shows("id:main-registered >> text:ctrl+alt+f1"));
  await app.wait(50);
  expect(app.shows("id:reference-resource-beta-cheat")).toBe(false);
  expect(app.texts()).toContain("甲秘籍");
  await app.waitUntil(() => hasText(app, '"game":1'));
});

test("reference window renders solid without any shader backdrop when qingyaosuyue is active", async () => {
  const app = await open("./test/reference-harness.tsx", {
    platform: "windows",
    width: 900,
    height: 600,
    storage: { "game-launcher-theme": "qingyaosuyue" },
    host: { params: { fakeReference: { games, sheets: { "1": sheetOf(1, "Alpha") } } } },
  });
  await app.press("id:main-open-1");
  await app.waitFor("id:reference-window");
  await app.waitUntil(() => app.window("reference").state()?.visible === true);
  expect(opacityPercent(app)).toBe(92);
  expect(app.shows("id:skin-backdrop-shader")).toBe(false);
});
