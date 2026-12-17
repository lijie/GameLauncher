import { expect, test } from "nsh/test";
import {
  formatArguments,
  formatDuration,
  formatPlayedTime,
  libraryStatus,
  nameMatches,
  parseArguments,
} from "./format";

test("formatDuration shows hours, minutes and whole seconds as the old page did", () => {
  expect(formatDuration(0)).toBe("0 秒");
  expect(formatDuration(1_500)).toBe("1.5 秒");
  expect(formatDuration(60_000)).toBe("1 分钟 0 秒");
  expect(formatDuration(125_000)).toBe("2 分钟 5 秒");
  expect(formatDuration(3_600_000)).toBe("1 小时 0 秒");
  expect(formatDuration(7_384_000)).toBe("2 小时 3 分钟 4 秒");
});

test("formatPlayedTime says never played for a missing time", () => {
  expect(formatPlayedTime(null)).toBe("尚未游玩");
});

test("formatPlayedTime formats a timestamp with the given formatter", () => {
  const seen: number[] = [];
  const text = formatPlayedTime(1_700_000_000_000, (timestamp) => {
    seen.push(timestamp);
    return "at " + timestamp;
  });
  expect(text).toBe("at 1700000000000");
  expect(seen).toEqual([1_700_000_000_000]);
  expect(formatPlayedTime(0)).not.toBe("尚未游玩");
});

test("parseArguments splits lines and keeps a trailing empty argument", () => {
  expect(parseArguments("")).toEqual([]);
  expect(parseArguments("-windowed")).toEqual(["-windowed"]);
  expect(parseArguments("-a\n-b")).toEqual(["-a", "-b"]);
  expect(parseArguments("-a\n")).toEqual(["-a"]);
  expect(parseArguments("-a\n\n")).toEqual(["-a", ""]);
});

test("formatArguments round-trips the parsed argument list", () => {
  expect(formatArguments([])).toBe("");
  expect(formatArguments(["-windowed"])).toBe("-windowed");
  expect(formatArguments(["-a", "-b"])).toBe("-a\n-b");
  expect(formatArguments(["-a", ""])).toBe("-a\n\n");
  expect(parseArguments(formatArguments(["-a", ""]))).toEqual(["-a", ""]);
});

test("nameMatches needs every word of the query, ignoring width and case", () => {
  expect(nameMatches("Elden Ring", "elden")).toBe(true);
  expect(nameMatches("Elden Ring", "ring elden")).toBe(true);
  expect(nameMatches("Elden Ring", "elden  ring")).toBe(true);
  expect(nameMatches("Elden Ring", "dark")).toBe(false);
  expect(nameMatches("Ｅｌｄｅｎ Ring", "elden")).toBe(true);
  expect(nameMatches("游戏", "  ")).toBe(true);
});

test("libraryStatus counts entries, matches and empty states", () => {
  expect(libraryStatus(3, false, "")).toBe("3 个游戏条目");
  expect(libraryStatus(2, true, "")).toBe("2 个已归档条目");
  expect(libraryStatus(0, false, "")).toBe("游戏库为空");
  expect(libraryStatus(0, true, "")).toBe("没有已归档的游戏条目");
  expect(libraryStatus(1, false, " zelda ")).toBe("“zelda” · 1 个游戏条目");
  expect(libraryStatus(0, false, "zelda")).toBe("“zelda” · 没有匹配的游戏条目");
  expect(libraryStatus(0, true, "zelda")).toBe("“zelda” · 没有匹配的游戏条目");
});
