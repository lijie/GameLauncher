import { signal } from "nsh";
import type { PathKind, ToolStatus } from "desktop-native";
import { idleView, type RunView } from "../src/agent-run";
import type {
  AgentSuggestion,
  AgentTemplate,
  Catalog,
  Change,
  CheatEngine,
  CheatPlan,
  CheatSession,
  CheatsApi,
  ExportDone,
  ExportScope,
  ImportRequest,
  Migrated,
  Preview,
  PromptsAnswer,
  Revision,
  Source,
  ToolCheck,
  TrustReview,
} from "../src/cheats-api";
import type { Entry, Fields, Item, PromptItem, Version } from "../src/cheats-api";
import type { FavoriteAuthor } from "../src/cheat-library";
import type { TextEntry } from "../src/cheat-import";

/** A catalog with the given resources and games. */
export const catalogOf = (
  resources: Catalog["resources"],
  games: Catalog["games"] = [],
): Catalog => ({
  games,
  resources,
});

/** A text entry fixture. */
export const textEntry = (content: string, name = "", category = "", usage = ""): TextEntry => ({
  name,
  category,
  content,
  usage,
});

/** A resource version fixture with sensible defaults. */
export function cheatVersion(id: string, overrides: Partial<Version["data"]> = {}): Version {
  return {
    id,
    data: {
      release: "1.0",
      imported_metadata: null,
      game_name: "",
      game_version: "",
      channel: "",
      evidence: "",
      instructions: "",
      features: [],
      entries: [],
      files: [],
      personal: false,
      parent_id: null,
      ...overrides,
    },
  };
}

/** A catalog resource fixture; `metadata` is merged over the defaults. */
export function cheatResource(id: string, overrides: Partial<Omit<Item, "metadata">> & { metadata?: Partial<Item["metadata"]> } = {}): Item {
  const { metadata, ...rest } = overrides;
  return {
    id,
    entry_id: null,
    metadata: {
      name: id,
      kind: "link",
      author: "作者",
      author_url: "",
      source_url: "https://example.org/" + id,
      notes: "",
      tags: [],
      ...metadata,
    },
    versions: [],
    timing: null,
    ...rest,
  };
}

/** A catalog game fixture. */
export function cheatGame(id: number, title: string, overrides: Partial<Entry> = {}): Entry {
  return {
    id,
    title,
    archived: false,
    entry_id: "entry-" + id,
    defaults: { shared: null, local: null },
    ...overrides,
  };
}

export interface FakeCheatsConfig {
  catalog?: Catalog;
  paths?: Partial<Record<PathKind, string | null>>;
  engine?: CheatEngine;
  /** Preview by `source.url ?? source.path`. */
  previews?: Record<string, Preview>;
  prompts?: PromptsAnswer;
  trust?: TrustReview;
  toolCheck?: ToolCheck;
  exportDone?: ExportDone;
  migrated?: Migrated;
  inspect?: boolean;
  sessions?: Record<string, CheatSession[]>;
  /** Cheat launch plans by game id (default: no tool, no reason). */
  cheatPlans?: Record<string, CheatPlan>;
  /** When set, `cheatPlan` rejects with this error message. */
  cheatPlanError?: string;
  /** When set, `setCheatPreference` rejects with this error message. */
  cheatPreferenceError?: string;
  /** Game ids whose `cheatPlan` waits until `releaseCheatPlan()` is called. */
  cheatPlanDelayedGames?: number[];
  /** When true, `setCheatPreference` waits until `releaseCheatPreference()` is called. */
  cheatPreferenceDelayed?: boolean;
  agentTemplate?: AgentTemplate;
  agentSuggestions?: AgentSuggestion[];
  /** The run state `agentView` returns until an action changes it. */
  agentView?: RunView;
  agentPrepared?: Partial<RunView>;
  agentStarted?: Partial<RunView>;
  agentCancelled?: Partial<RunView>;
}

/** A run state with nothing prepared. */
export function idleRunView(over: Partial<RunView> = {}): RunView {
  return idleView({ template: "find-game-cheats", ...over });
}

const defaultFields = (fields: Record<string, string>): Fields => ({
  gameNameZh: fields["gameNameZh"] ?? "游戏",
  gameName: fields["gameName"] ?? "Game",
  channel: fields["channel"] ?? "Steam",
  platform: fields["platform"] ?? "Windows",
  exeName: fields["exeName"] ?? "game.exe",
  gameVersion: fields["gameVersion"] ?? "1.0",
  resources: fields["resources"] ?? "已有资源",
  preferences: fields["preferences"] ?? "偏好",
  missingGames: fields["missingGames"] ?? "",
  directory: fields["directory"] ?? "",
});

const defaultTrust: TrustReview = {
  author: "作者",
  author_url: "",
  source_url: "https://example.org",
  fingerprint: "0123456789abcdef0123456789abcdef",
  entry: "T.CT",
  files: ["T.CT"],
  trusted: false,
};

const defaultEngine: CheatEngine = {
  state: "detected",
  engine: "C:\\Program Files\\Cheat Engine\\cheatengine-x86_64.exe",
  engine_version: "7.5",
  entry: null,
  entry_version: null,
  configured: null,
};

const defaultMigrated: Migrated = {
  scope: "library",
  resources: [{ id: "r-new", name: "迁移资源", status: "new", added_versions: 1 }],
  games: [],
  defaults: 0,
  kept_defaults: 0,
  authors: 0,
  files: 1,
};

export type FakeCheatsApi = CheatsApi & {
  cheatPlanCalls: () => number;
  releaseCheatPlan: () => void;
  releaseCheatPreference: () => void;
};

/** An in-memory cheat library for UI tests. Every change is applied to the catalog the page reads. */
export function createFakeCheatsApi(
  input: FakeCheatsConfig,
  shared?: { cheatPlans?: Record<string, CheatPlan> },
): FakeCheatsApi {
  const planCalls = signal(0);
  const delayedPlanGames = new Set(input.cheatPlanDelayedGames ?? []);
  const pendingPlanReleases: (() => void)[] = [];
  const pendingPrefReleases: (() => void)[] = [];
  const catalog: Catalog = JSON.parse(
    JSON.stringify(input.catalog ?? { games: [], resources: [] }),
  ) as Catalog;
  const removed = new Map<string, Item>();
  const previews = input.previews ?? {};
  let trusted = input.trust?.trusted ?? false;
  let engine: CheatEngine = { ...(input.engine ?? defaultEngine) };
  let imported = 0;
  let agentTemplate: AgentTemplate = input.agentTemplate ?? {
    command: "codex exec --skip-git-repo-check -",
    example: true,
  };
  let agentRun: RunView = input.agentView ?? idleRunView();

  const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;
  const plans: Record<string, CheatPlan> = shared?.cheatPlans ?? clone(input.cheatPlans ?? {});
  const findResource = (version: string) =>
    catalog.resources.find((item) => item.versions.some((v) => v.id === version));
  const entryOf = (game: number | null) =>
    game === null ? null : catalog.games.find((g) => g.id === game)?.entry_id ?? null;

  async function changeCheat(change: Change): Promise<void> {
    switch (change.kind) {
      case "default": {
        const game = catalog.games.find((g) => g.id === change.game);
        if (game) {
          game.defaults[change.scope] = change.version;
          const key = String(change.game);
          const always = plans[key]?.always ?? false;
          const effective = game.defaults.local ?? game.defaults.shared;
          if (!effective) {
            plans[key] = { always, tool: null, reason: "尚未设置默认金手指，请在管理中为此游戏选择默认版本" };
          } else {
            const item = findResource(effective);
            if (item && (item.metadata.kind === "ct" || item.metadata.kind === "trainer")) {
              plans[key] = {
                always,
                tool: {
                  resource: item.id,
                  version: effective,
                  name: item.metadata.name,
                  kind: item.metadata.kind,
                  timing: item.timing ?? { mode: "after_game" },
                },
                reason: null,
              };
            } else if (item?.metadata.kind === "text") {
              plans[key] = { always, tool: null, reason: "默认资源是文本秘籍，只能查看和复制" };
            } else {
              plans[key] = { always, tool: null, reason: "默认资源仅有链接，没有可打开的文件" };
            }
          }
        }
        break;
      }
      case "associate": {
        const item = catalog.resources.find((r) => r.id === change.resource);
        if (item) item.entry_id = entryOf(change.game);
        break;
      }
      case "source": {
        const item = catalog.resources.find((r) => r.id === change.resource);
        if (item) item.metadata.source_url = change.url;
        break;
      }
      case "add": {
        const id = "link-" + (++imported);
        catalog.resources.push(
          cheatResource(id, {
            entry_id: entryOf(change.game),
            metadata: {
              name: change.name,
              kind: "link",
              author: "",
              source_url: change.url,
            },
          }),
        );
        break;
      }
      case "new_text": {
        const id = "text-" + (++imported);
        catalog.resources.push(
          cheatResource(id, {
            entry_id: entryOf(change.game),
            metadata: { name: change.name, kind: "text", author: "", source_url: "" },
            versions: [cheatVersion("v-" + id, { entries: change.entries })],
          }),
        );
        break;
      }
      case "edit_text": {
        const item = catalog.resources.find((r) => r.id === change.resource);
        if (item) {
          item.versions.push(
            cheatVersion("edit-" + item.versions.length, {
              entries: change.entries,
              parent_id: change.parent,
              personal: true,
            }),
          );
        }
        break;
      }
      case "timing": {
        const item = catalog.resources.find((r) => r.id === change.resource);
        if (item) item.timing = change.timing;
        break;
      }
      case "notes": {
        const item = findResource(change.version);
        const version = item?.versions.find((v) => v.id === change.version);
        if (version) {
          version.data.instructions = change.instructions;
          version.data.features = change.features;
        }
        break;
      }
      case "delete": {
        const index = catalog.resources.findIndex((r) => r.id === change.resource);
        if (index >= 0) {
          const [item] = catalog.resources.splice(index, 1);
          removed.set(item.id, item);
          catalog.trash = catalog.trash ?? [];
          catalog.trash.unshift({
            id: item.id,
            entry_id: item.entry_id,
            metadata: item.metadata,
            deleted_unix_ms: 1_700_000_000_000,
            expires_unix_ms: 1_700_000_000_000 + 30 * 24 * 60 * 60 * 1000,
          });
        }
        break;
      }
      case "restore": {
        const index = (catalog.trash ?? []).findIndex((t) => t.id === change.resource);
        if (index >= 0) {
          const [trashed] = catalog.trash!.splice(index, 1);
          const item = removed.get(trashed.id) ?? cheatResource(trashed.id, { metadata: trashed.metadata, entry_id: trashed.entry_id });
          removed.delete(trashed.id);
          catalog.resources.push(item);
        }
        break;
      }
      case "purge": {
        catalog.trash = (catalog.trash ?? []).filter((t) => t.id !== change.resource);
        break;
      }
      case "trash_days": {
        catalog.trash_days = change.days;
        break;
      }
      case "resolve": {
        const matches = (c: { record: string; path: string }) =>
          !(c.record === change.record && c.path === change.path);
        for (const item of catalog.resources) item.conflicts = (item.conflicts ?? []).filter(matches);
        for (const game of catalog.games) game.conflicts = (game.conflicts ?? []).filter(matches);
        break;
      }
      case "compatibility": {
        const item = findResource(change.version);
        if (item) {
          item.compatibility = item.compatibility ?? {};
          item.compatibility[change.version] = change.state
            ? { state: change.state }
            : { state: "unverified" };
        }
        break;
      }
      case "favorite_author": {
        const authors: FavoriteAuthor[] = catalog.authors ?? [];
        authors.push({
          id: String(authors.length),
          name: change.name,
          homepage: change.homepage,
          website: "",
          rating: 0,
          notes: "",
          position: authors.length,
          count: 0,
        });
        catalog.authors = authors;
        break;
      }
      case "edit_author": {
        const author = (catalog.authors ?? []).find((a) => a.id === change.id);
        if (author) {
          author.website = change.website;
          author.rating = change.rating;
          author.notes = change.notes;
        }
        break;
      }
      case "remove_author": {
        catalog.authors = (catalog.authors ?? []).filter((a) => a.id !== change.id);
        break;
      }
      case "move_author": {
        const list = catalog.authors ?? [];
        const from = list.findIndex((a) => a.id === change.id);
        const to = from + (change.direction < 0 ? -1 : 1);
        if (from >= 0 && to >= 0 && to < list.length) {
          const [author] = list.splice(from, 1);
          list.splice(to, 0, author);
        }
        break;
      }
    }
  }

  function applyRevision(revision: Revision): Item {
    const id = "imported-" + (++imported);
    return cheatResource(id, {
      metadata: {
        name: revision.name,
        kind: revision.entries.length > 0 ? "text" : "link",
        author: revision.author,
        author_url: revision.author_url,
        source_url: revision.source_url,
        notes: revision.notes,
        tags: revision.tags,
      },
      versions: [
        cheatVersion("v-" + id, {
          release: revision.release,
          game_name: revision.game_name,
          game_version: revision.game_version,
          channel: revision.channel,
          instructions: revision.instructions,
          entries: revision.entries,
        }),
      ],
    });
  }

  return {
    cheatPlanCalls: () => planCalls(),
    releaseCheatPlan: () => {
      const list = pendingPlanReleases.splice(0);
      for (const resolve of list) resolve();
    },
    releaseCheatPreference: () => {
      const list = pendingPrefReleases.splice(0);
      for (const resolve of list) resolve();
    },
    async cheatCatalog() {
      return clone(catalog);
    },
    async cheatPrompts(templates, game, fields) {
      if (input.prompts) return clone(input.prompts);
      const items: PromptItem[] = templates.map((template) => ({
        template,
        title: "模板 " + template,
        file: template + ".md",
        status: game === null ? "library_wide" : "ready",
        text: "PROMPT:" + template + ":" + (game ?? "all") + ":" + JSON.stringify(fields),
      }));
      return { fields: defaultFields(fields), report: { items, errors: [] } };
    },
    changeCheat,
    async inspectCheat() {
      return input.inspect ?? false;
    },
    async cheatEngineStatus() {
      return clone(engine);
    },
    async chooseCheatEngine(path) {
      engine =
        path === null
          ? { ...defaultEngine }
          : { ...defaultEngine, state: "chosen", configured: path };
      return clone(engine);
    },
    async openCheatEngineSite() {},
    async reviewCheatTrust() {
      return { ...(input.trust ?? defaultTrust), trusted };
    },
    async confirmCheatTrust() {
      trusted = true;
    },
    async revokeCheatTrust() {
      trusted = false;
    },
    async checkCheatTool() {
      return (
        input.toolCheck ?? {
          program: "Trainer.exe",
          args: ["T.CT"],
          timing: { mode: "after_game" },
        }
      );
    },
    async cheatPlan(id) {
      planCalls.update((count) => count + 1);
      if (delayedPlanGames.has(id)) {
        await new Promise<void>((resolve) => {
          pendingPlanReleases.push(resolve);
        });
      }
      if (input.cheatPlanError) throw new Error(input.cheatPlanError);
      return clone(plans[String(id)] ?? { always: false, tool: null, reason: null });
    },
    async setCheatPreference(id, always) {
      if (input.cheatPreferenceDelayed) {
        await new Promise<void>((resolve) => {
          pendingPrefReleases.push(resolve);
        });
      }
      if (input.cheatPreferenceError) throw new Error(input.cheatPreferenceError);
      const current = plans[String(id)] ?? { always: false, tool: null, reason: null };
      const next: CheatPlan = { ...clone(current), always };
      plans[String(id)] = next;
      return clone(next);
    },
    async openCheatTool(_id, tool) {
      return {
        resource: tool.resource,
        version: tool.version,
        name: "工具",
        timing: null,
        state: "opened",
      } satisfies ToolStatus;
    },
    async cheatHistory(id) {
      return clone(input.sessions?.[String(id)] ?? []);
    },
    async previewCheat(source: Source) {
      const key = source.url ?? source.path ?? "";
      const preview = previews[key] ?? previews[""];
      if (preview) return clone(preview);
      return {
        status: "choose_entry",
        candidates: ["a.exe", "b.CT"],
        files: ["a.exe", "b.CT"],
      } satisfies Preview;
    },
    async importCheat(request: ImportRequest) {
      const item = applyRevision(request.revision);
      item.entry_id = entryOf(request.game);
      catalog.resources.push(item);
      return item.id;
    },
    async exportCheats(scope: ExportScope, folder) {
      return (
        input.exportDone ?? {
          output: folder + "\\金手指导出 · " + scope.kind,
          exported: { games: 0, resources: 2, versions: 3, files: 4, authors: 0 },
        }
      );
    },
    async importCheatExport() {
      return clone(input.migrated ?? defaultMigrated);
    },
    async agentSettings() {
      return clone(agentTemplate);
    },
    async saveAgentSettings(command) {
      agentTemplate = { command, example: false };
      return clone(agentTemplate);
    },
    async detectAgents() {
      return clone(input.agentSuggestions ?? []);
    },
    async agentPrepare(game) {
      agentRun = idleRunView({
        phase: "prepared",
        game,
        command: '"agent.exe" --prompt "C:\\runs\\prompt.md"',
        promptPath: "C:\\runs\\prompt.md",
        runDir: "C:\\runs\\1",
        logPath: "C:\\runs\\1\\agent.log",
        hint: "检查将执行的命令后点「运行」",
        ...input.agentPrepared,
      });
      return clone(agentRun);
    },
    async agentView() {
      return clone(agentRun);
    },
    async agentStart() {
      agentRun = idleRunView({
        phase: "running",
        game: agentRun.game,
        command: agentRun.command,
        promptPath: agentRun.promptPath,
        runDir: agentRun.runDir,
        logPath: agentRun.logPath,
        logTail: ["agent started"],
        hint: "运行中，可随时取消",
        ...input.agentStarted,
      });
      return clone(agentRun);
    },
    async agentCancel() {
      if (agentRun.phase === "prepared" || agentRun.phase === "running") {
        agentRun = idleRunView({
          phase: "finished",
          game: agentRun.game,
          command: agentRun.command,
          promptPath: agentRun.promptPath,
          runDir: agentRun.runDir,
          logPath: agentRun.logPath,
          logTail: agentRun.logTail,
          status: "cancelled",
          durationMs: 1200,
          hint: "已取消，可重新准备运行",
          ...input.agentCancelled,
        });
      }
      return clone(agentRun);
    },
    async agentDiscard() {
      agentRun = idleRunView();
      return clone(agentRun);
    },
    async agentOpen(directory) {
      if (!directory) throw "还没有运行目录";
    },
    async choosePath(kind) {
      return input.paths?.[kind] ?? null;
    },
  };
}
