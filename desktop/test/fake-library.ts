import { signal } from "nsh";
import type {
  Game,
  GameEdit,
  GameOverview,
  LaunchChoice,
  LaunchOutcome,
  OnlineCover,
  PathKind,
  ToolRequest,
} from "desktop-native";
import type { LibraryApi } from "../src/library-api";
import type { CheatPlan, CheatSession } from "../src/cheats-api";

/** A game entry the fake library starts with. */
export interface FakeGame {
  id: number;
  title: string;
  installed?: boolean;
  has_cover?: boolean;
  has_cheats?: boolean;
  liked?: boolean;
  guide_kind?: string | null;
  guide_total_nodes?: number | null;
  guide_completed_nodes?: number | null;
  archived?: boolean;
  added_unix_ms?: number | null;
  executable?: string;
  args?: string[];
  working_directory?: string | null;
  save_directory?: string | null;
}

export interface FakeStats {
  first_played_unix_ms?: number | null;
  last_played_unix_ms?: number | null;
  total_played_ms?: number;
}

/** A launch outcome: a real outcome, `"echo"` to report the choice made, `"error:<message>"` to reject, or a queue of outcomes. */
export type FakeLaunch = LaunchOutcome | "echo" | `error:${string}`;

/** The fake library's seed, given to the harness through `host.params.fakeLibrary`. */
export interface FakeLibraryConfig {
  games?: FakeGame[];
  stats?: Record<string, FakeStats>;
  /** Stats each game has once it was launched (a recorded session). */
  statsAfterLaunch?: Record<string, FakeStats>;
  paths?: Partial<Record<PathKind, string | null>>;
  launch?: Record<string, FakeLaunch | FakeLaunch[]>;
  /** Cheat launch plans by game id (default: no tool, no reason). */
  cheatPlans?: Record<string, CheatPlan>;
  /** When true, `cheatPlan` waits until `releaseCheatPlan()` is called. */
  cheatPlanDelayed?: boolean;
  cheatHistory?: Record<string, CheatSession[]>;
  /** When set, saving with an online cover fails with this message. */
  coverDownloadFailed?: string;
  /** When set, `setLiked` rejects with this message. */
  likeError?: string;
  /** When true, `setLiked` waits until `releaseLike()` is called. */
  likeDelayed?: boolean;
}

function describeChoice(choice: LaunchChoice | null | undefined, tool: ToolRequest | null | undefined): string {
  let text: string;
  if (!choice) text = "none";
  else if (choice.kind === "share_local") text = "share_local:" + (choice.seen_heads ?? []).join(",");
  else if (choice.kind === "share_version") {
    text = "share_version:" + choice.version + ":" + (choice.seen_heads ?? []).join(",");
  } else if (choice.kind === "restore") text = "restore:" + choice.source + ":" + choice.version;
  else text = choice.kind;
  return tool ? text + " tool:" + tool.resource + ":" + tool.version : text;
}

/** An in-memory library for UI tests, driven by the harness's launch parameters. */
export function createFakeLibraryApi(
  input: FakeLibraryConfig,
  shared?: { cheatPlans?: Record<string, CheatPlan> },
): LibraryApi & {
  calls: () => string;
  releaseCheatPlan: () => void;
  releaseLike: () => void;
  setHasCheats: (id: number, hasCheats: boolean) => void;
} {
  const log = signal("");
  const pendingPlanReleases: (() => void)[] = [];
  const pendingLikeReleases: (() => void)[] = [];
  const record = (entry: string) => log.set(log() === "" ? entry : log() + "|" + entry);
  const describeCover = (cover?: string | null, online?: OnlineCover | null): string => {
    if (online) return "online:" + online.url + "@" + (online.automatic ? "auto" : "manual");
    if (cover) return "local:" + cover;
    return "none";
  };
  const games: FakeGame[] = (input.games ?? []).map((game) => ({ ...game }));
  const queues = new Map<number, FakeLaunch[]>();
  for (const [id, value] of Object.entries(input.launch ?? {})) {
    queues.set(Number(id), Array.isArray(value) ? [...value] : [value]);
  }
  const stats: Record<string, FakeStats> = { ...(input.stats ?? {}) };
  const plans: Record<string, CheatPlan> = shared?.cheatPlans ?? { ...(input.cheatPlans ?? {}) };
  const history: Record<string, CheatSession[]> = { ...(input.cheatHistory ?? {}) };

  const toGame = (game: FakeGame): Game => ({
    id: game.id,
    title: game.title,
    has_cover: Boolean(game.has_cover),
    installed: Boolean(game.installed),
  });
  const toOverview = (game: FakeGame): GameOverview => ({
    ...toGame(game),
    added_unix_ms: game.added_unix_ms ?? null,
    has_cheats: Boolean(game.has_cheats),
    liked: Boolean(game.liked),
    ...(game.guide_kind !== undefined ? { guide_kind: game.guide_kind } : {}),
    ...(game.guide_total_nodes !== undefined ? { guide_total_nodes: game.guide_total_nodes } : {}),
    ...(game.guide_completed_nodes !== undefined
      ? { guide_completed_nodes: game.guide_completed_nodes }
      : {}),
  });
  const find = (id: number): FakeGame => {
    const game = games.find((entry) => entry.id === id);
    if (!game) throw new Error("找不到游戏条目 " + id);
    return game;
  };

  return {
    calls: () => log(),
    releaseCheatPlan: () => {
      const list = pendingPlanReleases.splice(0);
      for (const resolve of list) resolve();
    },
    releaseLike: () => {
      const list = pendingLikeReleases.splice(0);
      for (const resolve of list) resolve();
    },
    setHasCheats: (id, hasCheats) => {
      find(id).has_cheats = hasCheats;
    },
    async libraryOverview(archived) {
      return {
        entries: games.filter((game) => Boolean(game.archived) === archived).map(toOverview),
        measure_startup: false,
      };
    },
    async games(archived) {
      return {
        entries: games
          .filter((game) => Boolean(game.archived) === Boolean(archived ?? false))
          .map(toGame),
        measure_startup: false,
      };
    },
    async gameDetails(id) {
      const game = find(id);
      return {
        title: game.title,
        has_cover: Boolean(game.has_cover),
        installation:
          game.installed === false
            ? null
            : {
                executable: game.executable ?? "C:\\Games\\" + game.title + "\\game.exe",
                args: game.args ? [...game.args] : [],
                working_directory: game.working_directory ?? null,
                save_directory: game.save_directory ?? null,
              },
      };
    },
    async playStats(id) {
      const entry = stats[String(id)] ?? {};
      return {
        first_played_unix_ms: entry.first_played_unix_ms ?? null,
        last_played_unix_ms: entry.last_played_unix_ms ?? null,
        total_played_ms: entry.total_played_ms ?? 0,
      };
    },
    async addGame(title, installation, cover, onlineCover) {
      record("addGame:" + title + ":" + describeCover(cover, onlineCover));
      if (input.coverDownloadFailed && onlineCover) {
        return { status: "cover_download_failed", message: input.coverDownloadFailed };
      }
      const id = Math.max(0, ...games.map((game) => game.id)) + 1;
      games.push({
        id,
        title,
        installed: true,
        has_cover: Boolean(cover || onlineCover),
        archived: false,
        added_unix_ms: 1_700_000_000_000,
        executable: installation.executable,
        args: [...installation.args],
        working_directory: installation.working_directory ?? null,
        save_directory: installation.save_directory ?? null,
      });
      return { status: "saved", game: toGame(find(id)), cover_warning: false };
    },
    async editGame(id, edit: GameEdit, onlineCover?: OnlineCover | null) {
      record(
        "editGame:" +
          id +
          ":" +
          describeCover(
            edit.cover?.kind === "set" ? edit.cover.path : null,
            onlineCover,
          ) +
          ":cover=" +
          (edit.cover?.kind ?? "unchanged"),
      );
      if (input.coverDownloadFailed && onlineCover) {
        return { status: "cover_download_failed", message: input.coverDownloadFailed };
      }
      const game = find(id);
      if (edit.title !== undefined && edit.title !== null) game.title = edit.title;
      if (edit.executable !== undefined && edit.executable !== null) game.executable = edit.executable;
      if (edit.args !== undefined && edit.args !== null) game.args = [...edit.args];
      if (edit.working_directory) {
        game.working_directory =
          edit.working_directory.kind === "set" ? edit.working_directory.path : null;
      }
      if (edit.save_directory) {
        game.save_directory = edit.save_directory.kind === "set" ? edit.save_directory.path : null;
      }
      if (onlineCover) game.has_cover = true;
      else if (edit.cover) game.has_cover = edit.cover.kind === "set";
      if (game.executable !== undefined) game.installed = true;
      return { status: "saved", game: toGame(game), cover_warning: false };
    },
    async setArchived(id, archived) {
      find(id).archived = archived;
    },
    async setLiked(id, liked) {
      record("setLiked:" + id + ":" + liked);
      if (input.likeDelayed) {
        await new Promise<void>((resolve) => {
          pendingLikeReleases.push(resolve);
        });
      }
      if (input.likeError) throw new Error(input.likeError);
      find(id).liked = liked;
    },
    async launchGame(id, choice, tool) {
      const game = find(id);
      if (input.statsAfterLaunch?.[String(game.id)]) {
        stats[String(game.id)] = input.statsAfterLaunch[String(game.id)];
      }
      const queue = queues.get(game.id);
      const next = queue && queue.length ? (queue.length > 1 ? queue.shift()! : queue[0]) : undefined;
      if (typeof next === "string" && next.startsWith("error:")) throw new Error(next.slice("error:".length));
      if (next === "echo") {
        return {
          status: "launched",
          session_id: 1,
          game_pid: 2,
          worker_pid: 3,
          save_notice: "choice " + describeChoice(choice, tool),
          tools: [],
        };
      }
      if (typeof next === "string") throw new Error("unknown fake launch " + next);
      if (next) return next;
      return { status: "launched", session_id: 1, game_pid: 2, worker_pid: 3, tools: [] };
    },
    async choosePath(kind) {
      return input.paths?.[kind] ?? null;
    },
    async cheatPlan(id) {
      if (input.cheatPlanDelayed) {
        await new Promise<void>((resolve) => {
          pendingPlanReleases.push(resolve);
        });
      }
      return plans[String(id)] ?? { always: false, tool: null, reason: null };
    },
    async cheatHistory(id) {
      return history[String(id)] ?? [];
    },
    async openCheatTool(id, tool) {
      return {
        resource: tool.resource,
        version: tool.version,
        name: "默认表",
        timing: null,
        state: "opened",
      };
    },
  };
}
