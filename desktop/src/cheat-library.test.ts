import { expect, test } from "nsh/test";
import {
  authorRank,
  candidateVersions,
  compareVersions,
  compatibilityOf,
  compatibilityText,
  describeConflict,
  favouriteAuthor,
  latestEdit,
  libraryView,
  trashSummary,
  type Catalog,
  type Entry,
  type FavoriteAuthor,
  type Item,
  type TrashedItem,
  type Version,
} from "./cheat-library";

const game = (title: string, id: number, overrides: Partial<Entry> = {}): Entry => ({
  id,
  title,
  entry_id: title,
  archived: false,
  defaults: { shared: null, local: null },
  ...overrides,
});

const item = (id: string, entry_id: string | null, author: string): Item => ({
  id,
  entry_id,
  metadata: {
    name: id,
    kind: "link",
    author,
    source_url: "https://example.org",
    notes: "",
    tags: [],
  },
  versions: [],
  timing: null,
});

const version = (id: string, data: Record<string, unknown> = {}): Version => ({
  id,
  data: data as unknown as Version["data"],
});

const games = [game("甲", 0), game("乙", 1)];
const catalog: Catalog = {
  games,
  resources: [item("A", "甲", "Rose"), item("B", "甲", ""), item("C", null, "李")],
};

test("coverage counts each game once and separates missing games from unassociated resources", () => {
  const view = libraryView(catalog);
  expect(view.counts).toEqual({ covered: 1, games: 2, resources: 3 });
  expect(libraryView(catalog, "未收录").groups.map((g) => g.game?.title)).toEqual(["乙"]);
  expect(libraryView(catalog, "未关联").groups.flatMap((g) => g.items.map((i) => i.id))).toEqual(["C"]);
  expect(libraryView({ games: [], resources: [] }).counts).toEqual({ covered: 0, games: 0, resources: 0 });
});

test("search includes older features and text, combines filters, and never turns a nonmatch into a missing game", () => {
  const text = item("攻略", "甲", "Rose");
  text.metadata.kind = "text";
  text.versions = [
    version("v1", { features: [{ zh: "无限体力" }], entries: [{ usage: "按回车" }], files: [] }),
    version("v2", { features: [], entries: [{ content: "示例" }], files: [] }),
  ];
  const ids = (filter: string, query: string) =>
    libraryView({ games, resources: [text, ...catalog.resources] }, filter, query)
      .groups.flatMap((g) => g.items.map((i) => i.id));
  expect(ids("待验证", "ROSe 体力")).toEqual(["攻略"]);
  expect(ids("全部", "回车")).toEqual(["攻略"]);
  expect(ids("待下载", "甲")).toEqual(["A", "B"]);
  expect(ids("待整理", "")).toEqual(["B", "C"]);
  expect(ids("可能失效", "")).toEqual([]);
  expect(libraryView(catalog, "未收录", "甲").groups.length).toBe(0);
});

test("local override determines the displayed download and verification filters", () => {
  const entry = game("甲", 0, { defaults: { shared: "full", local: "empty" } });
  const resource: Item = {
    ...item("A", "甲", "Rose"),
    versions: [
      version("empty", { entries: [], files: [] }),
      version("full", { entries: [{ content: "example" }], files: [] }),
    ],
  };
  const fixture: Catalog = { games: [entry], resources: [resource] };
  expect(libraryView(fixture, "待下载").groups.length).toBe(1);
  expect(libraryView(fixture, "待验证").groups.length).toBe(0);
  entry.defaults.local = null;
  expect(libraryView(fixture, "待验证").groups.length).toBe(1);
});

test("a saved edit stays visible when the default is its parent", () => {
  const v = (id: string, parent_id: string | null = null) => version(id, { parent_id });
  const resource: Item = {
    ...item("A", "甲", "Rose"),
    versions: [v("a"), v("b"), v("a1", "a"), v("a2", "a1"), v("b1", "b")],
  };
  expect(latestEdit(resource, resource.versions[0]).id).toBe("a2");
  expect(latestEdit(resource, resource.versions[1]).id).toBe("b1");
  expect(latestEdit({ ...item("B", null, ""), versions: [v("x")] }, v("x")).id).toBe("x");
});

test("a version whose originals are still syncing or damaged is listed as awaiting download", () => {
  const resource: Item = {
    ...item("T", "甲", "Rose"),
    versions: [version("v", { entries: [], files: [{ path: "Trainer.exe" }] })],
    availability: { v: "syncing" },
  };
  const fixture: Catalog = { games: [games[0]], resources: [resource] };
  const count = (filter: string) => libraryView(fixture, filter).groups.length;
  expect([count("待下载"), count("待验证")]).toEqual([1, 0]);
  resource.availability = { v: "damaged" };
  expect([count("待下载"), count("待验证")]).toEqual([1, 0]);
  resource.availability = { v: "complete" };
  expect([count("待下载"), count("待验证")]).toEqual([0, 1]);
});

test("compatibility marks drive the review filters and read in the player's words", () => {
  const current = version("v", { release: "1.2", entries: [{ content: "x" }], files: [], features: [] });
  const entry = game("甲", 0, { defaults: { shared: "v", local: null } });
  const base: Item = {
    ...item("A", "甲", "Rose"),
    versions: [current],
    availability: { v: "complete" },
  };
  const fixture = (compatibility?: Record<string, import("./cheat-library").Compatibility>): Catalog => ({
    games: [entry],
    resources: [{ ...base, compatibility }],
  });
  const count = (filter: string, compatibility?: Record<string, import("./cheat-library").Compatibility>) =>
    libraryView(fixture(compatibility), filter).groups.length;
  expect(count("待验证", undefined)).toBe(1);
  expect(count("可能失效", undefined)).toBe(0);
  expect(count("待验证", { v: { state: "verified" } })).toBe(0);
  expect(count("可能失效", { v: { state: "invalid" } })).toBe(1);
  expect(count("可能失效", { v: { state: "stale", reason: "game_file_changed" } })).toBe(1);
  expect(compatibilityOf(base, current)).toBe("unverified");
  expect(compatibilityText(base, current)).toBe("待验证");
  const stale: Item = {
    ...base,
    compatibility: {
      v: {
        state: "stale",
        reason: "game_file_changed",
        verifiedGameVersion: "1.03",
        verifiedAt: new Date(2026, 11, 15).getTime(),
      },
    },
  };
  expect(compatibilityText(stale, current)).toBe(
    "游戏文件已变化（同版本换文件），待重新验证 · 验证时构建 1.03 · 验证于 2026-12-15",
  );
  const unreadable: Item = {
    ...base,
    compatibility: { v: { state: "unknown", reason: "exe_unreadable" } },
  };
  expect(compatibilityText(unreadable, current)).toBe("游戏文件无法读取");
  const invalid: Item = {
    ...base,
    compatibility: { v: { state: "invalid", reason: "game_updated" } },
  };
  expect(compatibilityText(invalid, current)).toBe("游戏已更新，已标记失效");
});

test("candidate versions sit after the default and compare in player terms", () => {
  const v = (id: string, release: string, gameVersion: string, features: number) =>
    version(id, {
      release,
      game_version: gameVersion,
      features: Array.from({ length: features }, () => ({})),
      entries: [],
      files: [],
    });
  const personal = version("personal", {
    release: "",
    game_version: "1.02",
    features: [{}],
    entries: [],
    files: [],
    personal: true,
  });
  const resource: Item = {
    ...item("A", "甲", "Rose"),
    versions: [v("a", "1.0", "1.01", 0), v("b", "1.1", "1.02", 1), personal],
  };
  const entry = game("甲", 0, { defaults: { shared: "a", local: null } });
  expect(candidateVersions(resource, entry).map((current) => current.id)).toEqual(["b"]);
  expect(compareVersions(resource.versions[1], resource.versions[0])).toEqual([
    "发布号 1.0 → 1.1",
    "适用版本 1.01 → 1.02",
    "功能数 0 → 1",
  ]);
  expect(candidateVersions(resource)).toEqual([]);
});

test("pending choices name the field and each candidate in words, and count as needing attention", () => {
  const current = version("v1", { release: "1.2", entries: [], files: [], features: [] });
  const resource: Item = { ...item("A", "甲", "Rose"), versions: [current], conflicts: [] };
  const context: Catalog = { games, resources: [resource] };
  expect(describeConflict({ record: "resource/A", path: "/deleted", candidates: [false, true] }, context)).toEqual({
    field: "删除",
    options: ["保留（含另一台设备的修改）", "删除"],
  });
  expect(
    describeConflict({ record: "note/v1", path: "/features/1/hotkey", candidates: ["F2", "Ctrl+F2"] }, context),
  ).toEqual({ field: "1.2 · 功能 2 快捷键", options: ["F2", "Ctrl+F2"] });
  expect(
    describeConflict({ record: "default/甲", path: "/version_id", candidates: [null, "v1"] }, context),
  ).toEqual({ field: "共享默认", options: ["不设默认", "A · 1.2"] });
  expect(
    describeConflict({ record: "resource/A", path: "/entry_id", candidates: ["乙", null] }, context),
  ).toEqual({ field: "关联游戏", options: ["乙 #1", "未关联"] });
  expect(
    describeConflict({ record: "resource/A", path: "/metadata/source_url", candidates: ["", "x"] }, context),
  ).toEqual({ field: "来源链接", options: ["（空）", "x"] });

  const pending: Item = {
    ...resource,
    id: "P",
    conflicts: [{ record: "resource/P", path: "/deleted", candidates: [false, true] }],
  };
  const ids = libraryView({ games, resources: [resource, pending] }, "待整理")
    .groups.flatMap((g) => g.items.map((i) => i.id));
  expect(ids).toEqual(["P"]);
});

test("favourite authors order resources and keep same-named authors apart", () => {
  const rose = item("A", "甲", "Rose");
  rose.metadata.author_url = "https://rose.example";
  const li = item("B", "甲", "李");
  li.metadata.author_url = "https://li.example";
  const other = item("C", "甲", "同名");
  other.metadata.author_url = "https://two.example";
  const same = item("D", "甲", "同名");
  same.metadata.author_url = "https://one.example";
  const authors: FavoriteAuthor[] = [
    { id: "li", name: "李", homepage: "https://li.example", website: "", rating: 5, notes: "", position: 0, count: 1 },
    { id: "one", name: "同名", homepage: "https://one.example", website: "", rating: 4, notes: "", position: 1, count: 1 },
  ];
  const ids = libraryView({ games: [games[0]], resources: [rose, other, li, same], authors })
    .groups[0].items.map((i) => i.id);
  expect(ids).toEqual(["B", "D", "A", "C"]);
  expect(favouriteAuthor(authors, rose.metadata)).toBeUndefined();
  expect(favouriteAuthor(authors, same.metadata)?.id).toBe("one");
  expect(authorRank(authors, li.metadata)).toBe(0);
  expect(authorRank([], li.metadata)).toBe(Number.MAX_SAFE_INTEGER);
  // Without a favourite list the library's own order is unchanged.
  const plain = libraryView({ games: [games[0]], resources: [rose, other, li, same] })
    .groups[0].items.map((i) => i.id);
  expect(plain).toEqual(["A", "C", "B", "D"]);
});

test("the trash says which game each item belonged to and how long it has left", () => {
  const day = 24 * 60 * 60 * 1000;
  const now = Date.UTC(2026, 11, 16, 12);
  const trashed = (entry_id: string | null, expires: number): TrashedItem => ({
    id: "X",
    entry_id,
    metadata: {
      name: "表",
      kind: "ct",
      author: "",
      source_url: "",
      notes: "",
      tags: [],
    },
    deleted_unix_ms: now - day,
    expires_unix_ms: expires,
  });
  expect(trashSummary(trashed("甲", now + 29 * day + 1), games, now)).toBe("CT · 甲 #0 · 30 天后永久删除");
  expect(trashSummary(trashed(null, now + 1), games, now)).toBe("CT · 未关联 · 1 天后永久删除");
  expect(trashSummary(trashed("已删游戏", now - 1), games, now)).toBe(
    "CT · 未关联 · 下次同步或打开时永久删除",
  );
});
