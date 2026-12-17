import type { GameMatch, Grid } from "desktop-native";
import { nativeDesktop } from "./desktop-client";

export type { GameMatch, Grid };

/** The cover lookup, key and local cover image operations the UI needs. */
export interface CoversApi {
  /** Whether a SteamGridDB API key is stored on this machine. */
  coverConfigured(): Promise<boolean>;
  /** Stores the key, or clears it when `null`. */
  configureCoverKey(key: string | null): Promise<void>;
  /** Opens the SteamGridDB API settings page in the browser. */
  openCoverKeyPage(): Promise<void>;
  /** Searches SteamGridDB games by title. */
  searchCoverGames(title: string): Promise<GameMatch[]>;
  /** Portrait covers of a SteamGridDB game. */
  coverGrids(gameId: number): Promise<Grid[]>;
  /** A game's stored cover as a data URL, or `null` when it has none. */
  coverImage(id: number): Promise<string | null>;
}

/** The part of `Desktop` the covers API calls, so its mapping can be tested with a stand-in. */
export type CoversClient = Pick<
  ReturnType<typeof nativeDesktop>,
  | "coverConfigured"
  | "configureCoverKey"
  | "openCoverKeyPage"
  | "searchCoverGames"
  | "coverGrids"
  | "coverImage"
>;

/** Maps each covers API call onto the native `Desktop` method with the same name. */
export function createCoversApi(client: () => CoversClient = nativeDesktop): CoversApi {
  const desktop = () => client();
  return {
    coverConfigured: async () => desktop().coverConfigured(),
    configureCoverKey: async (key) => {
      desktop().configureCoverKey(key);
    },
    openCoverKeyPage: async () => {
      desktop().openCoverKeyPage();
    },
    searchCoverGames: async (title) => desktop().searchCoverGames(title),
    coverGrids: async (gameId) => desktop().coverGrids(gameId),
    coverImage: async (id) => desktop().coverImage(id),
  };
}

let native: CoversApi | null = null;

/** The app's one native covers API; the library opens on its first call. */
export function nativeCoversApi(): CoversApi {
  return (native ??= createCoversApi());
}
