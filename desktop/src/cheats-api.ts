import type { PathKind, ToolStatus } from "desktop-native";
import { nativeDesktop } from "./desktop-client";
import type { RunView } from "./agent-run";
import { kinds, type Catalog, type Entry, type Item, type Migrated, type Timing, type Version } from "./cheat-library";
import type { TextEntry } from "./cheat-import";
import type { Fields, PromptItem } from "./cheat-prompts";

export type { Catalog, Entry, Item, Migrated, Timing, Version, TextEntry, Fields, PromptItem };

/** One change to the cheat library, as `Desktop.changeCheat` takes it. */
export type Change =
  | { kind: "default"; game: number; scope: "local" | "shared"; version: string | null }
  | { kind: "associate"; resource: string; game: number | null }
  | { kind: "source"; resource: string; url: string }
  | { kind: "add"; game: number | null; name: string; url: string }
  | { kind: "new_text"; game: number | null; name: string; entries: TextEntry[] }
  | { kind: "edit_text"; resource: string; parent: string; entries: TextEntry[] }
  | { kind: "timing"; resource: string; timing: Timing }
  | {
      kind: "notes";
      version: string;
      instructions: string;
      features: Version["data"]["features"];
    }
  | { kind: "delete"; resource: string }
  | { kind: "restore"; resource: string }
  | { kind: "purge"; resource: string }
  | { kind: "trash_days"; days: number }
  | { kind: "compatibility"; game: number; version: string; state: "verified" | "invalid" | null }
  | { kind: "resolve"; record: string; path: string; choice: number }
  | { kind: "favorite_author"; name: string; homepage: string }
  | { kind: "edit_author"; id: string; website: string; rating: number; notes: string }
  | { kind: "remove_author"; id: string }
  | { kind: "move_author"; id: string; direction: number };

export type ExportScope =
  | { kind: "resource"; resource: string }
  | { kind: "game"; game: number }
  | { kind: "library" };

/** One dropped, chosen or pasted input for the import preview. */
export interface Source {
  path: string | null;
  url: string | null;
  entry: string | null;
}

/** Editable fields of an import preview; content and entry stay fixed. */
export interface Revision {
  name: string;
  author: string;
  author_url: string;
  source_url: string;
  notes: string;
  tags: string[];
  release: string;
  game_name: string;
  game_version: string;
  channel: string;
  instructions: string;
  entries: TextEntry[];
}

export interface Duplicate {
  resource_id: string;
  entry_id: string | null;
  name: string;
  version_id: string | null;
  identical: boolean;
  shared_files: number;
  same_source: boolean;
}

export type Preview =
  | { status: "choose_entry"; candidates: string[]; files: string[] }
  | {
      status: "ready";
      fingerprint: string;
      kind: keyof typeof kinds;
      entry: string | null;
      files: [string, number][];
      readme: string | null;
      features: number;
      revision: Revision;
      game: number | null;
      resource: string | null;
      duplicates: Duplicate[];
    };

export interface ImportRequest {
  source: Source;
  fingerprint: string;
  revision: Revision;
  game: number | null;
  resource: string | null;
}

export interface PromptsAnswer {
  fields: Fields;
  report: { items: PromptItem[]; errors: { message: string }[] };
}

export interface TrustReview {
  author: string;
  author_url: string;
  source_url: string;
  fingerprint: string;
  entry: string;
  files: string[];
  trusted: boolean;
}

export interface ToolCheck {
  program: string;
  args: string[];
  timing: Timing;
}

export type CheatEngineState = "not_found" | "detected" | "chosen" | "stale";

export interface CheatEngine {
  state: CheatEngineState;
  engine: string | null;
  engine_version: string | null;
  entry: string | null;
  entry_version: string | null;
  configured: string | null;
}

export interface PlannedTool {
  resource: string;
  version: string;
  name: string;
  kind: keyof typeof kinds;
  timing: Timing;
}

export interface CheatPlan {
  always: boolean;
  tool: PlannedTool | null;
  reason: string | null;
}

export interface ToolRun {
  name: string;
  release: string | null;
  version_id: string;
  requested_unix_ms: number;
  while_running: boolean;
  outcome: "opened" | "failed" | "cancelled";
  detail: string | null;
  end: "exited_first" | "closed" | "kept_open" | "not_closable" | null;
}

export interface CheatSession {
  session_id: number | null;
  started_unix_ms: number;
  duration_ms: number | null;
  running: boolean;
  restore_point: string | null;
  exit_save: string | null;
  runs: ToolRun[];
}

export interface Exported {
  games: number;
  resources: number;
  versions: number;
  files: number;
  authors: number;
}

export interface ExportDone {
  output: string;
  exported: Exported;
}

/** The command template this device would run; `example` is true for the shipped sample. */
export interface AgentTemplate {
  command: string;
  example: boolean;
}

/** An Agent CLI found on this device, offered as an unverified suggestion. */
export interface AgentSuggestion {
  agent: string;
  path: string;
  command: string;
}

/** The cheat operations the page needs: the native library in the app, a stand-in in tests. */
export interface CheatsApi {
  cheatCatalog(): Promise<Catalog>;
  cheatPrompts(templates: string[], game: number | null, fields: Record<string, string>): Promise<PromptsAnswer>;
  changeCheat(change: Change): Promise<void>;
  inspectCheat(resource: string, version: string): Promise<boolean>;
  cheatEngineStatus(): Promise<CheatEngine>;
  chooseCheatEngine(path: string | null): Promise<CheatEngine>;
  openCheatEngineSite(): Promise<void>;
  reviewCheatTrust(resource: string, version: string): Promise<TrustReview>;
  confirmCheatTrust(resource: string, version: string, fingerprint: string): Promise<void>;
  revokeCheatTrust(fingerprint: string): Promise<void>;
  checkCheatTool(resource: string, version: string): Promise<ToolCheck>;
  cheatPlan(id: number): Promise<CheatPlan>;
  setCheatPreference(id: number, always: boolean): Promise<CheatPlan>;
  openCheatTool(id: number, tool: { resource: string; version: string }): Promise<ToolStatus>;
  cheatHistory(id: number): Promise<CheatSession[]>;
  previewCheat(source: Source): Promise<Preview>;
  importCheat(request: ImportRequest): Promise<string>;
  exportCheats(scope: ExportScope, folder: string): Promise<ExportDone>;
  importCheatExport(path: string, write: boolean): Promise<Migrated>;
  agentSettings(): Promise<AgentTemplate>;
  saveAgentSettings(command: string): Promise<AgentTemplate>;
  detectAgents(): Promise<AgentSuggestion[]>;
  agentPrepare(game: number): Promise<RunView>;
  agentView(): Promise<RunView>;
  agentStart(): Promise<RunView>;
  agentCancel(): Promise<RunView>;
  agentDiscard(): Promise<RunView>;
  agentOpen(directory: string | null): Promise<void>;
  choosePath(kind: PathKind): Promise<string | null>;
}

async function json<T>(value: Promise<unknown>): Promise<T> {
  return (await value) as T;
}

/** The cheat commands of the native library, opened the first time the page asks for it. */
export function createNativeCheatsApi(): CheatsApi {
  const open = nativeDesktop;
  return {
    cheatCatalog: () => json<Catalog>(open().cheatCatalog()),
    cheatPrompts: (templates, game, fields) =>
      json<PromptsAnswer>(open().cheatPrompts(templates, game, fields)),
    changeCheat: (change) => open().changeCheat(change),
    inspectCheat: (resource, version) => open().inspectCheat(resource, version),
    cheatEngineStatus: () => json<CheatEngine>(open().cheatEngineStatus()),
    chooseCheatEngine: (path) => json<CheatEngine>(open().chooseCheatEngine(path)),
    openCheatEngineSite: async () => {
      open().openCheatEngineSite();
    },
    reviewCheatTrust: (resource, version) =>
      json<TrustReview>(open().reviewCheatTrust(resource, version)),
    confirmCheatTrust: (resource, version, fingerprint) =>
      open().confirmCheatTrust(resource, version, fingerprint),
    revokeCheatTrust: (fingerprint) => open().revokeCheatTrust(fingerprint),
    checkCheatTool: (resource, version) =>
      json<ToolCheck>(open().checkCheatTool(resource, version)),
    cheatPlan: (id) => json<CheatPlan>(open().cheatPlan(id)),
    setCheatPreference: (id, always) =>
      json<CheatPlan>(open().setCheatPreference(id, always)),
    openCheatTool: (id, tool) => open().openCheatTool(id, tool),
    cheatHistory: (id) => json<CheatSession[]>(open().cheatHistory(id)),
    previewCheat: (source) => json<Preview>(open().previewCheat(source)),
    importCheat: (request) => open().importCheat(request),
    exportCheats: (scope, folder) => json<ExportDone>(open().exportCheats(scope, folder)),
    importCheatExport: (path, write) => json<Migrated>(open().importCheatExport(path, write)),
    agentSettings: () => json<AgentTemplate>(open().agentSettings()),
    saveAgentSettings: (command) => json<AgentTemplate>(open().saveAgentSettings(command)),
    detectAgents: () => json<AgentSuggestion[]>(open().detectAgents()),
    agentPrepare: (game) => json<RunView>(open().agentPrepare(game)),
    agentView: () => json<RunView>(open().agentView()),
    agentStart: () => json<RunView>(open().agentStart()),
    agentCancel: () => json<RunView>(open().agentCancel()),
    agentDiscard: () => json<RunView>(open().agentDiscard()),
    agentOpen: async (directory) => {
      open().agentOpen(directory);
    },
    choosePath: (kind) => open().choosePath(kind),
  };
}

let native: CheatsApi | null = null;

/** The app's one native cheats API; the library opens on its first call. */
export function nativeCheatsApi(): CheatsApi {
  return (native ??= createNativeCheatsApi());
}
