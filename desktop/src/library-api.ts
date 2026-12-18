import {
  type EntryDetails,
  type GameEdit,
  type GameList,
  type GameOverviewList,
  type GameSave,
  type Installation,
  type LaunchChoice,
  type LaunchOutcome,
  type OnlineCover,
  type PathKind,
  type PlayStats,
  type ToolRequest,
  type ToolStatus,
} from "desktop-native";
import type { CheatPlan, CheatSession } from "./cheats-api";
import { nativeDesktop } from "./desktop-client";

export type {
  EntryDetails,
  GameEdit,
  GameList,
  GameOverviewList,
  GameSave,
  Installation,
  LaunchChoice,
  LaunchOutcome,
  OnlineCover,
  PathKind,
  PlayStats,
  ToolRequest,
};

/** The library operations the page needs: the native library in the app, a stand-in in tests. */
export interface LibraryApi {
  libraryOverview(archived: boolean): Promise<GameOverviewList>;
  games(archived?: boolean | null, recent?: boolean | null): Promise<GameList>;
  gameDetails(id: number): Promise<EntryDetails>;
  playStats(id: number): Promise<PlayStats>;
  addGame(
    title: string,
    installation: Installation,
    cover?: string | null,
    onlineCover?: OnlineCover | null,
  ): Promise<GameSave>;
  editGame(id: number, edit: GameEdit, onlineCover?: OnlineCover | null): Promise<GameSave>;
  setArchived(id: number, archived: boolean): Promise<void>;
  launchGame(id: number, choice?: LaunchChoice | null, tool?: ToolRequest | null): Promise<LaunchOutcome>;
  choosePath(kind: PathKind): Promise<string | null>;
  /** How the play button launches a game on this device, and what a cheat launch opens. */
  cheatPlan(id: number): Promise<CheatPlan>;
  setCheatPreference(id: number, always: boolean): Promise<CheatPlan>;
  cheatHistory(id: number): Promise<CheatSession[]>;
  openCheatTool(id: number, tool: ToolRequest): Promise<ToolStatus>;
}

/** The game library in the data directory, opened the first time the page asks for it. */
export function createNativeLibraryApi(): LibraryApi {
  const open = nativeDesktop;
  return {
    libraryOverview: async (archived) => open().libraryOverview(archived),
    games: async (archived, recent) => open().games(archived ?? null, recent ?? null),
    gameDetails: async (id) => open().gameDetails(id),
    playStats: async (id) => open().playStats(id),
    addGame: async (title, installation, cover, onlineCover) =>
      open().addGame(title, installation, cover ?? null, onlineCover ?? null),
    editGame: async (id, edit, onlineCover) => open().editGame(id, edit, onlineCover ?? null),
    setArchived: async (id, archived) => {
      await open().setArchived(id, archived);
    },
    launchGame: async (id, choice, tool) => open().launchGame(id, choice ?? null, tool ?? null),
    choosePath: async (kind) => open().choosePath(kind),
    cheatPlan: async (id) => (await open().cheatPlan(id)) as CheatPlan,
    setCheatPreference: async (id, always) =>
      (await open().setCheatPreference(id, always)) as CheatPlan,
    cheatHistory: async (id) => (await open().cheatHistory(id)) as CheatSession[],
    openCheatTool: async (id, tool) => open().openCheatTool(id, tool),
  };
}

let native: LibraryApi | null = null;

/** The app's one native library API; the library opens on its first call. */
export function nativeLibraryApi(): LibraryApi {
  return (native ??= createNativeLibraryApi());
}
