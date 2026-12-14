import test from "node:test";
import assert from "node:assert/strict";
import { applyBatch, copyable, formatCheatText, parseCheatText, suggestGames } from "../ui/cheat-import.ts";

const entry = (category, name, content, usage = "") => ({ category, name, content, usage });

test("batch text parses categories, names, multiline content and usage", () => {
  const text = "[金钱]\n## 加钱\ngive gold 1000\n\ngive gold 2000\n用法：按 ~ 打开控制台\n回车确认\n\n## 无敌\ngod\n[战斗]\n## 秒杀\nkill all\n";
  assert.deepEqual(parseCheatText(text), [
    entry("金钱", "加钱", "give gold 1000\n\ngive gold 2000", "按 ~ 打开控制台\n回车确认"),
    entry("金钱", "无敌", "god"),
    entry("战斗", "秒杀", "kill all"),
  ]);
});

test("plain pasted text without markers becomes one entry per paragraph", () => {
  assert.deepEqual(parseCheatText("rosebud\r\n\r\n  motherlode\nsecond line\n\n"), [
    entry("", "", "rosebud"),
    entry("", "", "motherlode\nsecond line"),
  ]);
  assert.deepEqual(parseCheatText(" \n\n"), []);
});

test("formatting and parsing round-trips even when content looks like markup", () => {
  const entries = [
    entry("金钱", "加钱", "## not a heading\n[not a category]\n用法：仍是内容\n\\backslash", "第一步\n\n第二步"),
    entry("", "", "& echo 不会被执行"),
    entry("战斗", "秒杀", "kill all"),
  ];
  assert.deepEqual(parseCheatText(formatCheatText(entries)), entries);
});

test("applying a batch keeps untouched originals byte-for-byte, including CRLF", () => {
  const original = [entry("金钱", "加钱", "一\r\n二", "回车\r\n确认"), entry("", "无敌", "god")];
  const parsed = parseCheatText(formatCheatText(original).replace("god", "god mode"));
  const merged = applyBatch(original, parsed);
  assert.equal(merged[0], original[0]);
  assert.equal(merged[1].content, "god mode");
});

test("copy text includes usage only when asked", () => {
  const value = entry("金钱", "加钱", "give gold\n1000", "控制台");
  assert.equal(copyable(value, false), "give gold\n1000");
  assert.equal(copyable(value, true), "加钱\ngive gold\n1000\n用法：控制台");
});

test("game suggestions are ranked but never limited to an exact title", () => {
  const games = [{ id: 1, title: "Example Game" }, { id: 2, title: "Example Game: Deluxe" }, { id: 3, title: "其他" }];
  assert.deepEqual(suggestGames(games, ["example  game", ""]).map(g => g.id), [1, 2]);
  assert.deepEqual(suggestGames(games, ["示例"]), []);
  assert.deepEqual(suggestGames(games, ["Example Game (Steam).CT"]).map(g => g.id), [1]);
});
