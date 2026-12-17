import {
  Desktop,
  type EntryDetails,
  type GameEdit,
  type GameList,
  type GameOverviewList,
  type GameSave,
  type Installation,
  type LaunchChoice,
  type LaunchOutcome,
  type PathKind,
  type PlayStats,
  type ToolRequest,
} from "desktop-native";

export type {
  EntryDetails,
  GameEdit,
  GameList,
  GameOverviewList,
  GameSave,
  Installation,
  LaunchChoice,
  LaunchOutcome,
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
  addGame(title: string, installation: Installation, cover?: string | null): Promise<GameSave>;
  editGame(id: number, edit: GameEdit): Promise<GameSave>;
  setArchived(id: number, archived: boolean): Promise<void>;
  launchGame(id: number, choice?: LaunchChoice | null, tool?: ToolRequest | null): Promise<LaunchOutcome>;
  choosePath(kind: PathKind): Promise<string | null>;
}

/** The game library in the data directory, opened the first time the page asks for it. */
export function createNativeLibraryApi(): LibraryApi {
  let desktop: Desktop | null = null;
  const open = (): Desktop => (desktop ??= new Desktop());
  return {
    libraryOverview: async (archived) => open().libraryOverview(archived),
    games: async (archived, recent) => open().games(archived ?? null, recent ?? null),
    gameDetails: async (id) => open().gameDetails(id),
    playStats: async (id) => open().playStats(id),
    addGame: async (title, installation, cover) => open().addGame(title, installation, cover ?? null),
    editGame: async (id, edit) => open().editGame(id, edit),
    setArchived: async (id, archived) => {
      await open().setArchived(id, archived);
    },
    launchGame: async (id, choice, tool) => open().launchGame(id, choice ?? null, tool ?? null),
    choosePath: async (kind) => open().choosePath(kind),
  };
}

let native: LibraryApi | null = null;

/** The app's one native library API; the library opens on its first call. */
export function nativeLibraryApi(): LibraryApi {
  return (native ??= createNativeLibraryApi());
}
