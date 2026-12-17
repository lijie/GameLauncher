import { expect, test } from "nsh/test";
import {
  autoSearchNotice,
  coverPathText,
  coverPlaceholder,
  coverPreviewSource,
  coverRemovable,
  exactMatch,
  findCoverLabel,
  gameLabel,
  lookupFailure,
  normalizedTitle,
  onlineCoverChoice,
  type GameMatch,
  type Grid,
} from "./covers";

const match = (id: number, name: string, release_date: number | null = null): GameMatch => ({
  id,
  name,
  release_date,
});

const grid = (id: number): Grid => ({
  id,
  url: "https://cdn2.steamgriddb.com/grid/" + id + ".png",
  thumb: "https://cdn2.steamgriddb.com/thumb/" + id + ".png",
  width: 600,
  height: 900,
  score: 10,
});

test("titles compare after NFC normalisation, trimming, collapsing spaces and lower case", () => {
  expect(normalizedTitle("  Half\u3000Life  2 ")).toBe("half life 2");
  expect(normalizedTitle("Café")).toBe("Café".normalize("NFC").toLowerCase());
});

test("only a single exact title match is chosen automatically", () => {
  expect(exactMatch("Hades", [match(1, "Hades"), match(2, "Hades II")])?.id).toBe(1);
  expect(exactMatch("Hades", [match(1, "Hades"), match(2, "hades")])).toBeUndefined();
  expect(exactMatch("Hades", [match(2, "Hades II")])).toBeUndefined();
  expect(exactMatch("Hades", [])).toBeUndefined();
});

test("match labels add the release year when the game has one", () => {
  expect(gameLabel(match(1, "Portal", 1167609600))).toBe("Portal（2007）");
  expect(gameLabel(match(2, "Portal", null))).toBe("Portal");
  expect(gameLabel(match(3, "Portal", -1))).toBe("Portal");
});

test("the cover field shows the local path and a placeholder for each selection", () => {
  expect(coverPathText({ kind: "local", path: "C:\\cover.png" })).toBe("C:\\cover.png");
  expect(coverPathText({ kind: "original" })).toBe("");
  expect(coverPathText({ kind: "online", grid: grid(1), automatic: true })).toBe("");

  expect(coverPlaceholder({ kind: "original" }, true)).toBe("已设置封面");
  expect(coverPlaceholder({ kind: "original" }, false)).toBe("未设置封面");
  expect(coverPlaceholder({ kind: "cleared" }, true)).toBe("未设置封面");
  expect(coverPlaceholder({ kind: "online", grid: grid(1), automatic: true }, false)).toBe("推荐封面");
  expect(coverPlaceholder({ kind: "online", grid: grid(1), automatic: false }, false)).toBe(
    "已选择在线封面",
  );
});

test("the preview shows online thumbs, the original cover, and nothing for local or cleared", () => {
  expect(coverPreviewSource({ kind: "online", grid: grid(2), automatic: false }, "orig")).toBe(
    "https://cdn2.steamgriddb.com/thumb/2.png",
  );
  expect(coverPreviewSource({ kind: "original" }, "data:image/png;base64,AAA")).toBe(
    "data:image/png;base64,AAA",
  );
  expect(coverPreviewSource({ kind: "original" }, undefined)).toBeUndefined();
  expect(coverPreviewSource({ kind: "local", path: "C:\\c.png" }, "orig")).toBeUndefined();
  expect(coverPreviewSource({ kind: "cleared" }, "orig")).toBeUndefined();
});

test("the remove button is hidden in reuse mode and without a cover", () => {
  expect(coverRemovable({ kind: "original" }, "edit", true)).toBe(true);
  expect(coverRemovable({ kind: "original" }, "edit", false)).toBe(false);
  expect(coverRemovable({ kind: "original" }, "add", false)).toBe(false);
  expect(coverRemovable({ kind: "original" }, "add", true)).toBe(false);
  expect(coverRemovable({ kind: "local", path: "C:\c.png" }, "add", false)).toBe(true);
  expect(coverRemovable({ kind: "local", path: "" }, "add", false)).toBe(false);
  expect(coverRemovable({ kind: "cleared" }, "add", true)).toBe(false);
  expect(coverRemovable({ kind: "online", grid: grid(1), automatic: false }, "edit", false)).toBe(
    true,
  );
  expect(coverRemovable({ kind: "local", path: "C:\c.png" }, "reuse", true)).toBe(false);
});

test("the find-cover label names configuration, more covers or online lookup", () => {
  expect(findCoverLabel("missing", { kind: "original" })).toBe("配置在线封面");
  expect(findCoverLabel("invalid", { kind: "original" })).toBe("配置在线封面");
  expect(findCoverLabel("checking", { kind: "original" })).toBe("在线找封面");
  expect(findCoverLabel("ready", { kind: "original" })).toBe("在线找封面");
  expect(findCoverLabel("ready", { kind: "online", grid: grid(1), automatic: false })).toBe(
    "更多封面",
  );
});

test("automatic search notices explain ambiguous and empty results", () => {
  expect(autoSearchNotice([match(1, "A"), match(2, "B")])).toBe("打开在线查找，确认是哪一款游戏。");
  expect(autoSearchNotice([])).toBe("未找到匹配游戏，可换个搜索词试试。");
});

test("lookup failures keep their configuration kind and message", () => {
  const invalid = Object.assign(new Error("SteamGridDB API Key 无效，请重新配置"), {
    kind: "configuration",
  });
  expect(lookupFailure(invalid)).toEqual({
    kind: "configuration",
    message: "SteamGridDB API Key 无效，请重新配置",
  });
  const request = Object.assign(new Error("无法连接 SteamGridDB，请重试"), { kind: "request" });
  expect(lookupFailure(request)).toEqual({
    kind: "request",
    message: "无法连接 SteamGridDB，请重试",
  });
  expect(lookupFailure("无法查找在线封面，请重试")).toEqual({
    kind: "request",
    message: "无法查找在线封面，请重试",
  });
  expect(lookupFailure({})).toEqual({ kind: "request", message: "无法查找在线封面，请重试" });
});

test("an online selection becomes the onlineCover payload with its automatic flag", () => {
  expect(onlineCoverChoice({ kind: "online", grid: grid(3), automatic: true })).toEqual({
    url: "https://cdn2.steamgriddb.com/grid/3.png",
    automatic: true,
  });
  expect(onlineCoverChoice({ kind: "online", grid: grid(3), automatic: false })).toEqual({
    url: "https://cdn2.steamgriddb.com/grid/3.png",
    automatic: false,
  });
  expect(onlineCoverChoice({ kind: "original" })).toBeNull();
  expect(onlineCoverChoice({ kind: "local", path: "C:\\c.png" })).toBeNull();
  expect(onlineCoverChoice({ kind: "cleared" })).toBeNull();
});
