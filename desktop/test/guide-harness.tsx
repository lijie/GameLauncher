import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { appIsBusy } from "../src/activity";
import type {
  GuideApi,
  GuideChangePayload,
  GuideChangeResult,
  GuideImportMode,
  GuideImportResult,
  GuideNodeView,
  GuideView,
  NodeStatus,
} from "../src/guide-api";
import { GuideScene } from "../src/guide-window";
import { restoreTheme } from "../src/theme";

void restoreTheme();

export interface FakeGuideConfig {
  initialGameId?: number | null;
  views?: Record<string, GuideView | null>;
  prompts?: Record<string, string>;
  chosenFile?: string | null;
  importResponses?: GuideImportResult[];
  afterImportViews?: Record<string, GuideView | null>;
  staleOnce?: boolean;
  staleReloadView?: GuideView | null;
  delayViewByGame?: Record<string, boolean>;
  holdSync?: boolean;
  syncError?: string | null;
}

const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

function deriveNodeStatus(node: GuideNodeView): NodeStatus {
  if (!node.has_events) return node.status;
  if (node.events.length === 0) return node.status;
  const allPending = node.events.every((event) => event.status === "pending");
  if (allPending) return "not_started";
  const nonePending = node.events.every((event) => event.status !== "pending");
  if (nonePending) return "completed";
  return "in_progress";
}

function recomputeWalkthrough(view: GuideView): GuideView {
  if (view.guide_kind !== "walkthrough") return view;
  const next = clone(view);
  let completedNodes = 0;
  for (const node of next.nodes) {
    node.status = deriveNodeStatus(node);
    node.missed_count = node.events.filter((event) => event.status === "missed").length;
    node.missable_pending_count = node.events.filter(
      (event) => event.missable && event.status === "pending",
    ).length;
    if (node.status === "completed") completedNodes += 1;
  }
  next.total_nodes = next.nodes.length;
  next.completed_nodes = completedNodes;
  next.completion_percent =
    next.total_nodes > 0 ? Math.floor((completedNodes * 100) / next.total_nodes) : 0;
  return next;
}

function applyFakeChange(current: GuideView | null, payload: GuideChangePayload): GuideChangeResult {
  if (payload.action === "delete") {
    return { ok: true, view: null };
  }
  if (!current) {
    return { ok: false, error: "stale_guide", message: "no guide" };
  }
  const next = clone(current);
  if (payload.action === "reset_progress") {
    for (const node of next.nodes) {
      node.status = "not_started";
      for (const event of node.events) event.status = "pending";
    }
    return { ok: true, view: recomputeWalkthrough(next) };
  }
  if (payload.action === "set_event") {
    let found = false;
    for (const node of next.nodes) {
      for (const event of node.events) {
        if (event.id === payload.event_id) {
          event.status = payload.status;
          found = true;
        }
      }
    }
    if (!found) return { ok: false, error: "stale_guide", message: "missing event" };
    return { ok: true, view: recomputeWalkthrough(next) };
  }
  if (payload.action === "complete_node") {
    const node = next.nodes.find((item) => item.id === payload.node_id);
    if (!node) return { ok: false, error: "stale_guide", message: "missing node" };
    if (node.has_events) {
      for (const event of node.events) {
        if (event.status === "pending") event.status = "completed";
      }
    } else {
      node.status = "completed";
    }
    return { ok: true, view: recomputeWalkthrough(next) };
  }
  if (payload.action === "set_zero_event_node_status") {
    const node = next.nodes.find((item) => item.id === payload.node_id);
    if (!node) return { ok: false, error: "stale_guide", message: "missing node" };
    node.status = payload.status;
    return { ok: true, view: recomputeWalkthrough(next) };
  }
  return { ok: false, error: "invalid_payload", message: "unsupported" };
}

const config = (host.params.fakeGuide ?? {}) as FakeGuideConfig;
const store: Record<string, GuideView | null> = {};
for (const [key, value] of Object.entries(config.views ?? {})) {
  store[key] = value ? clone(value) : null;
}

const gameId = signal<number | null>(config.initialGameId ?? null);
const progressChanges = signal(0);
const syncCount = signal(0);
const syncEvents = signal<string[]>([]);
const openedUrls = signal<string[]>([]);
const importCalls = signal<{ gameId: number; path: string; mode: GuideImportMode }[]>([]);
const promptCalls = signal<{ gameId: number; templateId: string }[]>([]);
const changeCalls = signal<{ gameId: number; payload: GuideChangePayload }[]>([]);

let stalePending = config.staleOnce === true;
let importIndex = 0;
const viewWaiters: (() => void)[] = [];
const syncWaiters: (() => void)[] = [];

const api: GuideApi = {
  guideView: async (id) => {
    if (config.delayViewByGame?.[String(id)]) {
      await new Promise<void>((resolve) => {
        viewWaiters.push(resolve);
      });
    }
    const found = store[String(id)];
    return found ? clone(found) : null;
  },
  guidePrompt: async (id, templateId) => {
    promptCalls.update((list) => [...list, { gameId: id, templateId }]);
    return (
      config.prompts?.[`${id}:${templateId}`] ??
      `PROMPT:${templateId}:game=${id}`
    );
  },
  guideImport: async (id, path, mode) => {
    importCalls.update((list) => [...list, { gameId: id, path, mode }]);
    const responses = config.importResponses ?? [];
    const next: GuideImportResult =
      responses[importIndex] ?? {
        ok: true,
        dry_run: false,
        mode,
        summary: {
          guide_kind: "walkthrough",
          nodes: 1,
          events: 0,
          missables: 0,
          sections: 0,
        },
        reconciliation: {
          matched_nodes: 0,
          added_nodes: 1,
          removed_completed_nodes: 0,
          removed_completed_events: 0,
          removed_completed_node_ids: [],
          removed_completed_event_ids: [],
          kind_changed: false,
        },
        progress_reset: mode === "reset_progress",
      };
    importIndex += 1;
    if (next.ok && config.afterImportViews && String(id) in config.afterImportViews) {
      const replacement = config.afterImportViews[String(id)];
      store[String(id)] = replacement ? clone(replacement) : null;
    }
    return clone(next);
  },
  guideChange: async (id, payload) => {
    changeCalls.update((list) => [...list, { gameId: id, payload }]);
    if (stalePending) {
      stalePending = false;
      if (config.staleReloadView !== undefined) {
        store[String(id)] = config.staleReloadView ? clone(config.staleReloadView) : null;
      }
      return { ok: false, error: "stale_guide", message: "攻略已变更" };
    }
    const result = applyFakeChange(store[String(id)] ?? null, payload);
    if (result.ok) {
      store[String(id)] = result.view ? clone(result.view) : null;
    }
    return result;
  },
  chooseGuideFile: async () => config.chosenFile ?? null,
  openExternalUrl: async (url) => {
    openedUrls.update((list) => [...list, url]);
  },
  syncDrive: async () => {
    syncCount.update((n) => n + 1);
    syncEvents.update((list) => [...list, "start:" + String(appIsBusy())]);
    if (config.holdSync) {
      await new Promise<void>((resolve) => {
        syncWaiters.push(resolve);
      });
    }
    if (config.syncError) {
      syncEvents.update((list) => [...list, "error"]);
      throw new Error(config.syncError);
    }
    syncEvents.update((list) => [...list, "done"]);
  },
};

function releaseViews(): void {
  const pending = viewWaiters.splice(0, viewWaiters.length);
  for (const resolve of pending) resolve();
}

function releaseSyncs(): void {
  const pending = syncWaiters.splice(0, syncWaiters.length);
  for (const resolve of pending) resolve();
}

mount(() => (
  <>
    <Window id="main" title="Guide Harness" defaultSize={{ width: 960, height: 680 }}>
      <View class="flex flex-1 flex-col gap-2 bg-background p-4 text-foreground">
        <View class="flex flex-row flex-wrap gap-2">
          <Button testID="open-game-1" onPress={() => gameId.set(1)}>
            打开攻略 1
          </Button>
          <Button testID="open-game-2" onPress={() => gameId.set(2)}>
            打开攻略 2
          </Button>
          <Button testID="open-game-3" onPress={() => gameId.set(3)}>
            打开攻略 3
          </Button>
          <Button testID="close-guide" onPress={() => gameId.set(null)}>
            关闭攻略
          </Button>
          <Button testID="release-view" onPress={releaseViews}>
            释放视图
          </Button>
          <Button testID="release-sync" onPress={releaseSyncs}>
            释放同步
          </Button>
        </View>
        <View testID="main-game-id">
          <Text>{String(gameId())}</Text>
        </View>
        <View testID="main-progress-changes">
          <Text>{String(progressChanges())}</Text>
        </View>
        <View testID="main-sync-count">
          <Text>{String(syncCount())}</Text>
        </View>
        <View testID="main-sync-busy">
          <Text>{String(appIsBusy())}</Text>
        </View>
        <View testID="main-sync-events">
          <Text>{JSON.stringify(syncEvents())}</Text>
        </View>
        <View testID="main-opened-urls">
          <Text>{JSON.stringify(openedUrls())}</Text>
        </View>
        <View testID="main-import-calls">
          <Text>{JSON.stringify(importCalls())}</Text>
        </View>
        <View testID="main-prompt-calls">
          <Text>{JSON.stringify(promptCalls())}</Text>
        </View>
        <View testID="main-change-calls">
          <Text>{JSON.stringify(changeCalls())}</Text>
        </View>
      </View>
    </Window>
    <GuideScene
      gameId={gameId}
      onClose={() => gameId.set(null)}
      onProgressChanged={() => progressChanges.update((n) => n + 1)}
      api={api}
    />
  </>
));
