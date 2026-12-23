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

/** Independent filter toggles combined with AND logic on the library page. */
export interface LibraryFilters {
  installed: boolean;
  hasCheats: boolean;
  hasGuide: boolean;
  liked: boolean;
}

/** Default library filter state with all toggles unchecked. */
export const EMPTY_LIBRARY_FILTERS: Readonly<LibraryFilters> = {
  installed: false,
  hasCheats: false,
  hasGuide: false,
  liked: false,
};

/** Labels for the currently active library filters in display order. */
export function activeFilterLabels(filters?: Partial<LibraryFilters>): string[] {
  const labels: string[] = [];
  if (filters?.installed) labels.push("本机已安装");
  if (filters?.hasCheats) labels.push("已配置金手指");
  if (filters?.hasGuide) labels.push("已有攻略");
  if (filters?.liked) labels.push("收藏");
  return labels;
}

/** Whether at least one library filter toggle is enabled. */
export function hasActiveFilters(filters?: Partial<LibraryFilters>): boolean {
  return Boolean(filters?.installed || filters?.hasCheats || filters?.hasGuide || filters?.liked);
}

/**
 * Filters library overview entries by title substring and active filter toggles using AND logic.
 * Guides match only exact `walkthrough` or `reference` kinds to stay aligned with `guideSummary`.
 */
export function filterLibraryEntries<
  T extends {
    title: string;
    installed: boolean;
    has_cheats: boolean;
    liked?: boolean;
    guide_kind?: string | null;
  },
>(entries: readonly T[], text: string, filters?: Partial<LibraryFilters>): T[] {
  const query = text.trim().toLowerCase();
  const requireInstalled = Boolean(filters?.installed);
  const requireCheats = Boolean(filters?.hasCheats);
  const requireGuide = Boolean(filters?.hasGuide);
  const requireLiked = Boolean(filters?.liked);
  return entries.filter((game) => {
    if (query && !game.title.toLowerCase().includes(query)) return false;
    if (requireInstalled && !game.installed) return false;
    if (requireCheats && !game.has_cheats) return false;
    if (requireGuide && game.guide_kind !== "walkthrough" && game.guide_kind !== "reference") {
      return false;
    }
    if (requireLiked && !game.liked) return false;
    return true;
  });
}

/** The empty-library message for the current view, search and active filters. */
export function libraryEmptyText(
  archived: boolean,
  query: string,
  filters?: Partial<LibraryFilters>,
): string {
  return query.trim() || hasActiveFilters(filters)
    ? "没有匹配的游戏条目"
    : archived
      ? "没有已归档的游戏条目"
      : "游戏库为空";
}

/** The status line under the search field: the count, the empty states, active filters and the query. */
export function libraryStatus(
  count: number,
  archived: boolean,
  query: string,
  filters?: Partial<LibraryFilters>,
): string {
  const trimmed = query.trim();
  const active = activeFilterLabels(filters);
  const label = count
    ? String(count) + (archived ? " 个已归档条目" : " 个游戏条目")
    : libraryEmptyText(archived, trimmed, filters);
  const parts: string[] = [];
  if (trimmed) parts.push("“" + trimmed + "”");
  if (active.length) parts.push(active.join("、"));
  parts.push(label);
  return parts.join(" · ");
}
