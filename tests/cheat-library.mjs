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
