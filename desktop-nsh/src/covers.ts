/**
 * Pure logic of online cover lookup and the game form's cover picker, ported
 * from `ui/online-covers.ts` (title matching, labels, preview and failure text).
 */
import type { GameMatch, Grid } from "desktop-native";

export type { GameMatch, Grid };

/** What the form will save for a game's cover. */
export type CoverSelection =
  | { kind: "original" }
  | { kind: "cleared" }
  | { kind: "local"; path: string }
  | { kind: "online"; grid: Grid; automatic: boolean };

/** Whether online cover lookup is usable. */
export type CoverConfiguration = "checking" | "ready" | "missing" | "invalid";

/** Which form opened the cover controls. */
export type CoverMode = "add" | "edit" | "reuse";

/** The `onlineCover` payload sent to `addGame`/`editGame`. */
export interface OnlineCoverChoice {
  url: string;
  automatic: boolean;
}

/** The title comparison key: NFC, trimmed, single spaces, lower case. */
export function normalizedTitle(title: string): string {
  return title.normalize("NFC").trim().replace(/\s+/g, " ").toLowerCase();
}

/** The one exact title match, if the search has exactly one. */
export function exactMatch(query: string, matches: readonly GameMatch[]): GameMatch | undefined {
  const wanted = normalizedTitle(query);
  const exact = matches.filter((game) => normalizedTitle(game.name) === wanted);
  return exact.length === 1 ? exact[0] : undefined;
}

/** A match's label: its name, and its release year when known. */
export function gameLabel(game: GameMatch): string {
  if (!game.release_date || game.release_date < 0) return game.name;
  const year = new Date(game.release_date * 1000).getUTCFullYear();
  return Number.isFinite(year) ? `${game.name}（${year}）` : game.name;
}

/** The cover path field's text (a local file's path, else empty). */
export function coverPathText(selection: CoverSelection): string {
  return selection.kind === "local" ? selection.path : "";
}

/** The image previewed for the current selection, if any. */
export function coverPreviewSource(
  selection: CoverSelection,
  originalCover: string | undefined,
): string | undefined {
  if (selection.kind === "online") return selection.grid.thumb;
  if (selection.kind === "original") return originalCover;
  return undefined;
}

/** The cover path field's placeholder. */
export function coverPlaceholder(selection: CoverSelection, originalHasCover: boolean): string {
  if (selection.kind === "online") return selection.automatic ? "推荐封面" : "已选择在线封面";
  return selection.kind === "original" && originalHasCover ? "已设置封面" : "未设置封面";
}

/** Whether the remove-cover button is shown; an existing cover does not wait for its preview. */
export function coverRemovable(
  selection: CoverSelection,
  mode: CoverMode,
  originalHasCover: boolean,
): boolean {
  if (mode === "reuse") return false;
  if (selection.kind === "online") return true;
  if (selection.kind === "local") return selection.path !== "";
  if (selection.kind === "cleared") return false;
  return mode === "edit" && originalHasCover;
}

/** The find-cover button's label. */
export function findCoverLabel(
  configuration: CoverConfiguration,
  selection: CoverSelection,
): string {
  if (configuration === "missing" || configuration === "invalid") return "配置在线封面";
  return selection.kind === "online" ? "更多封面" : "在线找封面";
}

/** The notice after an automatic title search found no single exact match. */
export function autoSearchNotice(matches: readonly GameMatch[]): string {
  return matches.length ? "打开在线查找，确认是哪一款游戏。" : "未找到匹配游戏，可换个搜索词试试。";
}

export interface LookupFailure {
  kind: "configuration" | "request";
  message: string;
}

/** Reads a lookup rejection into its kind and player-facing message. */
export function lookupFailure(error: unknown): LookupFailure {
  if (
    error !== null &&
    typeof error === "object" &&
    "message" in error &&
    typeof (error as { message?: unknown }).message === "string"
  ) {
    const kind =
      (error as { kind?: unknown }).kind === "configuration" ? "configuration" : "request";
    return { kind, message: (error as { message: string }).message };
  }
  if (typeof error === "string") return { kind: "request", message: error };
  return { kind: "request", message: "无法查找在线封面，请重试" };
}

/** The payload saved for an online selection, or `null` for other selections. */
export function onlineCoverChoice(selection: CoverSelection): OnlineCoverChoice | null {
  return selection.kind === "online"
    ? { url: selection.grid.url, automatic: selection.automatic }
    : null;
}
