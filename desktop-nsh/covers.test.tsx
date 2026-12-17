import { expect, open, test } from "nsh/test";
import type { FakeCoversConfig } from "./test/fake-covers";
import type { FakeLibraryConfig } from "./test/fake-library";

function openLibrary(library: FakeLibraryConfig, covers: FakeCoversConfig = {}) {
  return open("./test/library-harness.tsx", {
    platform: "windows",
    width: 1100,
    height: 780,
    host: { params: { fakeLibrary: library, fakeCovers: covers } },
  });
}

const hasText = (app: { texts: () => string[] }, needle: string): boolean =>
  app.texts().some((text) => text.includes(needle));

const grid = (id: number) => ({
  id,
  url: "https://cdn2.steamgriddb.com/grid/" + id + ".png",
  thumb: "https://cdn2.steamgriddb.com/thumb/" + id + ".png",
  width: 600,
  height: 900,
  score: 10,
});

async function openAddForm(app: Awaited<ReturnType<typeof openLibrary>>) {
  await app.waitFor("id:add-game");
  await app.press("id:add-game");
  await app.waitFor("id:entry-picker");
  await app.press("id:entry-create");
  await app.waitFor("id:game-dialog");
}

test("adding a game auto-searches an exact title and saves the recommended cover", async () => {
  const app = await openLibrary(
    { paths: { executable: "C:\\Games\\Hades\\hades.exe" } },
    {
      configured: true,
      matches: { Hades: [{ id: 7, name: "Hades", release_date: 1600214400 }] },
      grids: { "7": [grid(11), grid(12)] },
    },
  );
  await openAddForm(app);
  expect(app.shows("id:find-online-cover >> text:在线找封面")).toBe(true);

  await app.type("id:game-title", "Hades\n");
  await app.waitUntil(() => hasText(app, "coverGrids:7"));
  await app.waitUntil(() => app.shows("id:find-online-cover >> text:更多封面"));

  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\Hades\\hades.exe");
  await app.press("id:save-game");

  await app.waitUntil(() => app.texts().includes("已添加 Hades"));
  await app.waitUntil(() =>
    hasText(app, "addGame:Hades:online:https://cdn2.steamgriddb.com/grid/11.png@auto"),
  );
});

test("the cover picker searches other games, lists matches and picks a manual cover", async () => {
  const app = await openLibrary(
    { paths: { executable: "C:\\Games\\Same\\same.exe" } },
    {
      configured: true,
      matches: {
        "Same Name": [
          { id: 30, name: "Same Name", release_date: 1167609600 },
          { id: 31, name: "Same Name", release_date: 1460000000 },
        ],
        "English Name": [{ id: 32, name: "English Name", release_date: 1600214400 }],
      },
      grids: { "30": [grid(1), grid(2)], "31": [grid(3)], "32": [grid(9)] },
    },
  );
  await openAddForm(app);
  await app.type("id:game-title", "Same Name\n");
  await app.waitUntil(() =>
    app.shows("id:online-cover-status >> text:打开在线查找，确认是哪一款游戏。"),
  );
  expect(app.shows("id:find-online-cover >> text:在线找封面")).toBe(true);

  await app.press("id:find-online-cover");
  await app.waitFor("id:cover-picker");
  await app.waitFor("id:cover-match-30");
  expect(app.shows("id:cover-match-30 >> text:Same Name（2007）")).toBe(true);
  expect(app.shows("id:cover-match-31 >> text:Same Name（2016）")).toBe(true);

  // Choose one match: its covers show and the active selection is the first.
  await app.press("id:cover-match-30");
  await app.waitUntil(() => app.shows("id:cover-choice-2"));
  expect(app.shows("id:cover-choice-1")).toBe(true);
  await app.press("id:cover-change-game");
  await app.waitUntil(() => app.shows("id:cover-match-30"));

  // Search a different title in the picker: the form's title stays as typed.
  await app.clear("id:cover-query");
  await app.type("id:cover-query", "English Name");
  await app.press("id:cover-search");
  await app.waitUntil(() => hasText(app, "coverGrids:32"));
  await app.waitFor("id:cover-choice-1");
  expect(app.value("id:game-title")).toBe("Same Name");

  await app.press("id:cover-choice-1");
  await app.waitUntil(() => !app.shows("id:cover-picker"));
  await app.waitUntil(() => app.shows("id:find-online-cover >> text:更多封面"));
  expect(app.shows("id:online-cover-status")).toBe(false);

  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\Same\\same.exe");
  await app.press("id:save-game");
  await app.waitUntil(() =>
    hasText(app, "addGame:Same Name:online:https://cdn2.steamgriddb.com/grid/9.png@manual"),
  );
});

test("a missing API key opens cover settings and searches once the key is saved", async () => {
  const app = await openLibrary(
    { paths: { executable: "C:\\Games\\Hades\\hades.exe" } },
    {
      configured: false,
      matches: { Hades: [{ id: 7, name: "Hades", release_date: 1600214400 }] },
      grids: { "7": [grid(1)] },
    },
  );
  await openAddForm(app);
  await app.waitUntil(() => app.shows("id:find-online-cover >> text:配置在线封面"));

  await app.type("id:game-title", "Hades\n");
  expect(hasText(app, "searchCoverGames:Hades")).toBe(false);

  await app.press("id:find-online-cover");
  await app.waitFor("id:cover-settings");
  expect(app.shows("id:cover-key-clear")).toBe(false);
  await app.press("id:cover-key-page");
  await app.waitUntil(() => hasText(app, "openCoverKeyPage"));

  await app.type("id:cover-key", "secret-key");
  await app.press("id:cover-key-save");
  await app.waitUntil(() => !app.shows("id:cover-settings"));
  await app.waitUntil(() => hasText(app, "configureCoverKey:secret-key"));
  // Saving the key triggers the automatic search for the typed title.
  await app.waitUntil(() => hasText(app, "coverGrids:7"));
  await app.waitUntil(() => app.shows("id:find-online-cover >> text:更多封面"));
});

test("an invalid SteamGridDB key is reported and asks for configuration", async () => {
  const app = await openLibrary(
    { paths: { executable: "C:\\Games\\Bad\\bad.exe" } },
    {
      configured: true,
      errors: { searchCoverGames: "SteamGridDB API Key 无效，请重新配置" },
      lookupErrorKind: "configuration",
    },
  );
  await openAddForm(app);
  await app.type("id:game-title", "Bad Key\n");
  await app.waitUntil(() =>
    app.shows("id:online-cover-status >> text:SteamGridDB API Key 无效，请重新配置"),
  );
  await app.waitUntil(() => app.shows("id:find-online-cover >> text:配置在线封面"));

  await app.press("id:find-online-cover");
  await app.waitFor("id:cover-settings");
  await app.press("id:cover-settings-cancel");
  await app.waitUntil(() => !app.shows("id:cover-settings"));
  expect(app.shows("id:game-dialog")).toBe(true);
});

test("a failed cover download offers saving without the recommended cover", async () => {
  const app = await openLibrary(
    {
      paths: { executable: "C:\\Games\\Hades\\hades.exe" },
      coverDownloadFailed: "无法下载在线封面",
    },
    {
      configured: true,
      matches: { Hades: [{ id: 7, name: "Hades", release_date: null }] },
      grids: { "7": [grid(1)] },
    },
  );
  await openAddForm(app);
  await app.type("id:game-title", "Hades\n");
  await app.waitUntil(() => app.shows("id:find-online-cover >> text:更多封面"));
  await app.press("id:browse-executable");
  await app.waitUntil(() => app.value("id:game-executable") === "C:\\Games\\Hades\\hades.exe");
  await app.press("id:save-game");

  await app.waitUntil(() =>
    app.shows("id:game-form-error >> text:无法下载在线封面。可以重试保存，或继续使用原来的封面设置。"),
  );
  await app.waitFor("id:keep-original-cover");
  expect(app.shows("id:keep-original-cover >> text:不带封面保存")).toBe(true);
  await app.press("id:keep-original-cover");
  await app.waitUntil(() => app.texts().includes("已添加 Hades"));
  await app.waitUntil(() => hasText(app, "addGame:Hades:none"));
});

test("editing a game loads its cover without auto-searching and can clear it", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true, has_cover: true }] },
    { configured: true, images: { "1": "data:image/png;base64,AAA" } },
  );
  await app.waitFor("id:game-card-1");
  await app.press("id:game-more");
  await app.waitFor("id:action-edit");
  await app.press("id:action-edit");
  await app.waitFor("id:game-dialog");
  await app.waitUntil(() => app.value("id:game-title") === "Alpha");
  await app.waitUntil(() => hasText(app, "coverImage:1"));
  expect(hasText(app, "searchCoverGames:Alpha")).toBe(false);
  await app.waitFor("id:remove-cover");

  await app.press("id:remove-cover");
  await app.waitUntil(() => !app.shows("id:remove-cover"));
  await app.press("id:save-game");
  await app.waitUntil(() => hasText(app, "editGame:1:none:cover=clear"));
});

test("library cards show stored covers and the selected one lights the page", async () => {
  const app = await openLibrary(
    { games: [{ id: 1, title: "Alpha", installed: true, has_cover: true }] },
    { configured: true, images: { "1": "data:image/png;base64,AAA" } },
  );
  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:card-cover-1"));
  await app.waitUntil(() => app.shows("id:cover-light"));
  expect(hasText(app, "coverImage:1")).toBe(true);
});
