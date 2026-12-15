import test from "node:test";
import assert from "node:assert/strict";
import { latestEdit, libraryView } from "../ui/cheat-library.ts";

const games = ["甲", "乙"].map((title, id) => ({ title, id, entry_id: title, defaults: {} }));
const item = (id, entry_id, author) => ({
  id, entry_id, metadata: { name: id, author, kind: "link", source_url: "https://example.org" }, versions: [],
});
const catalog = { games, resources: [item("A", "甲", "Rose"), item("B", "甲", ""), item("C", null, "李")] };

test("coverage counts each game once and separates missing games from unassociated resources", () => {
  const view = libraryView(catalog);
  assert.deepEqual(view.counts, { covered: 1, games: 2, resources: 3 });
  assert.deepEqual(libraryView(catalog, "未收录").groups.map(g => g.game.title), ["乙"]);
  assert.deepEqual(libraryView(catalog, "未关联").groups.flatMap(g => g.items.map(i => i.id)), ["C"]);
  assert.deepEqual(libraryView({ games: [], resources: [] }).counts, { covered: 0, games: 0, resources: 0 });
});

test("search includes older features and text, combines filters, and never turns a nonmatch into a missing game", () => {
  const text = item("攻略", "甲", "Rose");
  text.metadata.kind = "text";
  text.versions = [
    { data: { features: [{ zh: "无限体力" }], entries: [{ usage: "按回车" }], files: [] } },
    { data: { features: [], entries: [{ content: "示例" }], files: [] } },
  ];
  const ids = (filter, query) => libraryView({ games, resources: [text, ...catalog.resources] }, filter, query)
    .groups.flatMap(g => g.items.map(i => i.id));
  assert.deepEqual(ids("待验证", "ROSe 体力"), ["攻略"]);
  assert.deepEqual(ids("全部", "回车"), ["攻略"]);
  assert.deepEqual(ids("待下载", "甲"), ["A", "B"]);
  assert.deepEqual(ids("待整理", ""), ["B", "C"]);
  assert.deepEqual(ids("可能失效", ""), []);
  assert.equal(libraryView(catalog, "未收录", "甲").groups.length, 0);
});

test("local override determines the displayed download and verification filters", () => {
  const game = { ...games[0], defaults: { shared: "full", local: "empty" } };
  const resource = { ...item("A", "甲", "Rose"), versions: [
    { id: "empty", data: { entries: [], files: [] } },
    { id: "full", data: { entries: [{ content: "example" }], files: [] } },
  ] };
  const fixture = { games: [game], resources: [resource] };
  assert.equal(libraryView(fixture, "待下载").groups.length, 1);
  assert.equal(libraryView(fixture, "待验证").groups.length, 0);
  game.defaults.local = null;
  assert.equal(libraryView(fixture, "待验证").groups.length, 1);
});

test("a saved edit stays visible when the default is its parent", () => {
  const v = (id, parent_id = null) => ({ id, data: { parent_id } });
  const resource = { versions: [v("a"), v("b"), v("a1", "a"), v("a2", "a1"), v("b1", "b")] };
  assert.equal(latestEdit(resource, resource.versions[0]).id, "a2");
  assert.equal(latestEdit(resource, resource.versions[1]).id, "b1");
  assert.equal(latestEdit({ versions: [v("x")] }, v("x")).id, "x");
});

test("a version whose originals are still syncing or damaged is listed as awaiting download", () => {
  const resource = { ...item("T", "甲", "Rose"), versions: [
    { id: "v", data: { entries: [], files: [{ path: "Trainer.exe" }] } },
  ], availability: { v: "syncing" } };
  const fixture = { games: [games[0]], resources: [resource] };
  const count = filter => libraryView(fixture, filter).groups.length;
  assert.deepEqual([count("待下载"), count("待验证")], [1, 0]);
  resource.availability.v = "damaged";
  assert.deepEqual([count("待下载"), count("待验证")], [1, 0]);
  resource.availability.v = "complete";
  assert.deepEqual([count("待下载"), count("待验证")], [0, 1]);
});

test("compatibility marks drive the review filters and read in the player's words", async () => {
  const { compatibilityOf, compatibilityText } = await import("../ui/cheat-library.ts");
  const version = { id: "v", data: { release: "1.2", entries: [{ content: "x" }], files: [], features: [] } };
  const game = { ...games[0], defaults: { shared: "v" } };
  const base = { ...item("A", "甲", "Rose"), versions: [version], availability: { v: "complete" } };
  const fixture = compatibility => ({ games: [game], resources: [{ ...base, compatibility }] });
  const count = (filter, compatibility) => libraryView(fixture(compatibility), filter).groups.length;
  assert.equal(count("待验证", undefined), 1);
  assert.equal(count("可能失效", undefined), 0);
  assert.equal(count("待验证", { v: { state: "verified" } }), 0);
  assert.equal(count("可能失效", { v: { state: "invalid" } }), 1);
  assert.equal(count("可能失效", { v: { state: "stale", reason: "game_file_changed" } }), 1);
  assert.equal(compatibilityOf(base, version), "unverified");
  assert.equal(compatibilityText(base, version), "待验证");
  const stale = { ...base, compatibility: { v: { state: "stale", reason: "game_file_changed", verifiedGameVersion: "1.03", verifiedAt: new Date(2026, 11, 15).getTime() } } };
  assert.equal(compatibilityText(stale, version), "游戏文件已变化（同版本换文件），待重新验证 · 验证时构建 1.03 · 验证于 2026-12-15");
  const unreadable = { ...base, compatibility: { v: { state: "unknown", reason: "exe_unreadable" } } };
  assert.equal(compatibilityText(unreadable, version), "游戏文件无法读取");
  const invalid = { ...base, compatibility: { v: { state: "invalid", reason: "game_updated" } } };
  assert.equal(compatibilityText(invalid, version), "游戏已更新，已标记失效");
});

test("candidate versions sit after the default and compare in player terms", async () => {
  const { candidateVersions, compareVersions } = await import("../ui/cheat-library.ts");
  const v = (id, release, gameVersion, features) => ({
    id,
    data: { release, game_version: gameVersion, features: features.map(() => ({})), entries: [], files: [] },
  });
  const resource = { ...item("A", "甲", "Rose"), versions: [v("a", "1.0", "1.01", []), v("b", "1.1", "1.02", [{}]), v("personal", "", "1.02", [{}])] };
  resource.versions[2].data.personal = true;
  const game = { ...games[0], defaults: { shared: "a" } };
  assert.deepEqual(candidateVersions(resource, game).map(version => version.id), ["b"]);
  assert.deepEqual(compareVersions(resource.versions[1], resource.versions[0]),
    ["发布号 1.0 → 1.1", "适用版本 1.01 → 1.02", "功能数 0 → 1"]);
  assert.deepEqual(candidateVersions(resource), [], "without a default the latest is current and nothing is newer");
});

test("pending choices name the field and each candidate in words, and count as needing attention", async () => {
  const { describeConflict } = await import("../ui/cheat-library.ts");
  const version = { id: "v1", data: { release: "1.2", entries: [], files: [], features: [] } };
  const resource = { ...item("A", "甲", "Rose"), versions: [version], conflicts: [] };
  const context = { games, resources: [resource] };
  assert.deepEqual(describeConflict({ record: "resource/A", path: "/deleted", candidates: [false, true] }, context),
    { field: "删除", options: ["保留（含另一台设备的修改）", "删除"] });
  assert.deepEqual(describeConflict({ record: "note/v1", path: "/features/1/hotkey", candidates: ["F2", "Ctrl+F2"] }, context),
    { field: "1.2 · 功能 2 快捷键", options: ["F2", "Ctrl+F2"] });
  assert.deepEqual(describeConflict({ record: "default/甲", path: "/version_id", candidates: [null, "v1"] }, context),
    { field: "共享默认", options: ["不设默认", "A · 1.2"] });
  assert.deepEqual(describeConflict({ record: "resource/A", path: "/entry_id", candidates: ["乙", null] }, context),
    { field: "关联游戏", options: ["乙 #1", "未关联"] });
  assert.deepEqual(describeConflict({ record: "resource/A", path: "/metadata/source_url", candidates: ["", "x"] }, context),
    { field: "来源链接", options: ["（空）", "x"] });

  const pending = { ...resource, id: "P", conflicts: [{ record: "resource/P", path: "/deleted", candidates: [false, true] }] };
  const ids = libraryView({ games, resources: [resource, pending] }, "待整理").groups.flatMap(g => g.items.map(i => i.id));
  assert.deepEqual(ids, ["P"]);
});

test("favourite authors order resources and keep same-named authors apart", async () => {
  const { libraryView, authorRank, favouriteAuthor } = await import("../ui/cheat-library.ts");
  const rose = item("A", "甲", "Rose");
  rose.metadata.author_url = "https://rose.example";
  const li = item("B", "甲", "李");
  li.metadata.author_url = "https://li.example";
  const other = item("C", "甲", "同名");
  other.metadata.author_url = "https://two.example";
  const same = item("D", "甲", "同名");
  same.metadata.author_url = "https://one.example";
  const authors = [
    { id: "li", name: "李", homepage: "https://li.example", website: "", rating: 5, notes: "", position: 0, count: 1 },
    { id: "one", name: "同名", homepage: "https://one.example", website: "", rating: 4, notes: "", position: 1, count: 1 },
  ];
  const ids = libraryView({ games: [games[0]], resources: [rose, other, li, same], authors })
    .groups[0].items.map(i => i.id);
  assert.deepEqual(ids, ["B", "D", "A", "C"]);
  assert.equal(favouriteAuthor(authors, rose.metadata), undefined);
  assert.equal(favouriteAuthor(authors, same.metadata).id, "one");
  assert.equal(authorRank(authors, li.metadata), 0);
  assert.equal(authorRank([], li.metadata), Number.MAX_SAFE_INTEGER);
  // Without a favourite list the library's own order is unchanged.
  const plain = libraryView({ games: [games[0]], resources: [rose, other, li, same] })
    .groups[0].items.map(i => i.id);
  assert.deepEqual(plain, ["A", "C", "B", "D"]);
});

test("the trash says which game each item belonged to and how long it has left", async () => {
  const { trashSummary } = await import("../ui/cheat-library.ts");
  const day = 24 * 60 * 60 * 1000;
  const now = Date.UTC(2026, 11, 16, 12);
  const trashed = (entry_id, expires) => ({
    id: "X", entry_id, metadata: { name: "表", kind: "ct", author: "" },
    deleted_unix_ms: now - day, expires_unix_ms: expires,
  });
  assert.equal(trashSummary(trashed("甲", now + 29 * day + 1), games, now), "CT · 甲 #0 · 30 天后永久删除");
  assert.equal(trashSummary(trashed(null, now + 1), games, now), "CT · 未关联 · 1 天后永久删除");
  assert.equal(trashSummary(trashed("已删游戏", now - 1), games, now), "CT · 未关联 · 下次同步或打开时永久删除");
});
