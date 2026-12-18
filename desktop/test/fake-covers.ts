import { signal } from "nsh";
import type { GameMatch, Grid } from "desktop-native";
import type { CoversApi } from "../src/covers-api";

/** Failure messages for the fake's commands, by command. */
export interface FakeCoversErrors {
  coverConfigured?: string;
  configureCoverKey?: string;
  openCoverKeyPage?: string;
  searchCoverGames?: string;
  coverGrids?: string;
  coverImage?: string;
}

/** The fake covers core's seed, given to the harness through `host.params.fakeCovers`. */
export interface FakeCoversConfig {
  /** Whether an API key is stored (default false). */
  configured?: boolean;
  /** Search results by exact search term. */
  matches?: Record<string, GameMatch[]>;
  /** Covers by SteamGridDB game id. */
  grids?: Record<string, Grid[]>;
  /** Stored cover data URLs by library game id. */
  images?: Record<string, string>;
  /** The `kind` lookup failures carry (default `"configuration"`). */
  lookupErrorKind?: "configuration" | "request";
  errors?: FakeCoversErrors;
}

/** An in-memory online-cover core for UI tests, driven by the harness's launch parameters. */
export function createFakeCoversApi(
  config: FakeCoversConfig,
): CoversApi & { calls: () => string } {
  const log = signal("");
  const record = (entry: string) => log.set(log() === "" ? entry : log() + "|" + entry);
  let configured = Boolean(config.configured);
  const lookupError = (message: string): Error =>
    Object.assign(new Error(message), { kind: config.lookupErrorKind ?? "configuration" });
  return {
    calls: () => log(),
    async coverConfigured() {
      record("coverConfigured");
      if (config.errors?.coverConfigured) throw new Error(config.errors.coverConfigured);
      return configured;
    },
    async configureCoverKey(key) {
      record("configureCoverKey:" + String(key));
      if (config.errors?.configureCoverKey) throw new Error(config.errors.configureCoverKey);
      configured = key !== null;
    },
    async openCoverKeyPage() {
      record("openCoverKeyPage");
      if (config.errors?.openCoverKeyPage) throw new Error(config.errors.openCoverKeyPage);
    },
    async searchCoverGames(title) {
      record("searchCoverGames:" + title);
      if (config.errors?.searchCoverGames) throw lookupError(config.errors.searchCoverGames);
      return [...(config.matches?.[title] ?? [])];
    },
    async coverGrids(gameId) {
      record("coverGrids:" + gameId);
      if (config.errors?.coverGrids) throw lookupError(config.errors.coverGrids);
      return [...(config.grids?.[String(gameId)] ?? [])];
    },
    async coverImage(id) {
      record("coverImage:" + id);
      if (config.errors?.coverImage) throw new Error(config.errors.coverImage);
      return config.images?.[String(id)] ?? null;
    },
  };
}
