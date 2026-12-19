import { nativeDesktop } from "./desktop-client";

export type GuideKind = "walkthrough" | "reference";
export type NodeStatus = "not_started" | "in_progress" | "completed";
export type EventStatus = "pending" | "completed" | "missed";
export type GuideImportMode = "safe" | "allow_progress_loss" | "reset_progress";

export interface GuideMeta {
  title: string;
  game_version: string;
  language: string;
  spoiler_policy: string;
  summary: string;
}

export interface ReferenceLink {
  title: string;
  url: string;
}

export interface MediaImage {
  url: string;
  caption: string;
  source_page_url?: string;
}

export interface MediaVideo {
  title: string;
  url: string;
  timestamp?: string;
}

export interface ReferenceItem {
  title: string;
  body: string;
  images: MediaImage[];
  videos: MediaVideo[];
}

export interface ReferenceSection {
  id: string;
  title: string;
  items: ReferenceItem[];
}

export interface DeadlineReminderView {
  event_id: string;
  event_title: string;
  owner_node_id: string;
  owner_node_title: string;
  action_hint?: string;
  spoiler_reason?: string;
}

export interface GuideEventView {
  id: string;
  title: string;
  status: EventStatus;
  missable: boolean;
  deadline_node_id?: string;
  action_hint?: string;
  spoiler_reason?: string;
  images: MediaImage[];
  videos: MediaVideo[];
}

export interface GuideNodeView {
  id: string;
  chapter: string;
  branch: string;
  title: string;
  summary: string;
  status: NodeStatus;
  has_events: boolean;
  missed_count: number;
  missable_pending_count: number;
  predecessors: string[];
  successors: string[];
  events: GuideEventView[];
  deadline_reminders: DeadlineReminderView[];
}

export interface GuideView {
  schema_version: number;
  guide_kind: GuideKind;
  meta: GuideMeta;
  references: ReferenceLink[];
  total_nodes: number;
  completed_nodes: number;
  completion_percent: number;
  nodes: GuideNodeView[];
  reference_sections: ReferenceSection[];
}

export interface GuideValidationError {
  path: string;
  code: string;
  message: string;
}

export interface GuideValidationSummary {
  guide_kind: GuideKind;
  nodes: number;
  events: number;
  missables: number;
  sections: number;
}

export interface GuideProgressReconciliation {
  matched_nodes: number;
  added_nodes: number;
  removed_completed_nodes: number;
  removed_completed_events: number;
  removed_completed_node_ids: string[];
  removed_completed_event_ids: string[];
  kind_changed: boolean;
}

export type GuideImportResult =
  | {
      ok: true;
      dry_run: boolean;
      mode: GuideImportMode;
      summary: GuideValidationSummary;
      reconciliation: GuideProgressReconciliation;
      progress_reset: boolean;
    }
  | {
      ok: false;
      error: "progress_loss_blocked";
      removed_completed_nodes: number;
      removed_completed_events: number;
      removed_completed_node_ids: string[];
      removed_completed_event_ids: string[];
      kind_changed: boolean;
    }
  | {
      ok: false;
      error: "validation_failed";
      errors: GuideValidationError[];
      summary: GuideValidationSummary | null;
    }
  | {
      ok: false;
      error: "invalid_mode" | "io_error" | "stale_guide" | "invalid_operation";
      message: string;
    };

export type GuideChangePayload =
  | { action: "set_event"; event_id: string; status: EventStatus }
  | { action: "complete_node"; node_id: string }
  | { action: "set_zero_event_node_status"; node_id: string; status: NodeStatus }
  | { action: "reset_progress" }
  | { action: "delete" };

export type GuideChangeResult =
  | { ok: true; view: GuideView | null }
  | {
      ok: false;
      error:
        | "stale_guide"
        | "invalid_payload"
        | "invalid_operation"
        | "validation_failed"
        | "progress_loss_blocked";
      message: string;
    };

/** The guide operations the independent guide window needs. */
export interface GuideApi {
  guideView(gameId: number): Promise<GuideView | null>;
  guidePrompt(
    gameId: number,
    templateId: "create-game-guide" | "update-game-guide",
    userFeedback?: string | null,
  ): Promise<string>;
  guideImport(
    gameId: number,
    path: string,
    mode: GuideImportMode,
  ): Promise<GuideImportResult>;
  guideChange(
    gameId: number,
    payload: GuideChangePayload,
  ): Promise<GuideChangeResult>;
  chooseGuideFile(): Promise<string | null>;
  openExternalUrl(url: string): Promise<void>;
  syncDrive(): Promise<void>;
}

/** The slice of `Desktop` the guide API delegates to, kept injectable for tests. */
export type GuideClient = Pick<
  ReturnType<typeof nativeDesktop>,
  | "guideView"
  | "guidePrompt"
  | "guideImport"
  | "guideChange"
  | "choosePath"
  | "openExternalUrl"
  | "driveSync"
>;

/** Maps each guide API call onto the native `Desktop` method with lazy initialization. */
export function createGuideApi(client: () => GuideClient = nativeDesktop): GuideApi {
  const desktop = () => client();
  return {
    guideView: async (gameId) => (await desktop().guideView(gameId)) as GuideView | null,
    guidePrompt: async (gameId, templateId, userFeedback = null) =>
      desktop().guidePrompt(gameId, templateId, userFeedback),
    guideImport: async (gameId, path, mode) =>
      (await desktop().guideImport(gameId, path, mode)) as GuideImportResult,
    guideChange: async (gameId, payload) =>
      (await desktop().guideChange(gameId, payload)) as GuideChangeResult,
    chooseGuideFile: async () => desktop().choosePath("guide_file"),
    openExternalUrl: async (url) => {
      desktop().openExternalUrl(url);
    },
    syncDrive: async () => {
      await desktop().driveSync();
    },
  };
}

let native: GuideApi | null = null;

/** The app's shared native guide API; the library opens lazily on its first call. */
export function nativeGuideApi(): GuideApi {
  return (native ??= createGuideApi());
}
