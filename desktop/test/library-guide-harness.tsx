import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import type { GameOverview } from "desktop-native";
import { LibraryPage } from "../src/library";
import type { LibraryApi } from "../src/library-api";
import { createFakeCheatsApi } from "./fake-cheats";
import { createFakeCoversApi } from "./fake-covers";
import { createFakeSavesApi } from "./fake-saves";

export interface LibraryGuideHarnessConfig {
  games?: GameOverview[];
  /** Updated overview returned after clicking `bump-guide-revision`. */
  nextGames?: GameOverview[];
  /** Updated overview returned after clicking `silent-guide-mutate` (simulates CLI import). */
  pollGames?: GameOverview[];
}

function createMockLibraryApi(initial: GameOverview[]): {
  api: LibraryApi;
  setGames: (next: GameOverview[]) => void;
} {
  let games = initial.map((game) => ({ ...game }));
  const find = (id: number) => {
    const game = games.find((entry) => entry.id === id);
    if (!game) throw new Error("missing game " + id);
    return game;
  };
  return {
    setGames: (next) => {
      games = next.map((game) => ({ ...game }));
    },
    api: {
      async libraryOverview() {
        return { entries: games.map((game) => ({ ...game })), measure_startup: false };
      },
      async games() {
        return {
          entries: games.map((game) => ({
            id: game.id,
            title: game.title,
            has_cover: game.has_cover,
            installed: game.installed,
          })),
          measure_startup: false,
        };
      },
      async gameDetails(id) {
        const game = find(id);
        return { title: game.title, has_cover: game.has_cover, installation: null };
      },
      async playStats() {
        return { first_played_unix_ms: null, last_played_unix_ms: null, total_played_ms: 0 };
      },
      async addGame() {
        throw new Error("unused");
      },
      async editGame() {
        throw new Error("unused");
      },
      async setArchived() {},
      async launchGame() {
        throw new Error("unused");
      },
      async choosePath() {
        return null;
      },
      async cheatPlan() {
        return { always: false, tool: null, reason: null };
      },
      async setCheatPreference() {
        return { always: false, tool: null, reason: null };
      },
      async cheatHistory() {
        return [];
      },
      async openCheatTool() {
        throw new Error("unused");
      },
    },
  };
}

const config = (host.params.config ?? {}) as LibraryGuideHarnessConfig;
const mock = createMockLibraryApi(config.games ?? []);
const cheatsApi = createFakeCheatsApi({});
const savesApi = createFakeSavesApi({});
const coversApi = createFakeCoversApi({});
const openedGuide = signal("");
const guideRevision = signal(0);

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <LibraryPage
      api={mock.api}
      cheatsApi={cheatsApi}
      savesApi={savesApi}
      coversApi={coversApi}
      onOpenGuide={(id) => openedGuide.set(String(id))}
      guideRevision={guideRevision}
    />
    <View testID="opened-guide">
      <Text>{openedGuide()}</Text>
    </View>
    <Button
      testID="bump-guide-revision"
      onPress={() => {
        if (config.nextGames) mock.setGames(config.nextGames);
        guideRevision.update((n) => n + 1);
      }}
    >
      <Text>bump</Text>
    </Button>
    <Button
      testID="silent-guide-mutate"
      onPress={() => {
        if (config.pollGames) mock.setGames(config.pollGames);
      }}
    >
      <Text>mutate</Text>
    </Button>
  </View>
));
