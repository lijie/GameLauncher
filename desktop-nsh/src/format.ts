/**
 * Formatting and small pure helpers the library page shares. Kept free of
 * nsh views and native calls so they can be tested on their own.
 */

/** The date and time format the old page used (`lang="zh-CN"`, medium date and time). */
const playedDateFormat = new Intl.DateTimeFormat("zh-CN", { dateStyle: "medium", timeStyle: "medium" });

/** A timestamp as the page shows dates: medium date and time in `zh-CN`. */
export function formatDateTime(timestamp: number): string {
  return playedDateFormat.format(timestamp);
}

/** A play timestamp as the page shows it: the formatter's text, or `尚未游玩` when missing. */
export function formatPlayedTime(
  timestamp: number | null | undefined,
  format: (timestamp: number) => string = formatDateTime,
): string {
  return timestamp === null || timestamp === undefined ? "尚未游玩" : format(timestamp);
}

/** A played duration as `N 小时 M 分钟 S 秒`, leaving out zero units as the old page did. */
export function formatDuration(milliseconds: number): string {
  const hours = Math.floor(milliseconds / 3_600_000);
  const minutes = Math.floor(milliseconds / 60_000) % 60;
  const seconds = (milliseconds % 60_000) / 1_000;
  return [hours && hours + " 小时", minutes && minutes + " 分钟", seconds + " 秒"]
    .filter(Boolean)
    .join(" ");
}

/**
 * Splits the argument textarea into launch arguments, one per line. A final
 * newline is ignored, so an empty last line only survives as a second one.
 */
export function parseArguments(text: string): string[] {
  return text ? text.replace(/\n$/, "").split("\n") : [];
}

/** Shows launch arguments in the form's textarea, keeping a final empty argument. */
export function formatArguments(args: readonly string[]): string {
  return args.join("\n") + (args.at(-1) === "" ? "\n" : "");
}

/** Whether `title` holds every word of `query`, ignoring width and case (entry picker search). */
export function nameMatches(title: string, query: string): boolean {
  const name = title.normalize("NFKC").toLowerCase();
  const words = query.normalize("NFKC").toLowerCase().trim().split(/\s+/);
  return words.every((word) => name.includes(word));
}

/** The empty-library message for the current view and search. */
export function libraryEmptyText(archived: boolean, query: string): string {
  return query.trim()
    ? "没有匹配的游戏条目"
    : archived
      ? "没有已归档的游戏条目"
      : "游戏库为空";
}

/** The status line under the search field: the count, the empty states and the query. */
export function libraryStatus(count: number, archived: boolean, query: string): string {
  const trimmed = query.trim();
  const label = count
    ? String(count) + (archived ? " 个已归档条目" : " 个游戏条目")
    : libraryEmptyText(archived, trimmed);
  return trimmed ? "“" + trimmed + "” · " + label : label;
}
