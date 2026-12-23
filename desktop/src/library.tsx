import {
  computed,
  effect,
  Image,
  linkedSignal,
  resource,
  Scroll,
  signal,
  untracked,
  Text,
  View,
  type ImageAsset,
  type ScrollEvent,
  type ScrollRef,
  type WheelEvent,
} from "nsh";
import { Button, Checkbox, Input, MenuItem, Popover, Scrollbar } from "nsh/base";
import type { DriveSettings, GameOverview, LaunchChoice, ToolRequest } from "desktop-native";
import {
  activeFilterLabels,
  EMPTY_LIBRARY_FILTERS,
  filterLibraryEntries,
  formatDateTime,
  formatDuration,
  formatPlayedTime,
  hasActiveFilters,
  libraryEmptyText,
  libraryStatus,
  type LibraryFilters,
} from "./format";
import { errorText, launchSummary, toolStates } from "./launch";
import type { LibraryApi } from "./library-api";
import { nativeLibraryApi } from "./library-api";
import {
  EntryPickerDialog,
  GameFormDialog,
  type GameFormResult,
  type GameFormTarget,
} from "./library-form";
import { HistoryDialog, LaunchDialog, type HistoryState, type LaunchDialogState } from "./library-launch";
import {
  dialogClass,
  iconButtonLarge,
  menuItemClass,
  menuItemDisabledClass,
  menuItemHintDisabledClass,
  menuItemTextClass,
  popupClass,
  primaryButtonRecipe,
  secondaryButton,
} from "./library-styles";
import { useSurfaceMode } from "./skins";
import { SkinPrimaryButton } from "./skins/skin-primary-button";
import { activeSkin } from "./theme";
import { AppTopBar, type Page } from "./app-top-bar";
import { Icon, icons } from "./icons";
import type { GameSummary } from "./library-types";
import { defaultVersion, kinds, libraryView, release, type Catalog } from "./cheat-library";
import { nativeCheatsApi, type CheatPlan, type CheatsApi } from "./cheats-api";
import { DriveSettingsDialog } from "./drive-settings";
import { SaveDialog } from "./save-dialog";
import { checkDrive, driveConfiguredMessage } from "./saves";
import { nativeSavesApi, type SavesApi } from "./saves-api";
import { nativeCoversApi, type CoversApi } from "./covers-api";
import { setActivity } from "./activity";

/** The play statistics of the selected entry, while they load. */
type StatsState =
  | { state: "loading" }
  | { state: "ready"; stats: { last_played_unix_ms?: number | null; total_played_ms: number } }
  | { state: "error" };

/** Summary text and entry button label for a game's guide row in the detail panel. */
export function guideSummary(
  game: Pick<GameOverview, "guide_kind" | "guide_total_nodes" | "guide_completed_nodes">,
): {
  kind: "walkthrough" | "reference" | "none";
  label: string;
  buttonLabel: string;
  percent: number | null;
} {
  if (game.guide_kind === "walkthrough") {
    const total = game.guide_total_nodes ?? 0;
    const completed = game.guide_completed_nodes ?? 0;
    const percent = total > 0 ? Math.floor((completed * 100) / total) : 0;
    return {
      kind: "walkthrough",
      label: `攻略进度 ${completed}/${total} 节点（${percent}%）`,
      buttonLabel: "查看攻略",
      percent,
    };
  }
  if (game.guide_kind === "reference") {
    return {
      kind: "reference",
      label: "参考攻略",
      buttonLabel: "查看攻略",
      percent: null,
    };
  }
  return {
    kind: "none",
    label: "未添加攻略",
    buttonLabel: "添加攻略",
    percent: null,
  };
}

/** Whether two library overview snapshots match on every field displayed by the library page. */
export function libraryOverviewUnchanged(
  previous: readonly GameOverview[],
  next: readonly GameOverview[],
): boolean {
  return (
    next.length === previous.length &&
    next.every((game, index) => {
      const old = previous[index];
      return (
        old !== undefined &&
        game.id === old.id &&
        game.title === old.title &&
        game.has_cover === old.has_cover &&
        game.installed === old.installed &&
        game.added_unix_ms === old.added_unix_ms &&
        game.has_cheats === old.has_cheats &&
        game.liked === old.liked &&
        (game.guide_kind ?? null) === (old.guide_kind ?? null) &&
        (game.guide_total_nodes ?? null) === (old.guide_total_nodes ?? null) &&
        (game.guide_completed_nodes ?? null) === (old.guide_completed_nodes ?? null)
      );
    })
  );
}

const WINDOWS_WHEEL_LINE_POINTS = 16;

/**
 * Computes the next horizontal scroll offset for the game carousel from a wheel event.
 * Returns `null` when Ctrl is held (zoom), when the carousel cannot scroll horizontally,
 * or when the clamped offset would not meaningfully change.
 */
export function carouselWheelTarget(
  currentX: number,
  maxScrollX: number,
  event: Pick<WheelEvent, "delta" | "deltaMode" | "modifiers">,
): number | null {
  if (event.modifiers.control || !(maxScrollX > 0.5)) return null;
  const raw = Math.abs(event.delta.x) > Math.abs(event.delta.y) ? event.delta.x : event.delta.y;
  if (raw === 0) return null;
  const deltaPoints = event.deltaMode === "lines" ? raw * WINDOWS_WHEEL_LINE_POINTS : raw;
  const base = Math.max(0, Math.min(maxScrollX, currentX));
  const next = Math.max(0, Math.min(maxScrollX, base + deltaPoints));
  return Math.abs(next - base) < 0.5 ? null : next;
}

// The carousel renders every card directly; selection is read through accessors so the styles
// follow the selected game.
function GameCard(props: {
  game: () => GameOverview;
  selected: () => boolean;
  summary: () => string | undefined;
  cover: () => string | undefined;
  onSelect: () => void;
}) {
  const cardRecipe = () => {
    const skin = activeSkin();
    if (!skin) return null;
    const mode = useSurfaceMode();
    return props.selected() ? skin.recipes.cardSelected(mode) : skin.recipes.card(mode);
  };
  const selectedOverlay = () =>
    props.selected() ? (activeSkin()?.ornaments.selectedCardOverlay ?? null) : null;

  return (
    <Button
      testID={"game-card-" + props.game().id}
      accessibilityLabel={props.game().title}
      selected={props.selected()}
      onPress={props.onSelect}
      class={
        cardRecipe()
          ? ["relative w-44 shrink-0 flex-col rounded-2xl p-2 text-left", cardRecipe()!.class]
              .filter(Boolean)
              .join(" ")
          : "relative w-44 shrink-0 flex-col rounded-2xl border p-2 text-left " +
            (props.selected()
              ? "border-2 border-md-sys-color-primary bg-md-sys-color-card-selected"
              : "border-md-sys-color-outline-variant bg-md-sys-color-card hover:border-md-sys-color-primary/60 active:bg-md-sys-color-on-surface/8")
      }
      style={cardRecipe()?.style}
      hoverStyle={cardRecipe()?.hoverStyle}
      activeStyle={cardRecipe()?.activeStyle}
      focusStyle={cardRecipe()?.focusStyle}
      focusVisibleStyle={cardRecipe()?.focusVisibleStyle}
      disabledStyle={cardRecipe()?.disabledStyle}
    >
      <View class="relative h-52 w-full overflow-hidden rounded-[10px]">
        <If when={props.cover() !== undefined}>
          <Image
            testID={"card-cover-" + props.game().id}
            accessibilityLabel={props.game().title + " 封面"}
            src={props.cover()!}
            class="h-full w-full"
            style={{ objectFit: "cover" }}
          />
        </If>
        <If when={props.cover() === undefined}>
          <View class="h-full w-full items-center justify-center bg-md-sys-color-surface-container-high p-2">
            <Text
              class="text-center text-sm text-md-sys-color-on-surface-variant"
              style={{ numberOfLines: 3 }}
            >
              {props.game().title}
            </Text>
          </View>
        </If>
        <If when={props.game().liked}>
          <View
            testID={"like-badge-" + props.game().id}
            style={{
              position: "absolute",
              top: 8,
              right: 8,
              width: 28,
              height: 28,
              borderRadius: 14,
              alignItems: "center",
              justifyContent: "center",
              backgroundColor: "rgba(18, 20, 26, 0.62)",
              borderWidth: 1,
              borderColor: "rgba(255, 255, 255, 0.24)",
              boxShadow: "0 2px 6px rgba(0, 0, 0, 0.28)",
              pointerEvents: "none",
            }}
          >
            <Icon src={icons.favorite} class="h-4 w-4" style={{ tintColor: "#F43F5E" }} />
          </View>
        </If>
      </View>
      <View class="flex flex-row items-center gap-1 px-1.5 pb-1 pt-2.5">
        <Text
          class="flex-1 text-sm font-medium text-md-sys-color-on-surface"
          style={{ numberOfLines: 1, textOverflow: "ellipsis" }}
        >
          {props.game().title}
        </Text>
        <If when={!!props.summary()}>
          <View testID={"cheat-badge-" + props.game().id} tooltip={props.summary()}>
            <Text class="text-xs text-md-sys-color-primary">✦</Text>
          </View>
        </If>
      </View>
      <If when={selectedOverlay()}>{(render) => render()()}</If>
    </Button>
  );
}

function EmptyState(props: {
  archived: boolean;
  query: string;
  filters: LibraryFilters;
  onClearFilters: () => void;
  onImport: () => void;
}) {
  const heading = () => libraryEmptyText(props.archived, props.query, props.filters);
  const filteredOut = () => Boolean(props.query.trim()) || hasActiveFilters(props.filters);
  const btn = () => primaryButtonRecipe();
  return (
    <View testID="library-empty" class="flex flex-1 flex-col items-center justify-center gap-3 p-8">
      <Text class="text-lg font-semibold text-md-sys-color-on-surface">{heading()}</Text>
      <If when={!props.archived && !filteredOut()}>
        <Text class="text-sm text-md-sys-color-on-surface-variant">
          添加本地游戏程序，启动器会记录游玩历史。
        </Text>
        <Button
          testID="empty-import-game"
          onPress={props.onImport}
          class={btn().class}
          style={btn().style}
          hoverStyle={btn().hoverStyle}
          activeStyle={btn().activeStyle}
          focusStyle={btn().focusStyle}
          focusVisibleStyle={btn().focusVisibleStyle}
          disabledStyle={btn().disabledStyle}
        >
          <Icon src={icons.add} class="tint-md-sys-color-on-primary" />
          <Text class="text-sm font-medium text-md-sys-color-on-primary">导入本地游戏</Text>
        </Button>
      </If>
      <If when={hasActiveFilters(props.filters)}>
        <Button testID="empty-clear-filters" onPress={props.onClearFilters} class={secondaryButton}>
          <Text class="text-sm font-medium text-md-sys-color-on-surface">清除筛选</Text>
        </Button>
      </If>
    </View>
  );
}

/** One row of the game's action menu: an enabled row answers the pointer, a disabled one dims and can show why. */
function MenuAction(props: {
  testID: string;
  label: string;
  disabled?: boolean;
  reason?: string;
  onSelect: () => void;
}) {
  const disabled = props.disabled === true;
  const hint = disabled ? (props.reason ?? "") : "";
  return (
    <MenuItem
      testID={props.testID}
      disabled={disabled}
      onSelect={props.onSelect}
      class={
        disabled
          ? hint !== ""
            ? menuItemHintDisabledClass
            : menuItemDisabledClass
          : menuItemClass
      }
    >
      <View class="flex flex-col">
        <Text class={menuItemTextClass(disabled)}>{props.label}</Text>
        <If when={hint !== ""}>
          <Text testID={props.testID + "-reason"} class="text-xs text-md-sys-color-on-surface-variant">
            {hint}
          </Text>
        </If>
      </View>
    </MenuItem>
  );
}

function DetailPanel(props: {
  game: GameOverview;
  archived: boolean;
  stats: StatsState;
  busy: boolean;
  launching: boolean;
  actionsOpen: boolean;
  plan: CheatPlan | null;
  cheatNotice: string;
  onActionsOpen: (open: boolean) => void;
  onPlay: () => void;
  onToggleLike: () => void;
  onHistory: () => void;
  onEdit: () => void;
  onArchive: () => void;
  onManageCheats: () => void;
  onOpenGuide: () => void;
  onOpenScreenshots: () => void;
  onSaves: () => void;
  onLink: () => void;
  onCheatOpenRunning: () => void;
}) {
  const reason = () => (props.archived ? "游戏已归档" : !props.game.installed ? "未配置本机安装" : "");
  const notice = () => reason() || props.cheatNotice;
  const tool = () => props.plan?.tool ?? null;
  // A plan that has not loaded yet cannot say what would open.
  const toolReason = () =>
    reason() || (!props.plan ? "正在读取默认金手指" : props.plan.reason ?? "");
  const lastPlayed = () =>
    props.stats.state === "loading"
      ? "读取中…"
      : props.stats.state === "error"
        ? "无法读取"
        : formatPlayedTime(props.stats.stats.last_played_unix_ms);
  const totalPlayed = () =>
    props.stats.state === "loading"
      ? "读取中…"
      : props.stats.state === "error"
        ? "无法读取"
        : formatDuration(props.stats.stats.total_played_ms);
  const added = () => {
    const at = props.game.added_unix_ms;
    return at === null || at === undefined ? "未知" : formatDateTime(at);
  };
  const guide = () => guideSummary(props.game);
  const stat = (icon: ImageAsset, label: string, value: string, testID: string) => (
    <View class="flex flex-1 flex-col gap-1.5">
      <View class="flex flex-row items-center gap-1.5">
        <Icon src={icon} class="h-[18px] w-[18px] tint-md-sys-color-on-surface-variant" />
        <Text class="text-[13px] text-md-sys-color-on-surface-variant">{label}</Text>
      </View>
      <View testID={testID} class="pl-6">
        <Text class="text-[15px] font-medium text-md-sys-color-on-surface">{value}</Text>
      </View>
    </View>
  );

  const plaqueRecipe = () => activeSkin()?.recipes.plaque(useSurfaceMode()) ?? null;
  const titleRecipe = () => activeSkin()?.recipes.displayTitle() ?? null;
  const dividerRecipe = () => activeSkin()?.recipes.divider() ?? null;
  const watermark = () => activeSkin()?.ornaments.detailPanelWatermark ?? null;

  return (
    <View
      testID="selected-game"
      class={
        plaqueRecipe()
          ? ["relative flex shrink-0 flex-col rounded-3xl px-8 py-4", plaqueRecipe()!.class]
              .filter(Boolean)
              .join(" ")
          : "relative flex shrink-0 flex-col rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel px-8 py-4"
      }
      style={plaqueRecipe()?.style}
      hoverStyle={plaqueRecipe()?.hoverStyle}
      activeStyle={plaqueRecipe()?.activeStyle}
      focusStyle={plaqueRecipe()?.focusStyle}
      focusVisibleStyle={plaqueRecipe()?.focusVisibleStyle}
      disabledStyle={plaqueRecipe()?.disabledStyle}
    >
      <If when={watermark()}>{(render) => render()()}</If>
      <View class="flex flex-row items-center justify-between gap-4">
        <View testID="selected-title" class="flex-1 min-w-0">
          <Text
            class={[
              "text-[30px] font-bold leading-tight tracking-tight text-md-sys-color-on-surface",
              titleRecipe()?.class,
            ]
              .filter(Boolean)
              .join(" ")}
            style={[{ numberOfLines: 1, textOverflow: "ellipsis" }, titleRecipe()?.style]}
          >
            {props.game.title}
          </Text>
        </View>
        <View class="flex flex-row shrink-0 items-center gap-3">
          <SkinPrimaryButton
            testID="play-game"
            accessibilityLabel={
              (props.plan?.always && tool() ? "使用金手指启动 " : "正常启动 ") + props.game.title
            }
            disabled={reason() !== "" || props.busy || props.launching}
            onPress={props.onPlay}
            class="h-11 px-6"
          >
            <Icon src={icons.playArrow} class="h-[20px] w-[20px] tint-md-sys-color-on-primary" />
            <Text class="text-sm font-semibold text-md-sys-color-on-primary">
              {props.launching ? "正在启动…" : "启动游戏"}
            </Text>
          </SkinPrimaryButton>
          <Button
            testID="toggle-like"
            accessibilityLabel={(props.game.liked ? "取消收藏 " : "收藏 ") + props.game.title}
            tooltip={props.game.liked ? "取消收藏" : "收藏"}
            selected={props.game.liked}
            disabled={props.busy}
            onPress={props.onToggleLike}
            class={
              props.game.liked
                ? "h-11 w-11 items-center justify-center rounded-full border disabled:opacity-50"
                : iconButtonLarge
            }
            style={
              props.game.liked
                ? {
                    backgroundColor: "rgba(225, 29, 72, 0.14)",
                    borderColor: "rgba(225, 29, 72, 0.34)",
                  }
                : undefined
            }
            hoverStyle={
              props.game.liked ? { backgroundColor: "rgba(225, 29, 72, 0.22)" } : undefined
            }
            activeStyle={
              props.game.liked ? { backgroundColor: "rgba(225, 29, 72, 0.28)" } : undefined
            }
          >
            <Icon
              src={props.game.liked ? icons.favorite : icons.favoriteBorder}
              class={props.game.liked ? undefined : "tint-md-sys-color-on-secondary-container"}
              style={props.game.liked ? { tintColor: "#E11D48" } : undefined}
            />
          </Button>
          <Popover
            open={props.actionsOpen}
            onOpenChange={(event) => props.onActionsOpen(event.open)}
            placement="bottom"
            align="end"
            popupClass={popupClass}
            trigger={
              <Button
                testID="game-more"
                accessibilityLabel="当前游戏的更多操作"
                disabled={props.busy}
                class={iconButtonLarge}
              >
                <Icon src={icons.moreHoriz} class="tint-md-sys-color-on-secondary-container" />
              </Button>
            }
          >
            <View class="flex flex-col">
              <MenuAction
                testID="action-history"
                label="游玩记录"
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onHistory();
                }}
              />
              <MenuAction
                testID="action-manage-cheats"
                label="管理金手指"
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onManageCheats();
                }}
              />
              <MenuAction
                testID="action-cheat-open"
                label="打开金手指（游戏运行中）"
                disabled={toolReason() !== ""}
                reason={toolReason()}
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onCheatOpenRunning();
                }}
              />
              <MenuAction
                testID="action-open-screenshots"
                label="打开截图文件夹"
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onOpenScreenshots();
                }}
              />
              <If when={!props.archived}>
                <MenuAction
                  testID="action-edit"
                  label={props.game.installed ? "编辑" : "配置本机安装"}
                  onSelect={() => {
                    props.onActionsOpen(false);
                    props.onEdit();
                  }}
                />
              </If>
              <If when={!props.archived && props.game.installed}>
                <MenuAction
                  testID="action-saves"
                  label="存档"
                  onSelect={() => {
                    props.onActionsOpen(false);
                    props.onSaves();
                  }}
                />
              </If>
              <If when={props.game.installed}>
                <MenuAction
                  testID="action-link"
                  label="关联条目"
                  onSelect={() => {
                    props.onActionsOpen(false);
                    props.onLink();
                  }}
                />
              </If>
              <MenuAction
                testID="action-archive"
                label={props.archived ? "恢复" : "归档"}
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onArchive();
                }}
              />
            </View>
          </Popover>
        </View>
      </View>

      {/* One fixed-height line: the panel keeps its height whether the entry has a reason/notice or not. */}
      <View class="mt-1.5 h-[18px] shrink-0">
        <If when={notice() !== ""}>
          <View testID={reason() !== "" ? "play-reason" : "cheat-notice"}>
            <Text
              class="text-[13px] text-md-sys-color-on-surface-variant"
              style={{ numberOfLines: 1, textOverflow: "ellipsis" }}
            >
              {notice()}
            </Text>
          </View>
        </If>
      </View>

      <View
        class={
          dividerRecipe()
            ? ["my-2.5", dividerRecipe()!.class].filter(Boolean).join(" ")
            : "my-2.5 h-px bg-md-sys-color-outline-variant"
        }
        style={dividerRecipe()?.style}
      />
      <View class="flex flex-row gap-6">
        {stat(icons.calendarMonth, "添加时间", added(), "game-added")}
        {stat(icons.history, "最近游玩", lastPlayed(), "game-last-played")}
        {stat(icons.timer, "累计游玩时长", totalPlayed(), "game-total-played")}
      </View>

      <View class="mt-2.5 flex flex-col gap-2.5">
        <View
          class={
            dividerRecipe()
              ? dividerRecipe()!.class
              : "h-px bg-md-sys-color-outline-variant"
          }
          style={dividerRecipe()?.style}
        />
        <View testID="guide-summary" class="flex h-8 flex-row items-center justify-between gap-4">
          <View class="flex min-w-0 flex-1 flex-row items-center gap-3">
            <Text
              testID="guide-summary-text"
              class="text-[13px] font-medium text-md-sys-color-on-surface-variant"
              style={{ numberOfLines: 1, textOverflow: "ellipsis" }}
            >
              {guide().label}
            </Text>
            <If when={guide().kind === "walkthrough"}>
              <View
                testID="guide-progress-bar"
                class="h-1.5 w-32 shrink-0 overflow-hidden rounded-full bg-md-sys-color-outline-variant"
              >
                <View
                  class="h-full rounded-full bg-md-sys-color-primary"
                  style={{ width: `${Math.max(0, Math.min(100, guide().percent ?? 0))}%` }}
                />
              </View>
            </If>
          </View>
          <Button
            testID="guide-entry"
            accessibilityLabel={guide().buttonLabel}
            onPress={props.onOpenGuide}
            class="h-8 shrink-0 flex-row items-center justify-center rounded-full bg-md-sys-color-secondary-container px-4 text-xs font-medium text-md-sys-color-on-secondary-container hover:bg-md-sys-color-on-secondary-container/10 active:bg-md-sys-color-on-secondary-container/16"
          >
            <Text class="text-xs font-medium text-md-sys-color-on-secondary-container">
              {guide().buttonLabel}
            </Text>
          </Button>
        </View>
      </View>
    </View>
  );
}

/** The game library page: search, carousel of entries, the selected entry's detail card and the dialogs they open. */
export function LibraryPage(props: {
  /** The page shown, for the top app bar's navigation pills (absent when the page is mounted alone). */
  page?: Page;
  onPage?: (page: Page) => void;
  api?: LibraryApi;
  cheatsApi?: CheatsApi;
  savesApi?: SavesApi;
  coversApi?: CoversApi;
  onOpenCheats?: (gameId: number) => void;
  /** Follows a launched game in the reference window, so the toggle key opens it. */
  onFollowReference?: (gameId: number) => Promise<void> | void;
  /** Opens or focuses the standalone guide window for a game. */
  onOpenGuide?: (gameId: number) => void;
  /** Incremented when the in-process guide window changes guide data or progress. */
  guideRevision?: () => number;
}) {
  const api = props.api ?? nativeLibraryApi();
  const cheats = props.cheatsApi ?? nativeCheatsApi();
  const saves = props.savesApi ?? nativeSavesApi();
  const covers = props.coversApi ?? nativeCoversApi();

  const entries = signal<GameOverview[]>([]);
  const cheatCatalog = signal<Catalog | null>(null);
  const search = signal("");
  const filters = signal<LibraryFilters>({ ...EMPTY_LIBRARY_FILTERS });
  const filterOpen = signal(false);
  const showingArchive = signal(false);
  const selectedId = signal<number | null>(null);
  const status = signal("正在读取游戏库…");
  const initialLoading = signal(true);
  const busy = signal(false);
  const loadingSelected = signal(false);
  const actionsOpen = signal(false);
  let carouselOffsetX = 0;
  let carouselWheelTargetX: number | null = null;
  let carouselLastWheelAt = 0;
  const statsRefresh = signal(0);
  const coverEpoch = signal(0);
  const coverImages = signal<Record<number, string>>({});
  const requestedCovers = new Set<string>();

  const pickerOpen = signal(false);
  const linkSource = signal<GameOverview | null>(null);
  const form = signal<GameFormTarget | null>(null);
  const launchDialog = signal<LaunchDialogState | null>(null);
  const launchVersion = signal("");
  const launching = signal(false);
  const history = signal<HistoryState | null>(null);
  const saveDialog = signal<GameSummary | null>(null);
  const driveDialog = signal<DriveSettings | null>(null);

  let loadVersion = 0;
  let checking = false;
  let recheckQueued = false;

  const activeFilterCount = computed(() => activeFilterLabels(filters()).length);
  const filtered = computed(() => filterLibraryEntries(entries(), search(), filters()));
  // `<Scroll testID="library-list">` unmounts inside `<If>` when loading or empty, and nsh does
  // not call `ref(null)` on unmount; key these signals on `carouselActive` so remounts start at 0.
  const carouselActive = computed(() => !initialLoading() && filtered().length > 0);
  const carouselScroll = linkedSignal<ScrollRef | null>(() => {
    carouselActive();
    return null;
  });
  const carouselViewportWidth = linkedSignal(() => {
    carouselActive();
    return 0;
  });
  const carouselContentWidth = linkedSignal(() => {
    carouselActive();
    return 0;
  });
  const carouselMaxScrollX = computed(() =>
    Math.max(0, carouselContentWidth() - carouselViewportWidth()),
  );
  const carouselCanScroll = computed(() => carouselMaxScrollX() > 0.5);

  const resetCarouselScrollState = () => {
    carouselOffsetX = 0;
    carouselWheelTargetX = null;
    carouselLastWheelAt = 0;
  };

  effect(() => {
    if (!carouselActive()) {
      resetCarouselScrollState();
      return;
    }
    // Keep cached offsets clamped when viewport or content width shrinks (e.g. search filtering).
    const max = carouselMaxScrollX();
    if (carouselOffsetX > max) carouselOffsetX = max;
    if (carouselWheelTargetX !== null && carouselWheelTargetX > max) {
      carouselWheelTargetX = max;
    }
  });

  const attachCarouselScroll = (node: ScrollRef) => {
    if (untracked(carouselScroll) !== node) {
      resetCarouselScrollState();
    }
    carouselScroll.set(node);
  };

  const onCarouselScroll = (event: ScrollEvent) => {
    const actualMax = Math.max(0, event.contentSize.width - event.size.width);
    carouselOffsetX = event.offset.x;
    carouselViewportWidth.set(event.size.width);
    carouselContentWidth.set(event.contentSize.width);
    if (carouselWheelTargetX !== null) {
      const expected = Math.max(0, Math.min(actualMax, carouselWheelTargetX));
      if (Math.abs(event.offset.x - expected) < 1 || Date.now() - carouselLastWheelAt > 200) {
        carouselWheelTargetX = null;
      }
    }
  };

  const onCarouselWheel = (event: WheelEvent) => {
    const scroll = carouselScroll();
    if (!scroll) return;
    const max = carouselMaxScrollX();
    const now = Date.now();
    const base =
      carouselWheelTargetX !== null && now - carouselLastWheelAt <= 200
        ? carouselWheelTargetX
        : carouselOffsetX;
    const next = carouselWheelTarget(base, max, event);
    if (next === null) return;
    carouselWheelTargetX = next;
    carouselLastWheelAt = now;
    scroll.scrollTo({ x: next, animated: false });
  };
  const carouselWheelProps = () =>
    carouselCanScroll() ? { onWheel: onCarouselWheel } : {};
  const selected = computed(() => {
    const list = filtered();
    return list.find((game) => game.id === selectedId()) ?? list[0];
  });
  const selectedCover = computed(() => {
    const game = selected();
    return game?.has_cover ? coverImages()[game.id] : undefined;
  });
  // Covers are fetched once per game and reload; nsh's Image caches the decoded picture.
  effect(() => {
    const epoch = coverEpoch();
    const listed = entries();
    queueMicrotask(() => {
      void untracked(async () => {
        for (const game of listed) {
          if (!game.has_cover) continue;
          const key = game.id + ":" + epoch;
          if (requestedCovers.has(key)) continue;
          requestedCovers.add(key);
          try {
            const url = await covers.coverImage(game.id);
            if (url) coverImages.update((map) => ({ ...map, [game.id]: url }));
          } catch {
            // Keep the title placeholder when the cover cannot be read.
          }
        }
      });
    });
  });
  // The cheat summary shown on each card, as the old cheats modal decorated them.
  const cheatSummaries = computed(() => {
    const listed = cheatCatalog();
    const summaries = new Map<number, string>();
    if (!listed) return summaries;
    for (const group of libraryView(listed).groups) {
      if (!group.game || !group.items.length) continue;
      const lines = group.items.map((item) => {
        const choice = defaultVersion(item, group.game);
        return (choice ? "★ " + release(choice) + " " : "") + kinds[item.metadata.kind] + " · " + item.metadata.name;
      });
      summaries.set(group.game.id, group.items.length + " 份金手指资源\n" + lines.join("\n"));
    }
    return summaries;
  });
  // The key carries the selected game and a refresh tick: a new tick reloads the stats in place.
  const statsKey = computed(() => {
    const game = selected();
    return game ? game.id + ":" + statsRefresh() : undefined;
  });
  const statsGame = (key: string) => key.slice(0, key.indexOf(":"));
  const playStats = resource(statsKey, async (key) => ({
    key,
    stats: await api.playStats(Number(statsGame(key))),
  }));
  const stats = computed((): StatsState => {
    const key = statsKey();
    if (key === undefined) return { state: "loading" };
    if (playStats.error()) return { state: "error" };
    const value = playStats();
    if (value === undefined || statsGame(value.key) !== statsGame(key)) return { state: "loading" };
    return { state: "ready", stats: value.stats };
  });

  // The per-device cheat launch plan of the selected entry.
  const planRefresh = signal(0);
  const planKey = computed(() => {
    const id = selected()?.id;
    return id === undefined ? undefined : id + ":" + planRefresh();
  });
  const planGameId = (key: string) => Number(key.slice(0, key.indexOf(":")));
  const planResult = resource(planKey, async (key) => {
    const id = planGameId(key);
    try {
      return { key, plan: await api.cheatPlan(id) };
    } catch (error) {
      return {
        key,
        plan: {
          always: false,
          tool: null,
          reason: "无法读取默认金手指 · " + errorText(error),
        } satisfies CheatPlan,
      };
    }
  });
  const cheatPlan = computed((): CheatPlan | null => {
    const key = planKey();
    const value = planResult();
    return key !== undefined && value && value.key === key ? value.plan : null;
  });
  const cheatNotice = (): string => {
    const game = selected();
    if (!game || showingArchive() || !game.installed) return "";
    const plan = cheatPlan();
    if (!plan?.always) return "";
    return plan.tool
      ? "已启用金手指 · " + plan.tool.name + "（本机，启动游戏时自动拉起）"
      : "已启用金手指，但" + (plan.reason ?? "默认金手指不可用") + "，将正常启动。";
  };

  async function loadLibrary(message?: string, archived = showingArchive(), preferredId?: number): Promise<void> {
    const version = ++loadVersion;
    setActivity("library-load", true);
    busy.set(true);
    loadingSelected.set(true);
    try {
      const { entries: next } = await api.libraryOverview(archived);
      if (version !== loadVersion) return;
      entries.set(next);
      coverEpoch.update((count) => count + 1);
      showingArchive.set(archived);
      actionsOpen.set(false);
      filterOpen.set(false);
      const currentFilters = filters();
      const results = filterLibraryEntries(next, search(), currentFilters);
      const wanted = preferredId !== undefined ? preferredId : selectedId();
      selectedId.set((results.find((game) => game.id === wanted) ?? results[0])?.id ?? null);
      status.set(message ?? libraryStatus(results.length, archived, search(), currentFilters));
    } catch (error) {
      if (version !== loadVersion) return;
      status.set((message ? message + "。" : "") + "无法读取游戏库 · " + errorText(error));
    } finally {
      setActivity("library-load", false);
      if (version === loadVersion) {
        busy.set(false);
        loadingSelected.set(false);
        initialLoading.set(false);
        if (recheckQueued) {
          recheckQueued = false;
          void checkLibraryActivity();
        }
      }
    }
  }

  async function checkLibraryActivity(forceRecheck = false): Promise<void> {
    if (checking || busy() || initialLoading()) {
      if (forceRecheck) recheckQueued = true;
      return;
    }
    checking = true;
    recheckQueued = false;
    const version = loadVersion;
    const archived = showingArchive();
    try {
      const { entries: next } = await api.libraryOverview(archived);
      if (version !== loadVersion || busy()) return;
      if (!libraryOverviewUnchanged(entries(), next)) {
        entries.set(next);
        coverEpoch.update((count) => count + 1);
        const currentFilters = filters();
        status.set(
          libraryStatus(
            filterLibraryEntries(next, search(), currentFilters).length,
            archived,
            search(),
            currentFilters,
          ),
        );
      }
      statsRefresh.update((count) => count + 1);
    } catch (error) {
      console.warn("无法更新游戏库", error);
    } finally {
      checking = false;
      if (recheckQueued && !busy() && !initialLoading()) {
        recheckQueued = false;
        void checkLibraryActivity();
      }
    }
  }

  // Load once on mount, after the first render; read no signals so the load does not retrigger this effect.
  effect(() => {
    queueMicrotask(() => {
      void untracked(async () => {
        await loadLibrary();
        await initialiseDrive();
      });
    });
  });

  // Ask for the Drive path the first time, or sync the saved one on launch, as the old page did.
  async function initialiseDrive(): Promise<void> {
    try {
      const settings = await saves.driveSettings();
      if (!settings.confirmed) {
        driveDialog.set(settings);
      } else if (settings.root) {
        await loadLibrary(await checkDrive(saves));
      }
    } catch (error) {
      console.warn("无法读取 Drive 设置", error);
    }
  }

  async function refreshFromDrive(): Promise<void> {
    if (busy() || initialLoading()) return;
    busy.set(true);
    await loadLibrary(await checkDrive(saves));
  }

  async function openScreenshots(game: GameOverview): Promise<void> {
    try {
      await saves.openScreenshots(game.id);
    } catch (error) {
      status.set("无法打开截图文件夹 · " + errorText(error));
    }
  }

  // Cheat summaries and launch plans: read on mount and whenever the library page shows again
  // (it stays mounted while the cheats page is open, so changes made there are picked up).
  let seenLibraryPage = untracked(() => props.page === undefined || props.page === "library");
  effect(() => {
    const current = props.page;
    if (current !== undefined && current !== "library") {
      seenLibraryPage = false;
      filterOpen.set(false);
      actionsOpen.set(false);
      return;
    }
    const returning = !seenLibraryPage;
    seenLibraryPage = true;
    queueMicrotask(() => {
      void untracked(() => {
        if (returning) {
          planRefresh.update((count) => count + 1);
          void checkLibraryActivity(true);
        }
        void cheats.cheatCatalog().then(
          (catalog) => cheatCatalog.set(catalog),
          () => {},
        );
      });
    });
  });

  // Refresh immediately when the in-process guide window mutates guide data or progress.
  let seenGuideRevision = untracked(() => props.guideRevision?.() ?? 0);
  effect(() => {
    const revision = props.guideRevision?.();
    if (revision === undefined || revision === seenGuideRevision) return;
    seenGuideRevision = revision;
    queueMicrotask(() => {
      void untracked(() => checkLibraryActivity(true));
    });
  });

  // Keep the library in step with changes made elsewhere (the tracker recording a session, another window).
  effect(() => {
    const timer = setInterval(() => {
      void untracked(() => checkLibraryActivity());
    }, 2000);
    return () => clearInterval(timer);
  });

  function changeSearch(value: string): void {
    actionsOpen.set(false);
    search.set(value);
    const currentFilters = filters();
    status.set(
      libraryStatus(
        filterLibraryEntries(entries(), value, currentFilters).length,
        showingArchive(),
        value,
        currentFilters,
      ),
    );
  }

  function setFilter(key: keyof LibraryFilters, checked: boolean): void {
    actionsOpen.set(false);
    const next = { ...filters(), [key]: checked };
    filters.set(next);
    status.set(
      libraryStatus(
        filterLibraryEntries(entries(), search(), next).length,
        showingArchive(),
        search(),
        next,
      ),
    );
  }

  function clearFilters(): void {
    actionsOpen.set(false);
    const next = { ...EMPTY_LIBRARY_FILTERS };
    filters.set(next);
    status.set(
      libraryStatus(
        filterLibraryEntries(entries(), search(), next).length,
        showingArchive(),
        search(),
        next,
      ),
    );
  }

  function toggleArchive(): void {
    if (busy() || initialLoading()) return;
    actionsOpen.set(false);
    filterOpen.set(false);
    void loadLibrary(undefined, !showingArchive());
  }

  function openEntryPicker(): void {
    if (busy() || initialLoading() || showingArchive()) return;
    linkSource.set(null);
    pickerOpen.set(true);
  }

  function openLinkPicker(game: GameOverview): void {
    linkSource.set(game);
    pickerOpen.set(true);
  }

  async function toggleLiked(game: GameOverview): Promise<void> {
    if (busy() || initialLoading()) return;
    const nextLiked = !game.liked;
    const action = nextLiked ? "收藏" : "取消收藏";
    const archived = showingArchive();
    const prevSelectedId = selectedId();
    actionsOpen.set(false);
    busy.set(true);
    try {
      await api.setLiked(game.id, nextLiked);
    } catch (error) {
      status.set("无法" + action + " " + game.title + " · " + errorText(error));
      busy.set(false);
      return;
    }
    const preferredId = selectedId() === prevSelectedId ? game.id : undefined;
    await loadLibrary("已" + action + " " + game.title, archived, preferredId);
  }

  async function changeArchiveStatus(game: GameOverview, archived: boolean): Promise<void> {
    const action = archived ? "归档" : "恢复";
    busy.set(true);
    try {
      await api.setArchived(game.id, archived);
      await loadLibrary("已" + action + " " + game.title);
    } catch (error) {
      status.set("无法" + action + " " + game.title + " · " + errorText(error));
    } finally {
      busy.set(false);
    }
  }

  async function handleFormSaved(result: GameFormResult): Promise<void> {
    form.set(null);
    search.set("");
    filters.set({ ...EMPTY_LIBRARY_FILTERS });
    filterOpen.set(false);
    await loadLibrary(result.message, result.archived, result.added ? result.game.id : undefined);
  }

  async function launchForGame(
    game: GameSummary,
    choice: LaunchChoice,
    tool: ToolRequest | null,
  ): Promise<void> {
    launching.set(true);
    setActivity("library-launch", true);
    status.set(
      (tool ? "正在检查存档、保留恢复点并使用金手指启动 " : "正在检查存档并启动 ") + game.title + "…",
    );
    try {
      const outcome = await api.launchGame(game.id, choice, tool);
      if (outcome.status === "launched") {
        launchDialog.set(null);
        status.set(["已启动 " + game.title, ...launchSummary(outcome)].join(" · "));
        statsRefresh.update((count) => count + 1);
        // The reference window's toggle key opens the game being played.
        void Promise.resolve(props.onFollowReference?.(game.id)).catch(() => {});
        return;
      }
      if (outcome.status === "tool_blocked") {
        launchVersion.set("");
        launchDialog.set({ kind: "tool_blocked", game, message: outcome.message, tool, error: "" });
        status.set("未启动 " + game.title + " · " + outcome.message);
        return;
      }
      launchVersion.set("");
      launchDialog.set({
        kind: "needs_choice",
        game,
        message: outcome.message,
        local_save: outcome.local_save,
        can_share: outcome.can_share,
        versions: outcome.versions,
        heads: outcome.heads,
        tool,
        error: "",
      });
      status.set("请选择 " + game.title + " 的存档进度");
    } catch (error) {
      const text = errorText(error);
      status.set("无法启动 " + game.title + " · " + text);
      launchDialog.update((state) =>
        state && state.game.id === game.id ? { ...state, error: text } : state,
      );
    } finally {
      setActivity("library-launch", false);
      launching.set(false);
    }
  }

  async function launchSelected(): Promise<void> {
    const game = selected();
    if (!game || launching() || busy()) return;
    if (showingArchive() || !game.installed) return;
    actionsOpen.set(false);
    let plan = cheatPlan();
    if (!plan) {
      launching.set(true);
      setActivity("library-launch", true);
      try {
        plan = await api.cheatPlan(game.id);
      } catch {
        plan = null;
      } finally {
        setActivity("library-launch", false);
        launching.set(false);
      }
      if (busy() || showingArchive() || selected()?.id !== game.id) return;
    }
    const tool = plan?.always && plan.tool ? { resource: plan.tool.resource, version: plan.tool.version } : null;
    await launchForGame(game, { kind: "automatic" }, tool);
  }

  async function openCheatRunning(game: GameOverview): Promise<void> {
    const tool = cheatPlan()?.tool;
    if (!tool) return;
    status.set("正在为运行中的 " + game.title + " 打开 " + tool.name + "…");
    try {
      const result = await api.openCheatTool(game.id, {
        resource: tool.resource,
        version: tool.version,
      });
      status.set(result.name + " " + toolStates[result.state] + (result.message ? " · " + result.message : ""));
    } catch (error) {
      status.set("未能打开金手指 · " + errorText(error));
    }
  }

  function chooseLaunch(choice: LaunchChoice): void {
    const current = launchDialog();
    if (!current) return;
    void launchForGame(current.game, choice, current.tool);
  }

  async function openHistory(game: GameSummary): Promise<void> {
    history.set({ status: "loading", game });
    try {
      const [value, cheat] = await Promise.all([
        api.playStats(game.id),
        api.cheatHistory(game.id).then(
          (sessions) => ({ sessions }),
          (error) => ({ error: errorText(error) }),
        ),
      ]);
      history.update((state) =>
        state && state.game.id === game.id
          ? { status: "ready", game, stats: value, cheatHistory: cheat }
          : state,
      );
    } catch (error) {
      history.update((state) =>
        state && state.game.id === game.id
          ? { status: "error", game, error: errorText(error) }
          : state,
      );
    }
  }

  const carouselScrollbar = () => activeSkin()?.recipes.carouselScrollbar() ?? null;

  return (
    <View testID="page-library" class="flex flex-1 flex-col min-h-0 gap-5 px-8 py-6" style={{ position: "relative" }}>
      <If when={selectedCover() !== undefined && (activeSkin()?.allowCoverAmbientLight ?? true)}>
        <Image
          testID="cover-light"
          src={selectedCover()!}
          blurRadius={80}
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            width: "100%",
            height: "100%",
            opacity: 0.12,
            pointerEvents: "none",
            zIndex: 0,
          }}
        />
      </If>
      <View class="flex flex-1 flex-col min-h-0 gap-4" style={{ zIndex: 1 }}>
      <AppTopBar title="游戏库" page={props.page} onPage={props.onPage}>
        <If when={!showingArchive()}>
          <SkinPrimaryButton
            testID="add-game"
            disabled={busy() || initialLoading()}
            onPress={openEntryPicker}
          >
            <Icon src={icons.add} class="tint-md-sys-color-on-primary" />
            <Text class="text-sm font-semibold text-md-sys-color-on-primary">添加游戏</Text>
          </SkinPrimaryButton>
        </If>
      </AppTopBar>

      <Scroll testID="library-body" class="flex-1 min-h-0" contentClass="flex grow flex-col gap-4">
      <View class="flex shrink-0 flex-col gap-2.5">
      <View class="flex flex-row items-center gap-3">
        <Input
          testID="library-search"
          accessibilityLabel="搜索游戏"
          placeholder="搜索游戏"
          value={search()}
          onChange={(event) => changeSearch(event.value)}
          disabled={initialLoading()}
          class="h-11 flex-1 max-w-96 rounded-full border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-5 text-sm text-md-sys-color-on-surface focus:border-md-sys-color-primary"
        />
        <Popover
          open={filterOpen()}
          onOpenChange={(event) => {
            if (event.open) actionsOpen.set(false);
            filterOpen.set(event.open);
          }}
          placement="bottom"
          align="start"
          popupClass={popupClass}
          trigger={
            <Button
              testID="library-filter-button"
              accessibilityLabel={
                activeFilterCount() > 0 ? "筛选 · " + activeFilterCount() : "筛选"
              }
              selected={activeFilterCount() > 0}
              disabled={initialLoading()}
              class={
                "h-10 shrink-0 flex-row items-center gap-1.5 rounded-full border px-4 text-sm font-medium " +
                (activeFilterCount() > 0
                  ? "border-transparent bg-md-sys-color-secondary-container text-md-sys-color-on-secondary-container"
                  : "border-md-sys-color-outline-variant text-md-sys-color-on-surface-variant hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12")
              }
            >
              <Text
                class={
                  "text-sm font-medium " +
                  (activeFilterCount() > 0
                    ? "text-md-sys-color-on-secondary-container"
                    : "text-md-sys-color-on-surface-variant")
                }
              >
                {activeFilterCount() > 0 ? "筛选 · " + activeFilterCount() : "筛选"}
              </Text>
            </Button>
          }
        >
          <View testID="library-filter-menu" class="flex flex-col gap-1 p-1.5">
            {(
              [
                ["installed", "filter-installed", "本机已安装"],
                ["hasCheats", "filter-has-cheats", "已配置金手指"],
                ["hasGuide", "filter-has-guide", "已有攻略"],
                ["liked", "filter-liked", "收藏"],
              ] as const
            ).map(([key, testID, label]) => (
              <Checkbox
                testID={testID}
                checked={filters()[key]}
                onChange={(event) => setFilter(key, event.checked)}
                class="h-9 flex-row items-center gap-2 rounded-full px-3 hover:bg-md-sys-color-on-surface/8"
                indicatorClass="h-4 w-4 items-center justify-center rounded border border-md-sys-color-outline bg-md-sys-color-card-selected checked:border-md-sys-color-primary checked:bg-md-sys-color-primary"
                indicator={
                  <If when={filters()[key]}>
                    <Text class="text-[10px] font-bold text-md-sys-color-on-primary">✓</Text>
                  </If>
                }
              >
                <Text class="text-sm text-md-sys-color-on-surface">{label}</Text>
              </Checkbox>
            ))}
            <View class="my-1 h-px bg-md-sys-color-outline-variant" />
            <Button
              testID="filter-clear"
              disabled={activeFilterCount() === 0}
              onPress={clearFilters}
              class={
                activeFilterCount() === 0
                  ? menuItemDisabledClass
                  : menuItemClass
              }
            >
              <Text class={menuItemTextClass(activeFilterCount() === 0)}>清除筛选</Text>
            </Button>
          </View>
        </Popover>
        <Button
          testID="show-archive"
          accessibilityLabel="已归档"
          selected={showingArchive()}
          disabled={busy() || initialLoading()}
          onPress={toggleArchive}
          class={
            "h-10 flex-row items-center gap-1.5 rounded-full border px-4 text-sm font-medium " +
            (showingArchive()
              ? "border-transparent bg-md-sys-color-secondary-container text-md-sys-color-on-secondary-container"
              : "border-md-sys-color-outline-variant text-md-sys-color-on-surface-variant hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12")
          }
        >
          <Icon
            src={icons.archive}
            class={
              "h-[18px] w-[18px] " +
              (showingArchive()
                ? "tint-md-sys-color-on-secondary-container"
                : "tint-md-sys-color-on-surface-variant")
            }
          />
          <Text
            class={
              "text-sm font-medium " +
              (showingArchive()
                ? "text-md-sys-color-on-secondary-container"
                : "text-md-sys-color-on-surface-variant")
            }
          >
            已归档
          </Text>
        </Button>
        <Button
          testID="refresh-library"
          accessibilityLabel="刷新"
          disabled={busy() || initialLoading()}
          onPress={() => void refreshFromDrive()}
          class="h-10 flex-row items-center gap-1.5 rounded-full px-4 text-md-sys-color-on-surface-variant hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
        >
          <Icon src={icons.refresh} class="h-[18px] w-[18px] tint-md-sys-color-on-surface-variant" />
          <Text class="text-sm font-medium text-md-sys-color-on-surface-variant">刷新</Text>
        </Button>
      </View>

      <View testID="library-status" role="status">
        <Text class="text-[13px] text-md-sys-color-on-surface-variant">{status()}</Text>
      </View>
      </View>

      <View class="flex flex-1 flex-col min-h-[300px]">
        <If when={initialLoading()}>
          <View testID="library-loading" class="flex flex-1 items-center justify-center">
            <Text class="text-sm text-md-sys-color-on-surface-variant">正在读取游戏库…</Text>
          </View>
        </If>
        <If when={!initialLoading()}>
          <If when={filtered().length === 0}>
            <EmptyState
              archived={showingArchive()}
              query={search()}
              filters={filters()}
              onClearFilters={clearFilters}
              onImport={openEntryPicker}
            />
          </If>
          <If when={filtered().length > 0}>
            <Scroll
              horizontal
              testID="library-list"
              class="flex-1 min-h-[284px]"
              scrollbar={false}
              ref={attachCarouselScroll}
              onLayout={(event) => carouselViewportWidth.set(event.bounds.size.width)}
              onScroll={onCarouselScroll}
            >
              <View
                testID="library-list-content"
                class={
                  "min-h-full " +
                  (activeSkin()?.recipes.carouselContentClass() ??
                    "flex flex-row items-start gap-4 px-1 pb-2 pt-1")
                }
                onLayout={(event) => carouselContentWidth.set(event.bounds.size.width)}
                {...carouselWheelProps()}
              >
                {filtered().map((game) => (
                  <GameCard
                    game={() => game}
                    selected={() => selected()?.id === game.id}
                    summary={() => cheatSummaries().get(game.id)}
                    cover={() => coverImages()[game.id]}
                    onSelect={() => {
                      actionsOpen.set(false);
                      filterOpen.set(false);
                      selectedId.set(game.id);
                    }}
                  />
                ))}
              </View>
            </Scroll>
            <View class="flex shrink-0 flex-row items-center gap-2 pt-1">
              <Text class="text-[10px] leading-none text-md-sys-color-on-surface-variant">◀</Text>
              <Scrollbar
                scroll={carouselScroll() ?? undefined}
                axis="horizontal"
                mode="always"
                class={
                  carouselScrollbar()?.trackClass ??
                  "h-1.5 flex-1 rounded-full bg-md-sys-color-outline-variant"
                }
                style={carouselScrollbar()?.trackStyle}
                thumbClass={
                  carouselScrollbar()?.thumbClass ??
                  "rounded-full bg-md-sys-color-on-surface-variant/40"
                }
                thumbStyle={carouselScrollbar()?.thumbStyle}
              />
              <Text class="text-[10px] leading-none text-md-sys-color-on-surface-variant">▶</Text>
            </View>
          </If>
        </If>
      </View>

      <If when={selected()}>
        {(game) => (
          <DetailPanel
            game={game()}
            archived={showingArchive()}
            stats={stats()}
            busy={busy() || loadingSelected()}
            launching={launching()}
            actionsOpen={actionsOpen()}
            plan={cheatPlan()}
            cheatNotice={cheatNotice()}
            onActionsOpen={(open) => {
              if (open) filterOpen.set(false);
              actionsOpen.set(open);
            }}
            onPlay={() => void launchSelected()}
            onToggleLike={() => void toggleLiked(game())}
            onHistory={() => void openHistory(game())}
            onEdit={() => form.set({ game: game(), reuse: false, archived: false })}
            onArchive={() => void changeArchiveStatus(game(), !showingArchive())}
            onManageCheats={() => props.onOpenCheats?.(game().id)}
            onOpenGuide={() => props.onOpenGuide?.(game().id)}
            onOpenScreenshots={() => void openScreenshots(game())}
            onSaves={() => saveDialog.set({ id: game().id, title: game().title })}
            onLink={() => openLinkPicker(game())}
            onCheatOpenRunning={() => void openCheatRunning(game())}
          />
        )}
      </If>
      </Scroll>

      <If when={pickerOpen()}>
        <EntryPickerDialog
          api={api}
          saves={saves}
          linkSource={linkSource() ?? undefined}
          onCancel={() => {
            pickerOpen.set(false);
            linkSource.set(null);
          }}
          onPick={(game) => {
            pickerOpen.set(false);
            linkSource.set(null);
            form.set({ game, reuse: true, archived: game.archived });
          }}
          onCreate={(newTitle) => {
            pickerOpen.set(false);
            linkSource.set(null);
            form.set({ reuse: false, archived: false, newTitle });
          }}
          onLinked={(message, archived) => {
            pickerOpen.set(false);
            linkSource.set(null);
            void loadLibrary(message, archived);
          }}
        />
      </If>

      <If when={form()}>
        {(target) => (
          <GameFormDialog
            api={api}
            covers={covers}
            target={target()}
            onCancel={() => form.set(null)}
            onSaved={(result) => void handleFormSaved(result)}
            onLoadError={(message) => {
              form.set(null);
              status.set("无法读取游戏配置 · " + message);
            }}
          />
        )}
      </If>

      <If when={launchDialog()}>
        {(state) => (
          <LaunchDialog
            state={state()}
            launching={launching()}
            version={launchVersion()}
            onVersion={launchVersion.set}
            onChoose={chooseLaunch}
            onNormal={() => {
              const current = launchDialog();
              if (current) void launchForGame(current.game, { kind: "automatic" }, null);
            }}
            onRepair={() => {
              const current = launchDialog();
              launchDialog.set(null);
              if (current) props.onOpenCheats?.(current.game.id);
            }}
            onCancel={() => {
              if (!launching()) launchDialog.set(null);
            }}
          />
        )}
      </If>

      <If when={history()}>
        {(state) => <HistoryDialog state={state()} onClose={() => history.set(null)} />}
      </If>

      <If when={saveDialog()}>
        {(game) => (
          <SaveDialog
            api={saves}
            game={game()}
            onClose={() => saveDialog.set(null)}
            onFollowReference={(gameId) => {
              void Promise.resolve(props.onFollowReference?.(gameId)).catch(() => {});
            }}
            onStatus={(message) => status.set(message)}
          />
        )}
      </If>

      <If when={driveDialog()}>
        {(settings) => (
          <DriveSettingsDialog
            api={saves}
            settings={settings()}
            onClose={() => driveDialog.set(null)}
            onConfigured={(root, warnings) => {
              driveDialog.set(null);
              void loadLibrary(driveConfiguredMessage(root) + warnings.join("。"));
            }}
          />
        )}
      </If>
      </View>
    </View>
  );
}
