import { effect, Image, Scroll, signal, Text, untracked, View } from "nsh";
import { AlertDialog, Button, Input, MenuItem, Popover } from "nsh/base";
import { Window } from "nsh/desktop";
import { setActivity } from "./activity";
import { copyText } from "./cheat-clipboard";
import { confirmDialog, smallButton } from "./cheat-ui";
import {
  nativeGuideApi,
  type DeadlineReminderView,
  type EventStatus,
  type GuideApi,
  type GuideChangePayload,
  type GuideEventView,
  type GuideImportMode,
  type GuideImportResult,
  type GuideNodeView,
  type GuideView,
  type MediaImage,
  type MediaVideo,
  type NodeStatus,
  type ReferenceLink,
  type ReferenceSection,
} from "./guide-api";
import { errorText } from "./launch";
import {
  inputClass,
  menuItemClass,
  popupClass,
  primaryButton,
  secondaryButton,
} from "./library-styles";
import { latestOnly } from "./reference";

export type GuideStatusFilter = "all" | "incomplete" | "missable";

export interface GuideSceneProps {
  gameId: () => number | null;
  onClose: () => void;
  onProgressChanged: () => void;
  api?: GuideApi;
}

const syncDebounceMs = 2500;

const nodeStatusLabel: Record<NodeStatus, string> = {
  not_started: "未开始",
  in_progress: "已开始",
  completed: "已完成",
};

const nodeStatusIcon: Record<NodeStatus, string> = {
  not_started: "○",
  in_progress: "◐",
  completed: "●",
};

const eventStatusLabel: Record<EventStatus, string> = {
  pending: "未完成",
  completed: "已完成",
  missed: "已错过",
};

const filterButtonBase =
  "h-8 shrink-0 flex-row items-center justify-center rounded-full border px-3 text-xs font-medium disabled:opacity-50";

const filterButtonClass = (active: boolean): string =>
  active
    ? filterButtonBase +
      " border-md-sys-color-primary bg-md-sys-color-secondary-container text-md-sys-color-on-secondary-container"
    : filterButtonBase +
      " border-md-sys-color-outline-variant text-md-sys-color-on-surface-variant hover:bg-md-sys-color-on-surface/8";

const chipButtonClass =
  "h-7 shrink-0 flex-row items-center justify-center rounded-full border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-2.5 text-xs text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8";

const statePillClass = (active: boolean, tone: "default" | "done" | "missed"): string => {
  const base =
    "h-7 shrink-0 flex-row items-center justify-center rounded-full border px-2.5 text-xs font-medium disabled:opacity-50";
  if (!active) {
    return (
      base +
      " border-md-sys-color-outline-variant text-md-sys-color-on-surface-variant hover:bg-md-sys-color-on-surface/8"
    );
  }
  if (tone === "missed") {
    return base + " border-destructive bg-destructive/10 text-destructive";
  }
  if (tone === "done") {
    return (
      base +
      " border-md-sys-color-primary bg-md-sys-color-primary text-md-sys-color-on-primary"
    );
  }
  return (
    base +
    " border-md-sys-color-primary bg-md-sys-color-secondary-container text-md-sys-color-on-secondary-container"
  );
};

/** Selects the last `in_progress` node in topo order, else the first `not_started`, else the first node. */
export function locateCurrentNodeId(nodes: GuideNodeView[]): string | null {
  let lastInProgress: string | null = null;
  let firstNotStarted: string | null = null;
  for (const node of nodes) {
    if (node.status === "in_progress") lastInProgress = node.id;
    else if (node.status === "not_started" && firstNotStarted === null) {
      firstNotStarted = node.id;
    }
  }
  return lastInProgress ?? firstNotStarted ?? nodes[0]?.id ?? null;
}

/** Excludes self-node deadlines so reminders show only cross-node warnings per Section 7.2. */
export function crossNodeReminders(node: GuideNodeView): DeadlineReminderView[] {
  return node.deadline_reminders.filter((item) => item.owner_node_id !== node.id);
}

/** Checks whether a node matches keyword and status filters without leaking collapsed `spoiler_reason`. */
function matchesNode(
  node: GuideNodeView,
  query: string,
  statusFilter: GuideStatusFilter,
): boolean {
  if (statusFilter === "incomplete" && node.status === "completed") return false;
  if (statusFilter === "missable" && !node.events.some((event) => event.missable)) {
    return false;
  }
  if (query === "") return true;
  const haystacks = [
    node.title,
    node.chapter,
    node.branch,
    node.summary,
    ...node.events.flatMap((event) => [event.title, event.action_hint ?? ""]),
  ];
  return haystacks.some((text) => text.toLowerCase().includes(query));
}

function matchesSection(section: ReferenceSection, query: string): boolean {
  if (query === "") return true;
  const haystacks = [
    section.title,
    ...section.items.flatMap((item) => [item.title, item.body]),
  ];
  return haystacks.some((text) => text.toLowerCase().includes(query));
}

interface OutlineGroup {
  key: string;
  chapter: string;
  branch: string;
  nodes: GuideNodeView[];
}

/** Groups consecutive nodes with the same chapter/branch so topo order stays intact. */
function groupNodesForOutline(nodes: GuideNodeView[]): OutlineGroup[] {
  const groups: OutlineGroup[] = [];
  for (const node of nodes) {
    const last = groups[groups.length - 1];
    if (last && last.chapter === node.chapter && last.branch === node.branch) {
      last.nodes.push(node);
    } else {
      groups.push({
        key: `${groups.length}:${node.chapter}:${node.branch}`,
        chapter: node.chapter,
        branch: node.branch,
        nodes: [node],
      });
    }
  }
  return groups;
}

function formatValidationErrors(
  errors: { path: string; code: string; message: string }[],
): string {
  const shown = errors.slice(0, 5).map((err) => `[${err.code}] ${err.path}: ${err.message}`);
  const extra = errors.length > 5 ? `（另有 ${errors.length - 5} 处错误）` : "";
  return `攻略校验失败（${errors.length} 处）：${shown.join("；")}${extra}`;
}

function progressLossDescription(result: Extract<GuideImportResult, { ok: false; error: "progress_loss_blocked" }>): string {
  const lines = [
    "本次导入会移除或改变已完成进度：",
    `• 受影响的已完成节点：${result.removed_completed_nodes}`,
    `• 受影响的已完成事件：${result.removed_completed_events}`,
  ];
  if (result.kind_changed) {
    lines.push("• 攻略类型发生变化（walkthrough / reference）");
  }
  lines.push("请选择保留匹配 ID 的进度、重置全部进度，或取消导入。");
  return lines.join("\n");
}

function GuideImageCard(props: {
  image: MediaImage;
  testID: string;
  failed: boolean;
  onFailed: () => void;
  onOpenUrl: (url: string) => void;
}) {
  const fallbackUrl = () => props.image.source_page_url || props.image.url;
  return (
    <View
      testID={props.testID}
      class="flex flex-col gap-1.5 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low p-2.5"
    >
      <If when={!props.failed}>
        <Image
          testID={props.testID + "-img"}
          src={props.image.url}
          onError={props.onFailed}
          class="h-44 w-full rounded-xl bg-md-sys-color-surface-container"
          style={{ objectFit: "contain" }}
        />
        <Text class="text-xs text-md-sys-color-on-surface-variant">
          {props.image.caption}
        </Text>
      </If>
      <If when={props.failed}>
        <View
          testID={props.testID + "-fallback"}
          class="flex flex-col gap-2 rounded-xl border border-md-sys-color-outline-variant bg-md-sys-color-card p-3"
        >
          <Text class="text-xs font-medium text-md-sys-color-on-surface">
            图片加载失败
          </Text>
          <Text class="text-xs text-md-sys-color-on-surface-variant">
            {props.image.caption}
          </Text>
          <View class="flex flex-row">
            <Button
              testID={props.testID + "-open"}
              onPress={() => props.onOpenUrl(fallbackUrl())}
              class={smallButton}
            >
              在浏览器打开原图/来源
            </Button>
          </View>
        </View>
      </If>
    </View>
  );
}

function GuideVideoCard(props: {
  video: MediaVideo;
  testID: string;
  onOpenUrl: (url: string) => void;
}) {
  return (
    <Button
      testID={props.testID}
      onPress={() => props.onOpenUrl(props.video.url)}
      class="flex flex-row items-center justify-between gap-2 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-3 py-2 hover:bg-md-sys-color-on-surface/8"
    >
      <View class="flex min-w-0 flex-1 flex-row items-center gap-2">
        <Text class="text-xs font-medium text-md-sys-color-primary">视频</Text>
        <Text class="min-w-0 flex-1 text-left text-xs text-md-sys-color-on-surface">
          {props.video.title}
        </Text>
        <If when={Boolean(props.video.timestamp)}>
          <View class="rounded-full bg-md-sys-color-secondary-container px-2 py-0.5">
            <Text class="text-xs text-md-sys-color-on-secondary-container">
              {props.video.timestamp ?? ""}
            </Text>
          </View>
        </If>
      </View>
      <Text class="shrink-0 text-xs text-md-sys-color-on-surface-variant">打开 ↗</Text>
    </Button>
  );
}

function ReferencesBlock(props: {
  references: ReferenceLink[];
  onOpenUrl: (url: string) => void;
}) {
  return (
    <If when={props.references.length > 0}>
      <View
        testID="guide-references"
        class="flex flex-col gap-1.5 border-t border-md-sys-color-outline-variant pt-3"
      >
        <Text class="px-1 text-xs font-semibold text-md-sys-color-on-surface-variant">
          参考来源
        </Text>
        {props.references.map((ref, index) => (
          <Button
            testID={"guide-ref-" + index}
            onPress={() => props.onOpenUrl(ref.url)}
            class="flex flex-row items-center justify-between gap-2 rounded-xl px-2 py-1.5 hover:bg-md-sys-color-on-surface/8"
          >
            <Text class="min-w-0 flex-1 text-left text-xs text-md-sys-color-primary">
              {ref.title}
            </Text>
            <Text class="shrink-0 text-xs text-md-sys-color-on-surface-variant">↗</Text>
          </Button>
        ))}
      </View>
    </If>
  );
}

function EventCard(props: {
  event: GuideEventView;
  currentNodeId: string;
  nodeTitleById: Record<string, string>;
  spoilerExpanded: boolean;
  failedImages: Record<string, boolean>;
  busy: boolean;
  onToggleSpoiler: () => void;
  onSetStatus: (status: EventStatus) => void;
  onJumpNode: (nodeId: string) => void;
  onImageFailed: (url: string) => void;
  onOpenUrl: (url: string) => void;
}) {
  const deadlineId = () => props.event.deadline_node_id ?? "";
  const showDeadlineJump = () =>
    deadlineId() !== "" && deadlineId() !== props.currentNodeId;
  const deadlineLabel = () =>
    props.nodeTitleById[deadlineId()] ?? deadlineId();

  return (
    <View
      testID={"guide-event-" + props.event.id}
      class={
        "flex flex-col gap-2 rounded-2xl border p-3.5 " +
        (props.event.missable && props.event.status === "pending"
          ? "border-destructive/50 bg-md-sys-color-panel"
          : "border-md-sys-color-outline-variant bg-md-sys-color-panel")
      }
    >
      <View class="flex flex-row flex-wrap items-center gap-2">
        <Text class="min-w-0 flex-1 text-sm font-semibold text-md-sys-color-on-surface">
          {props.event.title}
        </Text>
        <If when={props.event.missable}>
          <View class="rounded-full bg-destructive/12 px-2 py-0.5">
            <Text class="text-xs font-medium text-destructive">不可逆</Text>
          </View>
        </If>
        <If when={showDeadlineJump()}>
          <Button
            testID={"guide-event-deadline-" + props.event.id}
            onPress={() => props.onJumpNode(deadlineId())}
            class={chipButtonClass}
          >
            {"截止：" + deadlineLabel()}
          </Button>
        </If>
      </View>

      <View class="flex flex-row flex-wrap items-center gap-1.5">
        {(["pending", "completed", "missed"] as EventStatus[]).map((status) => (
          <Button
            testID={`guide-event-${props.event.id}-${status}`}
            disabled={props.busy}
            selected={props.event.status === status}
            onPress={() => props.onSetStatus(status)}
            class={statePillClass(
              props.event.status === status,
              status === "completed"
                ? "done"
                : status === "missed"
                  ? "missed"
                  : "default",
            )}
          >
            {eventStatusLabel[status]}
          </Button>
        ))}
      </View>

      <If when={Boolean(props.event.action_hint)}>
        <View
          testID={"guide-event-hint-" + props.event.id}
          class="rounded-xl bg-md-sys-color-surface-container-low px-3 py-2"
        >
          <Text class="text-xs text-md-sys-color-on-surface">
            {props.event.action_hint ?? ""}
          </Text>
        </View>
      </If>

      <If when={Boolean(props.event.spoiler_reason)}>
        <View class="flex flex-col gap-1.5">
          <View class="flex flex-row">
            <Button
              testID={"guide-spoiler-toggle-" + props.event.id}
              expanded={props.spoilerExpanded}
              onPress={props.onToggleSpoiler}
              class={chipButtonClass}
            >
              {props.spoilerExpanded ? "收起剧透说明" : "查看剧透说明"}
            </Button>
          </View>
          <If when={props.spoilerExpanded}>
            <View
              testID={"guide-spoiler-body-" + props.event.id}
              class="rounded-xl border border-md-sys-color-outline-variant bg-md-sys-color-card px-3 py-2"
            >
              <Text class="text-xs text-md-sys-color-on-surface-variant">
                {props.event.spoiler_reason ?? ""}
              </Text>
            </View>
          </If>
        </View>
      </If>

      <If when={props.event.images.length > 0}>
        <View class="flex flex-col gap-2">
          {props.event.images.map((img, index) => (
            <GuideImageCard
              testID={`guide-event-${props.event.id}-img-${index}`}
              image={img}
              failed={Boolean(props.failedImages[img.url])}
              onFailed={() => props.onImageFailed(img.url)}
              onOpenUrl={props.onOpenUrl}
            />
          ))}
        </View>
      </If>

      <If when={props.event.videos.length > 0}>
        <View class="flex flex-col gap-1.5">
          {props.event.videos.map((video, index) => (
            <GuideVideoCard
              testID={`guide-event-${props.event.id}-vid-${index}`}
              video={video}
              onOpenUrl={props.onOpenUrl}
            />
          ))}
        </View>
      </If>
    </View>
  );
}

function ReferenceSectionPane(props: {
  section: ReferenceSection;
  failedImages: Record<string, boolean>;
  onImageFailed: (url: string) => void;
  onOpenUrl: (url: string) => void;
}) {
  return (
    <View testID={"guide-section-detail-" + props.section.id} class="flex flex-col gap-3">
      <Text class="text-lg font-semibold text-md-sys-color-on-surface">
        {props.section.title}
      </Text>
      {props.section.items.map((item, itemIndex) => (
        <View
          testID={`guide-section-${props.section.id}-item-${itemIndex}`}
          class="flex flex-col gap-2 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-4"
        >
          <Text class="text-sm font-semibold text-md-sys-color-on-surface">
            {item.title}
          </Text>
          <Text class="text-sm text-md-sys-color-on-surface-variant">
            {item.body}
          </Text>
          <If when={item.images.length > 0}>
            <View class="flex flex-col gap-2">
              {item.images.map((img, imgIndex) => (
                <GuideImageCard
                  testID={`guide-section-${props.section.id}-item-${itemIndex}-img-${imgIndex}`}
                  image={img}
                  failed={Boolean(props.failedImages[img.url])}
                  onFailed={() => props.onImageFailed(img.url)}
                  onOpenUrl={props.onOpenUrl}
                />
              ))}
            </View>
          </If>
          <If when={item.videos.length > 0}>
            <View class="flex flex-col gap-1.5">
              {item.videos.map((video, vidIndex) => (
                <GuideVideoCard
                  testID={`guide-section-${props.section.id}-item-${itemIndex}-vid-${vidIndex}`}
                  video={video}
                  onOpenUrl={props.onOpenUrl}
                />
              ))}
            </View>
          </If>
        </View>
      ))}
    </View>
  );
}

/**
 * Independent resizable window showing a game's walkthrough or reference guide.
 * Opens only when `gameId()` is non-null and keeps all navigation/filter state internal.
 */
export function GuideScene(props: GuideSceneProps) {
  const api = () => props.api ?? nativeGuideApi();

  const view = signal<GuideView | null>(null);
  const loading = signal(false);
  const busy = signal(false);
  const error = signal("");
  const notice = signal("");
  const menuOpen = signal(false);

  const search = signal("");
  const statusFilter = signal<GuideStatusFilter>("all");
  const selectedNodeId = signal<string | null>(null);
  const selectedSectionId = signal<string | null>(null);
  const expandedSpoilers = signal<Record<string, boolean>>({});
  const failedImages = signal<Record<string, boolean>>({});

  let prevGameId: number | null = null;
  let syncTimer: ReturnType<typeof setTimeout> | null = null;
  let syncDirty = false;
  let activeSyncs = 0;

  function clearSyncTimer(): void {
    if (syncTimer !== null) {
      clearTimeout(syncTimer);
      syncTimer = null;
    }
  }

  async function runSync(): Promise<void> {
    activeSyncs += 1;
    setActivity("guide-sync", true);
    try {
      await api().syncDrive();
    } catch (failure) {
      if (props.gameId() !== null) {
        notice.set("同步失败：" + errorText(failure));
      }
    } finally {
      activeSyncs = Math.max(0, activeSyncs - 1);
      setActivity("guide-sync", activeSyncs > 0);
    }
  }

  function flushSync(): void {
    clearSyncTimer();
    if (!syncDirty) return;
    syncDirty = false;
    void runSync();
  }

  function scheduleSync(): void {
    syncDirty = true;
    clearSyncTimer();
    syncTimer = setTimeout(() => {
      syncTimer = null;
      if (!syncDirty) return;
      syncDirty = false;
      void runSync();
    }, syncDebounceMs);
  }

  function resetLocalUi(): void {
    search.set("");
    statusFilter.set("all");
    selectedNodeId.set(null);
    selectedSectionId.set(null);
    expandedSpoilers.set({});
    failedImages.set({});
    error.set("");
    notice.set("");
    menuOpen.set(false);
  }

  function applyLoadedView(next: GuideView | null, preserveSelection: boolean): void {
    view.set(next);
    loading.set(false);
    error.set("");
    if (!next) {
      selectedNodeId.set(null);
      selectedSectionId.set(null);
      return;
    }
    if (next.guide_kind === "walkthrough") {
      const current = preserveSelection ? selectedNodeId() : null;
      const keepNode = current !== null && next.nodes.some((n) => n.id === current);
      if (keepNode) {
        selectedNodeId.set(current);
      } else {
        const currentSec = preserveSelection ? selectedSectionId() : null;
        const keepSec =
          currentSec !== null &&
          next.reference_sections.some((section) => section.id === currentSec);
        if (!keepSec) {
          selectedSectionId.set(null);
          selectedNodeId.set(locateCurrentNodeId(next.nodes));
        }
      }
    } else {
      selectedNodeId.set(null);
      const currentSec = preserveSelection ? selectedSectionId() : null;
      const keepSec =
        currentSec !== null &&
        next.reference_sections.some((section) => section.id === currentSec);
      selectedSectionId.set(keepSec ? currentSec : (next.reference_sections[0]?.id ?? null));
    }
  }

  const loadView = latestOnly<{ gameId: number; preserve: boolean; data: GuideView | null }>(
    (result) => {
      if (props.gameId() !== result.gameId) return;
      applyLoadedView(result.data, result.preserve);
    },
    (failure) => {
      loading.set(false);
      error.set("无法读取攻略 · " + errorText(failure));
    },
  );

  function fetchView(id: number, preserve: boolean): void {
    if (!preserve) loading.set(true);
    const request = api()
      .guideView(id)
      .then((data) => ({ gameId: id, preserve, data }));
    void loadView(request);
  }

  // Reload whenever the active game changes; flush pending Drive sync on close or switch.
  effect(() => {
    const id = props.gameId();
    const previous = prevGameId;
    prevGameId = id;
    if (previous !== null && previous !== id) {
      flushSync();
    }
    queueMicrotask(() => {
      if (props.gameId() !== id) return;
      untracked(() => {
        resetLocalUi();
        if (id === null) {
          view.set(null);
          loading.set(false);
          return;
        }
        view.set(null);
        fetchView(id, false);
      });
    });
  });

  // Cancel timers cleanly if the scene itself unmounts.
  effect(() => {
    return () => {
      flushSync();
    };
  });

  // Auto-dismiss transient status notices.
  effect(() => {
    if (!notice()) return;
    let live = true;
    const timer = setTimeout(() => {
      if (live) notice.set("");
    }, 2600);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  function openUrl(url: string): void {
    void api()
      .openExternalUrl(url)
      .catch((failure) => {
        error.set("无法打开链接 · " + errorText(failure));
      });
  }

  function markImageFailed(url: string): void {
    failedImages.update((map) => (map[url] ? map : { ...map, [url]: true }));
  }

  function toggleSpoiler(eventId: string): void {
    expandedSpoilers.update((map) => ({ ...map, [eventId]: !map[eventId] }));
  }

  function selectNode(nodeId: string, revealIfFiltered = false): void {
    const current = view();
    if (revealIfFiltered && current?.guide_kind === "walkthrough") {
      const target = current.nodes.find((n) => n.id === nodeId);
      if (target && !matchesNode(target, search().trim().toLowerCase(), statusFilter())) {
        search.set("");
        statusFilter.set("all");
      }
    }
    selectedSectionId.set(null);
    selectedNodeId.set(nodeId);
  }

  function selectSection(sectionId: string): void {
    selectedNodeId.set(null);
    selectedSectionId.set(sectionId);
  }

  function locateCurrent(): void {
    const current = view();
    if (!current || current.guide_kind !== "walkthrough") return;
    const targetId = locateCurrentNodeId(current.nodes);
    if (targetId !== null) {
      selectNode(targetId, true);
    }
  }

  async function copyPrompt(templateId: "create-game-guide" | "update-game-guide"): Promise<void> {
    const id = props.gameId();
    if (id === null || busy()) return;
    busy.set(true);
    error.set("");
    try {
      const prompt = await api().guidePrompt(id, templateId, null);
      if (props.gameId() !== id) return;
      await copyText(
        prompt,
        (msg) => notice.set(msg),
        templateId === "create-game-guide" ? "已复制生成攻略提示词" : "已复制修正攻略提示词",
      );
    } catch (failure) {
      if (props.gameId() === id) {
        error.set("无法生成提示词 · " + errorText(failure));
      }
    } finally {
      busy.set(false);
    }
  }

  async function applyChange(payload: GuideChangePayload, okMessage?: string): Promise<void> {
    const id = props.gameId();
    if (id === null || busy()) return;
    busy.set(true);
    error.set("");
    try {
      const result = await api().guideChange(id, payload);
      if (props.gameId() !== id) return;
      if (!result.ok) {
        if (result.error === "stale_guide") {
          notice.set("攻略已更新，已重新加载");
          fetchView(id, true);
        } else {
          error.set(result.message);
        }
        return;
      }
      if (payload.action === "delete") {
        resetLocalUi();
        view.set(null);
      } else {
        if (payload.action === "reset_progress") {
          expandedSpoilers.set({});
        }
        applyLoadedView(result.view, true);
      }
      if (okMessage) notice.set(okMessage);
      props.onProgressChanged();
      scheduleSync();
    } catch (failure) {
      if (props.gameId() === id) {
        error.set("操作失败 · " + errorText(failure));
      }
    } finally {
      busy.set(false);
    }
  }

  async function submitImport(id: number, path: string, mode: GuideImportMode): Promise<void> {
    const result = await api().guideImport(id, path, mode);
    if (props.gameId() !== id) return;
    if (result.ok) {
      failedImages.set({});
      fetchView(id, mode !== "reset_progress");
      notice.set(result.progress_reset ? "已重置进度并导入攻略" : "攻略已导入");
      props.onProgressChanged();
      scheduleSync();
      return;
    }
    if (result.error === "progress_loss_blocked") {
      const choice = await AlertDialog.show({
        title: "确认覆盖已有进度",
        description: progressLossDescription(result),
        actions: [
          { id: "cancel", label: "取消", role: "cancel" },
          { id: "allow_progress_loss", label: "保留匹配进度", role: "default" },
          { id: "reset_progress", label: "重置进度并导入", role: "destructive" },
        ],
      });
      if (props.gameId() !== id) return;
      if (choice.action === "allow_progress_loss" || choice.action === "reset_progress") {
        await submitImport(id, path, choice.action);
      } else {
        notice.set("已取消导入");
      }
      return;
    }
    if (result.error === "validation_failed") {
      error.set(formatValidationErrors(result.errors));
      return;
    }
    error.set(result.message);
  }

  async function handleImport(): Promise<void> {
    const id = props.gameId();
    if (id === null || busy()) return;
    busy.set(true);
    error.set("");
    try {
      const path = await api().chooseGuideFile();
      if (!path || props.gameId() !== id) return;
      await submitImport(id, path, "safe");
    } catch (failure) {
      if (props.gameId() === id) {
        error.set("导入失败 · " + errorText(failure));
      }
    } finally {
      busy.set(false);
    }
  }

  async function handleResetProgress(): Promise<void> {
    const confirmed = await confirmDialog(
      "重置全部进度",
      "将清空该攻略所有已完成节点、事件和已错过标记。",
      "重置进度",
    );
    if (!confirmed) return;
    await applyChange({ action: "reset_progress" }, "已重置全部进度");
  }

  async function handleDelete(): Promise<void> {
    const confirmed = await confirmDialog(
      "删除攻略",
      "将删除该游戏的攻略正文与全部进度，并同步删除状态到其他设备。",
      "删除攻略",
    );
    if (!confirmed) return;
    await applyChange({ action: "delete" }, "已删除攻略");
  }

  const normalizedQuery = () => search().trim().toLowerCase();

  const nodeById = () => {
    const map: Record<string, GuideNodeView> = {};
    const current = view();
    if (!current) return map;
    for (const node of current.nodes) map[node.id] = node;
    return map;
  };

  const nodeTitleById = () => {
    const map: Record<string, string> = {};
    const current = view();
    if (!current) return map;
    for (const node of current.nodes) map[node.id] = node.title;
    return map;
  };

  const filteredNodes = () => {
    const current = view();
    if (!current || current.guide_kind !== "walkthrough") return [];
    const query = normalizedQuery();
    const filter = statusFilter();
    return current.nodes.filter((node) => matchesNode(node, query, filter));
  };

  const filteredSections = () => {
    const current = view();
    if (!current) return [];
    const query = normalizedQuery();
    return current.reference_sections.filter((section) => matchesSection(section, query));
  };

  const activeNode = () => {
    const id = selectedNodeId();
    if (id === null) return null;
    return nodeById()[id] ?? null;
  };

  const activeSection = () => {
    const current = view();
    const id = selectedSectionId();
    if (!current || id === null) return null;
    return current.reference_sections.find((section) => section.id === id) ?? null;
  };

  const windowTitle = () => {
    const current = view();
    return current ? `攻略 · ${current.meta.title}` : "游戏攻略";
  };

  return (
    <Window
      id="guide"
      title={windowTitle()}
      defaultSize={{ width: 920, height: 700 }}
      minSize={{ width: 560, height: 420 }}
      level="normal"
      restoreBounds
      open={props.gameId() !== null}
      onOpenChange={(event) => {
        if (!event.open) {
          flushSync();
          props.onClose();
        }
      }}
    >
      <View
        testID="guide-window"
        class="flex flex-1 flex-col min-h-0 bg-md-sys-color-background text-md-sys-color-on-surface"
      >
        <If when={loading()}>
          <View testID="guide-loading" class="flex flex-1 items-center justify-center p-6">
            <Text class="text-sm text-md-sys-color-on-surface-variant">读取攻略中…</Text>
          </View>
        </If>

        <If when={!loading() && view() === null}>
          <View class="flex flex-1 flex-col items-center justify-center gap-4 p-8">
            <If when={error() !== ""}>
              <View
                testID="guide-error"
                role="alert"
                class="w-full max-w-lg rounded-2xl border border-destructive/50 bg-destructive/8 px-4 py-3"
              >
                <Text class="text-xs text-destructive">{error()}</Text>
              </View>
            </If>
            <If when={notice() !== ""}>
              <View
                testID="guide-notice"
                role="status"
                class="rounded-full bg-md-sys-color-secondary-container px-4 py-1.5"
              >
                <Text class="text-xs text-md-sys-color-on-secondary-container">{notice()}</Text>
              </View>
            </If>
            <View
              testID="guide-empty"
              class="flex w-full max-w-lg flex-col gap-4 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-6"
            >
              <Text class="text-lg font-semibold text-md-sys-color-on-surface">
                尚未添加攻略
              </Text>
              <Text class="text-sm text-md-sys-color-on-surface-variant">
                复制生成提示词交给外部 AI 整理无剧透结构化攻略，通过 CLI 导入，或直接导入攻略 JSON 文件。
              </Text>
              <View class="flex flex-row flex-wrap gap-2">
                <Button
                  testID="guide-copy-create-prompt"
                  disabled={busy()}
                  onPress={() => void copyPrompt("create-game-guide")}
                  class={primaryButton}
                >
                  复制生成攻略提示词
                </Button>
                <Button
                  testID="guide-import-empty"
                  disabled={busy()}
                  onPress={() => void handleImport()}
                  class={secondaryButton}
                >
                  导入攻略 JSON
                </Button>
              </View>
            </View>
          </View>
        </If>

        <If when={!loading() && view() !== null}>
          {() => {
            const current = () => view()!;
            const isWalkthrough = () => current().guide_kind === "walkthrough";
            const progressRatio = () =>
              current().total_nodes > 0
                ? Math.min(100, Math.max(0, current().completion_percent))
                : 0;

            return (
              <View class="flex flex-1 flex-col min-h-0">
                {/* Top toolbar */}
                <View
                  testID="guide-toolbar"
                  class="flex flex-col gap-2.5 border-b border-md-sys-color-outline-variant bg-md-sys-color-panel px-4 py-3"
                >
                  <View class="flex flex-row flex-wrap items-center gap-3">
                    <Text class="min-w-0 flex-1 text-base font-semibold text-md-sys-color-on-surface">
                      {current().meta.title}
                    </Text>

                    <If when={isWalkthrough()}>
                      <View
                        testID="guide-progress"
                        class="flex flex-row items-center gap-2"
                      >
                        <View class="h-2 w-28 overflow-hidden rounded-full bg-md-sys-color-surface-container-high">
                          <View
                            class="h-full rounded-full bg-md-sys-color-primary"
                            style={{ width: `${progressRatio()}%` }}
                          />
                        </View>
                        <Text
                          testID="guide-progress-text"
                          class="text-xs font-medium text-md-sys-color-on-surface-variant"
                        >
                          {`${current().completed_nodes}/${current().total_nodes} 节点（${current().completion_percent}%）`}
                        </Text>
                      </View>
                    </If>

                    <Popover
                      open={menuOpen()}
                      onOpenChange={(event) => menuOpen.set(event.open)}
                      placement="bottom"
                      align="end"
                      popupClass={popupClass}
                      trigger={
                        <Button
                          testID="guide-actions-trigger"
                          expanded={menuOpen()}
                          class={smallButton}
                        >
                          操作 ▾
                        </Button>
                      }
                    >
                      <MenuItem
                        testID="guide-action-update-prompt"
                        disabled={busy()}
                        class={menuItemClass}
                        onSelect={() => {
                          menuOpen.set(false);
                          void copyPrompt("update-game-guide");
                        }}
                      >
                        <Text class="text-sm text-md-sys-color-on-surface">
                          复制修正攻略提示词
                        </Text>
                      </MenuItem>
                      <MenuItem
                        testID="guide-action-import"
                        disabled={busy()}
                        class={menuItemClass}
                        onSelect={() => {
                          menuOpen.set(false);
                          void handleImport();
                        }}
                      >
                        <Text class="text-sm text-md-sys-color-on-surface">
                          更新/导入攻略
                        </Text>
                      </MenuItem>
                      <If when={isWalkthrough()}>
                        <MenuItem
                          testID="guide-action-reset"
                          disabled={busy()}
                          class={menuItemClass}
                          onSelect={() => {
                            menuOpen.set(false);
                            void handleResetProgress();
                          }}
                        >
                          <Text class="text-sm text-md-sys-color-on-surface">
                            重置进度
                          </Text>
                        </MenuItem>
                      </If>
                      <MenuItem
                        testID="guide-action-delete"
                        disabled={busy()}
                        class={menuItemClass}
                        onSelect={() => {
                          menuOpen.set(false);
                          void handleDelete();
                        }}
                      >
                        <Text class="text-sm text-destructive">删除攻略</Text>
                      </MenuItem>
                    </Popover>
                  </View>

                  <View class="flex flex-row flex-wrap items-center gap-2">
                    <Input
                      testID="guide-search"
                      accessibilityLabel="关键词筛选"
                      placeholder={
                        isWalkthrough() ? "筛选节点、章节或事件…" : "筛选技巧分类或内容…"
                      }
                      value={search()}
                      onChange={(event) => search.set(event.value)}
                      class={inputClass + " h-8 min-w-48 flex-1 text-xs"}
                    />
                    <If when={isWalkthrough()}>
                      <View class="flex flex-row items-center gap-1.5">
                        <Button
                          testID="guide-filter-all"
                          selected={statusFilter() === "all"}
                          onPress={() => statusFilter.set("all")}
                          class={filterButtonClass(statusFilter() === "all")}
                        >
                          全部
                        </Button>
                        <Button
                          testID="guide-filter-incomplete"
                          selected={statusFilter() === "incomplete"}
                          onPress={() => statusFilter.set("incomplete")}
                          class={filterButtonClass(statusFilter() === "incomplete")}
                        >
                          未完成
                        </Button>
                        <Button
                          testID="guide-filter-missable"
                          selected={statusFilter() === "missable"}
                          onPress={() => statusFilter.set("missable")}
                          class={filterButtonClass(statusFilter() === "missable")}
                        >
                          仅不可逆项
                        </Button>
                        <Button
                          testID="guide-locate-current"
                          onPress={locateCurrent}
                          class={filterButtonBase + " border-md-sys-color-outline text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8"}
                        >
                          定位到当前进度
                        </Button>
                      </View>
                    </If>
                  </View>

                  <If when={error() !== ""}>
                    <View
                      testID="guide-error"
                      role="alert"
                      class="rounded-xl border border-destructive/50 bg-destructive/8 px-3 py-2"
                    >
                      <Text class="text-xs text-destructive">{error()}</Text>
                    </View>
                  </If>
                  <If when={notice() !== ""}>
                    <View testID="guide-notice" role="status">
                      <Text class="text-xs text-md-sys-color-on-surface-variant">
                        {notice()}
                      </Text>
                    </View>
                  </If>
                </View>

                {/* Master-detail split body */}
                <View class="flex flex-1 flex-row min-h-0">
                  {/* Left outline pane */}
                  <Scroll
                    testID="guide-outline"
                    class="w-72 shrink-0 min-h-0 border-r border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low"
                    contentClass="flex flex-col gap-3 p-3"
                  >
                    <If when={isWalkthrough()}>
                      <View class="flex flex-col gap-2">
                        <If when={filteredNodes().length === 0}>
                          <Text
                            testID="guide-outline-empty"
                            class="px-2 py-4 text-xs text-md-sys-color-on-surface-variant"
                          >
                            没有匹配的节点
                          </Text>
                        </If>
                        {groupNodesForOutline(filteredNodes()).map((group) => (
                          <View class="flex flex-col gap-1">
                            <If when={group.chapter !== "" || group.branch !== ""}>
                              <View class="flex flex-row items-center gap-1.5 px-2 pt-1">
                                <If when={group.chapter !== ""}>
                                  <Text class="text-xs font-semibold text-md-sys-color-on-surface-variant">
                                    {group.chapter}
                                  </Text>
                                </If>
                                <If when={group.branch !== ""}>
                                  <View class="rounded-full bg-md-sys-color-surface-container-high px-2 py-0.5">
                                    <Text class="text-xs text-md-sys-color-on-surface-variant">
                                      {group.branch}
                                    </Text>
                                  </View>
                                </If>
                              </View>
                            </If>
                            {group.nodes.map((node) => {
                              const selected = () =>
                                selectedSectionId() === null && selectedNodeId() === node.id;
                              return (
                                <Button
                                  testID={"guide-outline-node-" + node.id}
                                  accessibilityLabel={`${node.title} · ${nodeStatusLabel[node.status]}`}
                                  selected={selected()}
                                  onPress={() => selectNode(node.id)}
                                  class={
                                    "flex flex-col items-start gap-1 rounded-2xl px-3 py-2 " +
                                    (selected()
                                      ? "bg-md-sys-color-secondary-container text-md-sys-color-on-secondary-container"
                                      : "hover:bg-md-sys-color-on-surface/8")
                                  }
                                >
                                  <View class="flex w-full flex-row items-center gap-2">
                                    <Text
                                      class={
                                        "shrink-0 text-xs " +
                                        (node.status === "completed"
                                          ? "text-md-sys-color-primary"
                                          : node.status === "in_progress"
                                            ? "text-md-sys-color-on-secondary-container"
                                            : "text-md-sys-color-on-surface-variant")
                                      }
                                    >
                                      {nodeStatusIcon[node.status]}
                                    </Text>
                                    <Text
                                      class={
                                        "min-w-0 flex-1 text-left text-xs font-medium " +
                                        (selected()
                                          ? "text-md-sys-color-on-secondary-container"
                                          : "text-md-sys-color-on-surface")
                                      }
                                    >
                                      {node.title}
                                    </Text>
                                  </View>
                                  <If
                                    when={
                                      node.missable_pending_count > 0 || node.missed_count > 0
                                    }
                                  >
                                    <View class="flex flex-row flex-wrap items-center gap-1 pl-4">
                                      <If when={node.missable_pending_count > 0}>
                                        <View class="rounded-full bg-destructive/12 px-1.5 py-0.5">
                                          <Text class="text-[11px] font-medium text-destructive">
                                            {`不可逆 ${node.missable_pending_count}`}
                                          </Text>
                                        </View>
                                      </If>
                                      <If when={node.missed_count > 0}>
                                        <View class="rounded-full bg-md-sys-color-surface-container-high px-1.5 py-0.5">
                                          <Text class="text-[11px] text-md-sys-color-on-surface-variant">
                                            {`已错过 ${node.missed_count}`}
                                          </Text>
                                        </View>
                                      </If>
                                    </View>
                                  </If>
                                </Button>
                              );
                            })}
                          </View>
                        ))}
                      </View>
                    </If>

                    <If when={!isWalkthrough() || filteredSections().length > 0}>
                      <View class="flex flex-col gap-1">
                        <If when={isWalkthrough()}>
                          <Text class="px-2 pt-2 text-xs font-semibold text-md-sys-color-on-surface-variant">
                            通用技巧
                          </Text>
                        </If>
                        <If when={!isWalkthrough() && filteredSections().length === 0}>
                          <Text
                            testID="guide-outline-empty"
                            class="px-2 py-4 text-xs text-md-sys-color-on-surface-variant"
                          >
                            没有匹配的技巧分类
                          </Text>
                        </If>
                        {filteredSections().map((section) => {
                          const selected = () => selectedSectionId() === section.id;
                          return (
                            <Button
                              testID={"guide-outline-section-" + section.id}
                              selected={selected()}
                              onPress={() => selectSection(section.id)}
                              class={
                                "flex flex-row items-center rounded-2xl px-3 py-2 text-left " +
                                (selected()
                                  ? "bg-md-sys-color-secondary-container"
                                  : "hover:bg-md-sys-color-on-surface/8")
                              }
                            >
                              <Text
                                class={
                                  "min-w-0 flex-1 text-left text-xs font-medium " +
                                  (selected()
                                    ? "text-md-sys-color-on-secondary-container"
                                    : "text-md-sys-color-on-surface")
                                }
                              >
                                {section.title}
                              </Text>
                            </Button>
                          );
                        })}
                      </View>
                    </If>

                    <ReferencesBlock
                      references={current().references}
                      onOpenUrl={openUrl}
                    />
                  </Scroll>

                  {/* Right reading pane */}
                  <Scroll
                    testID="guide-detail"
                    class="flex-1 min-w-0 min-h-0 bg-md-sys-color-background"
                    contentClass="flex flex-col gap-3 p-5"
                  >
                    <If when={activeSection() !== null}>
                      {() => (
                        <ReferenceSectionPane
                          section={activeSection()!}
                          failedImages={failedImages()}
                          onImageFailed={markImageFailed}
                          onOpenUrl={openUrl}
                        />
                      )}
                    </If>

                    <If when={activeSection() === null && isWalkthrough() && activeNode() !== null}>
                      {() => {
                        const node = () => activeNode()!;
                        const ownPendingMissables = () =>
                          node().events.filter(
                            (event) => event.missable && event.status === "pending",
                          );
                        const reminders = () => crossNodeReminders(node());

                        return (
                          <View
                            testID={"guide-node-detail-" + node().id}
                            class="flex flex-col gap-3"
                          >
                            {/* Node header */}
                            <View class="flex flex-col gap-2 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-4">
                              <If when={node().chapter !== "" || node().branch !== ""}>
                                <Text class="text-xs text-md-sys-color-on-surface-variant">
                                  {[node().chapter, node().branch].filter(Boolean).join(" · ")}
                                </Text>
                              </If>
                              <View class="flex flex-row flex-wrap items-center gap-2">
                                <Text class="min-w-0 flex-1 text-lg font-semibold text-md-sys-color-on-surface">
                                  {node().title}
                                </Text>
                                <View
                                  testID="guide-node-status-badge"
                                  class="rounded-full bg-md-sys-color-secondary-container px-2.5 py-0.5"
                                >
                                  <Text class="text-xs font-medium text-md-sys-color-on-secondary-container">
                                    {`${nodeStatusIcon[node().status]} ${nodeStatusLabel[node().status]}`}
                                  </Text>
                                </View>
                                <If when={node().missed_count > 0}>
                                  <View
                                    testID="guide-node-missed-badge"
                                    class="rounded-full bg-destructive/12 px-2.5 py-0.5"
                                  >
                                    <Text class="text-xs font-medium text-destructive">
                                      {`含 ${node().missed_count} 项已错过`}
                                    </Text>
                                  </View>
                                </If>
                              </View>
                              <If when={node().summary !== ""}>
                                <Text class="text-sm text-md-sys-color-on-surface-variant">
                                  {node().summary}
                                </Text>
                              </If>
                              <View class="flex flex-row flex-wrap items-center gap-2 pt-1">
                                <Button
                                  testID="guide-complete-node"
                                  disabled={busy() || node().status === "completed"}
                                  onPress={() =>
                                    void applyChange({
                                      action: "complete_node",
                                      node_id: node().id,
                                    })
                                  }
                                  class={primaryButton}
                                >
                                  完成当前节点
                                </Button>
                                <If when={!node().has_events}>
                                  <View
                                    testID="guide-zero-event-status"
                                    class="flex flex-row flex-wrap items-center gap-1.5"
                                  >
                                    {(
                                      ["not_started", "in_progress", "completed"] as NodeStatus[]
                                    ).map((status) => (
                                      <Button
                                        testID={"guide-node-state-" + status}
                                        disabled={busy()}
                                        selected={node().status === status}
                                        onPress={() =>
                                          void applyChange({
                                            action: "set_zero_event_node_status",
                                            node_id: node().id,
                                            status,
                                          })
                                        }
                                        class={statePillClass(
                                          node().status === status,
                                          status === "completed" ? "done" : "default",
                                        )}
                                      >
                                        {nodeStatusLabel[status]}
                                      </Button>
                                    ))}
                                  </View>
                                </If>
                              </View>
                            </View>

                            {/* Pinned missable & cross-node deadline warnings */}
                            <If
                              when={
                                ownPendingMissables().length > 0 || reminders().length > 0
                              }
                            >
                              <View
                                testID="guide-missable-warnings"
                                class="flex flex-col gap-2 rounded-2xl border border-destructive/50 bg-destructive/8 p-3.5"
                              >
                                <Text class="text-xs font-semibold text-destructive">
                                  不可逆项提醒
                                </Text>
                                {ownPendingMissables().map((event) => (
                                  <View
                                    testID={"guide-own-warning-" + event.id}
                                    class="flex flex-col gap-0.5 rounded-xl bg-md-sys-color-panel/90 px-3 py-2"
                                  >
                                    <Text class="text-xs font-medium text-md-sys-color-on-surface">
                                      {event.title}
                                    </Text>
                                    <If when={Boolean(event.action_hint)}>
                                      <Text class="text-xs text-md-sys-color-on-surface-variant">
                                        {event.action_hint ?? ""}
                                      </Text>
                                    </If>
                                  </View>
                                ))}
                                {reminders().map((reminder) => (
                                  <Button
                                    testID={"guide-deadline-reminder-" + reminder.event_id}
                                    onPress={() => selectNode(reminder.owner_node_id, true)}
                                    class="flex flex-col items-start gap-0.5 rounded-xl border border-destructive/30 bg-md-sys-color-panel/90 px-3 py-2 hover:bg-md-sys-color-on-surface/8"
                                  >
                                    <Text class="text-left text-xs font-medium text-destructive">
                                      {`跨节点截止：${reminder.event_title}（来自：${reminder.owner_node_title}）`}
                                    </Text>
                                    <If when={Boolean(reminder.action_hint)}>
                                      <Text class="text-left text-xs text-md-sys-color-on-surface-variant">
                                        {reminder.action_hint ?? ""}
                                      </Text>
                                    </If>
                                  </Button>
                                ))}
                              </View>
                            </If>

                            {/* Predecessor / successor navigation chips */}
                            <If
                              when={
                                node().predecessors.length > 0 ||
                                node().successors.length > 0
                              }
                            >
                              <View class="flex flex-col gap-1.5 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-panel px-3.5 py-2.5">
                                <If when={node().predecessors.length > 0}>
                                  <View class="flex flex-row flex-wrap items-center gap-1.5">
                                    <Text class="text-xs text-md-sys-color-on-surface-variant">
                                      前置：
                                    </Text>
                                    {node().predecessors.map((predId) => (
                                      <Button
                                        testID={"guide-pred-" + predId}
                                        onPress={() => selectNode(predId, true)}
                                        class={chipButtonClass}
                                      >
                                        {"← " + (nodeTitleById()[predId] ?? predId)}
                                      </Button>
                                    ))}
                                  </View>
                                </If>
                                <If when={node().successors.length > 0}>
                                  <View class="flex flex-row flex-wrap items-center gap-1.5">
                                    <Text class="text-xs text-md-sys-color-on-surface-variant">
                                      后续：
                                    </Text>
                                    {node().successors.map((succId) => (
                                      <Button
                                        testID={"guide-succ-" + succId}
                                        onPress={() => selectNode(succId, true)}
                                        class={chipButtonClass}
                                      >
                                        {(nodeTitleById()[succId] ?? succId) + " →"}
                                      </Button>
                                    ))}
                                  </View>
                                </If>
                              </View>
                            </If>

                            {/* Events */}
                            <If when={node().events.length === 0}>
                              <View class="rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-4">
                                <Text class="text-xs text-md-sys-color-on-surface-variant">
                                  该节点没有细分事件，可直接切换节点状态或点击「完成当前节点」。
                                </Text>
                              </View>
                            </If>
                            {node().events.map((event) => (
                              <EventCard
                                event={event}
                                currentNodeId={node().id}
                                nodeTitleById={nodeTitleById()}
                                spoilerExpanded={Boolean(expandedSpoilers()[event.id])}
                                failedImages={failedImages()}
                                busy={busy()}
                                onToggleSpoiler={() => toggleSpoiler(event.id)}
                                onSetStatus={(status) =>
                                  void applyChange({
                                    action: "set_event",
                                    event_id: event.id,
                                    status,
                                  })
                                }
                                onJumpNode={(targetId) => selectNode(targetId, true)}
                                onImageFailed={markImageFailed}
                                onOpenUrl={openUrl}
                              />
                            ))}
                          </View>
                        );
                      }}
                    </If>
                  </Scroll>
                </View>
              </View>
            );
          }}
        </If>
      </View>
    </Window>
  );
}
