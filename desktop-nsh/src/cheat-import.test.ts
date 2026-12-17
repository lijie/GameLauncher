import { expect, test } from "nsh/test";
import { applyBatch, copyable, fileUriToPath, formatCheatText, parseCheatText, suggestGames, type TextEntry } from "./cheat-import";

const entry = (category: string, name: string, content: string, usage = ""): TextEntry => ({
  category,
  name,
  content,
  usage,
});

test("batch text parses categories, names, multiline content and usage", () => {
  const text =
    "[金钱]\n## 加钱\ngive gold 1000\n\ngive gold 2000\n用法：按 ~ 打开控制台\n回车确认\n\n## 无敌\ngod\n[战斗]\n## 秒杀\nkill all\n";
  expect(parseCheatText(text)).toEqual([
    entry("金钱", "加钱", "give gold 1000\n\ngive gold 2000", "按 ~ 打开控制台\n回车确认"),
    entry("金钱", "无敌", "god"),
    entry("战斗", "秒杀", "kill all"),
  ]);
});

test("plain pasted text without markers becomes one entry per paragraph", () => {
  expect(parseCheatText("rosebud\r\n\r\n  motherlode\nsecond line\n\n")).toEqual([
    entry("", "", "rosebud"),
    entry("", "", "motherlode\nsecond line"),
  ]);
  expect(parseCheatText(" \n\n")).toEqual([]);
});

test("formatting and parsing round-trips even when content looks like markup", () => {
  const entries = [
    entry("金钱", "加钱", "## not a heading\n[not a category]\n用法：仍是内容\n\\backslash", "第一步\n\n第二步"),
    entry("", "", "& echo 不会被执行"),
    entry("战斗", "秒杀", "kill all"),
  ];
  expect(parseCheatText(formatCheatText(entries))).toEqual(entries);
});

test("applying a batch keeps untouched originals byte-for-byte, including CRLF", () => {
  const original = [entry("金钱", "加钱", "一\r\n二", "回车\r\n确认"), entry("", "无敌", "god")];
  const parsed = parseCheatText(formatCheatText(original).replace("god", "god mode"));
  const merged = applyBatch(original, parsed);
  expect(merged[0]).toEqual(original[0]);
  expect(merged[1].content).toBe("god mode");
});

test("copy text includes usage only when asked", () => {
  const value = entry("金钱", "加钱", "give gold\n1000", "控制台");
  expect(copyable(value, false)).toBe("give gold\n1000");
  expect(copyable(value, true)).toBe("加钱\ngive gold\n1000\n用法：控制台");
});

test("game suggestions are ranked but never limited to an exact title", () => {
  const games = [
    { id: 1, title: "Example Game" },
    { id: 2, title: "Example Game: Deluxe" },
    { id: 3, title: "其他" },
  ];
  expect(suggestGames(games, ["example  game", ""]).map((g) => g.id)).toEqual([1, 2]);
  expect(suggestGames(games, ["示例"])).toEqual([]);
  expect(suggestGames(games, ["Example Game (Steam).CT"]).map((g) => g.id)).toEqual([1]);
});

test("dropped file URLs become Windows paths the library reads", () => {
  expect(fileUriToPath("file:///C:/Games/Trainer%20X.CT")).toBe("C:\\Games\\Trainer X.CT");
  expect(fileUriToPath("file:///c:/a/b.zip")).toBe("c:\\a\\b.zip");
  expect(fileUriToPath("file://server/share/a.ct")).toBe("server\\share\\a.ct");
  expect(fileUriToPath("C:\\Games\\plain.ct")).toBe("C:\\Games\\plain.ct");
  expect(fileUriToPath("https://example.org/a.ct")).toBe("https://example.org/a.ct");
});
