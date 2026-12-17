import { computed, effect, Image, resource, signal, untracked, List, Text, View } from "nsh";
import { Button, Input, MenuItem, Popover } from "nsh/base";
import type { DriveSettings, GameOverview, LaunchChoice, ToolRequest } from "desktop-native";
import {
  formatDateTime,
  formatDuration,
  formatPlayedTime,
  libraryEmptyText,
  libraryStatus,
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
import { dialogClass, menuItemClass, primaryButton, secondaryButton } from "./library-styles";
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

function filterEntries(entries: readonly GameOverview[], text: string): GameOverview[] {
  const query = text.trim().toLowerCase();
  return entries.filter((game) => game.title.toLowerCase().includes(query));
}

// A virtualized List recycles its cells: read the item and selection through accessors so a
// recycled card shows the game it now holds, not the one it was created for.
function GameCard(props: {
  game: () => GameOverview;
  selected: () => boolean;
  summary: () => string | undefined;
  cover: () => string | undefined;
  onSelect: () => void;
}) {
  return (
    <Button
      testID={"game-card-" + props.game().id}
      accessibilityLabel={props.game().title}
      selected={props.selected()}
      onPress={props.onSelect}
      class="mx-1 my-1 flex-col overflow-hidden rounded-lg border bg-card p-0 text-left hover:border-primary"
      classList={{ "border-primary": props.selected() }}
    >
      <If when={props.cover() !== undefined}>
        <Image
          testID={"card-cover-" + props.game().id}
          accessibilityLabel={props.game().title + " 封面"}
          src={props.cover()!}
          class="h-32 w-full"
          style={{ objectFit: "cover" }}
        />
      </If>
      <If when={props.cover() === undefined}>
        <View class="h-32 w-full items-center justify-center bg-muted">
          <Text class="px-2 text-center text-sm text-muted-foreground" style={{ numberOfLines: 2 }}>
            {props.game().title}
          </Text>
        </View>
      </If>
      <View class="flex flex-row items-center gap-1 px-2 py-2">
        <Text class="flex-1 text-sm text-foreground" style={{ numberOfLines: 1 }}>
          {props.game().title}
        </Text>
        <If when={!!props.summary()}>
          <View testID={"cheat-badge-" + props.game().id} tooltip={props.summary()}>
            <Text class="text-xs text-primary">✦</Text>
          </View>
        </If>
      </View>
    </Button>
  );
}

function EmptyState(props: { archived: boolean; query: string; onImport: () => void }) {
  const heading = () => libraryEmptyText(props.archived, props.query);
  return (
    <View testID="library-empty" class="flex flex-1 flex-col items-center justify-center gap-3 p-8">
      <Text class="text-base font-medium text-foreground">{heading()}</Text>
      <If when={!props.archived && !props.query.trim()}>
        <Text class="text-sm text-muted-foreground">添加本地游戏程序，启动器会记录游玩历史。</Text>
        <Button
          testID="empty-import-game"
          onPress={props.onImport}
          class={primaryButton}
        >
          导入本地游戏
        </Button>
      </If>
    </View>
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
  onHistory: () => void;
  onEdit: () => void;
  onArchive: () => void;
  onManageCheats: () => void;
  onOpenReference: () => void;
  onOpenScreenshots: () => void;
  onSaves: () => void;
  onLink: () => void;
  onCheatLaunch: () => void;
  onCheatOpenRunning: () => void;
  onCheatToggleAlways: () => void;
}) {
  const reason = () => (props.archived ? "游戏已归档" : !props.game.installed ? "未配置本机安装" : "");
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
  const stat = (label: string, value: string, testID: string) => (
    <View class="flex flex-col gap-1">
      <Text class="text-xs text-muted-foreground">{label}</Text>
      <View testID={testID}>
        <Text class="text-sm text-foreground">{value}</Text>
      </View>
    </View>
  );

  return (
    <View
      testID="selected-game"
      class="flex w-72 shrink-0 flex-col gap-4 rounded-lg border border-border bg-card p-4"
    >
      <View testID="selected-title">
        <Text class="text-lg font-semibold text-foreground" style={{ numberOfLines: 2 }}>
          {props.game.title}
        </Text>
      </View>

      <View class="flex flex-row items-center gap-2">
        <Button
          testID="play-game"
          accessibilityLabel={
            (props.plan?.always && tool() ? "使用金手指启动 " : "正常启动 ") + props.game.title
          }
          disabled={reason() !== "" || props.busy || props.launching}
          onPress={props.onPlay}
          class={primaryButton + " flex-1"}
        >
          {props.launching ? "正在启动…" : "启动游戏"}
        </Button>
        <Popover
          open={props.actionsOpen}
          onOpenChange={(event) => props.onActionsOpen(event.open)}
          placement="bottom"
          align="end"
          popupClass="min-w-40 rounded-md border border-border bg-card p-1 shadow-lg"
          trigger={
            <Button
              testID="game-more"
              accessibilityLabel="当前游戏的更多操作"
              disabled={props.busy}
              class={secondaryButton + " w-10 px-0"}
            >
              <Text>…</Text>
            </Button>
          }
        >
          <View class="flex flex-col">
            <MenuItem
              testID="action-history"
              onSelect={() => {
                props.onActionsOpen(false);
                props.onHistory();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">游玩记录</Text>
            </MenuItem>
            <MenuItem
              testID="action-manage-cheats"
              onSelect={() => {
                props.onActionsOpen(false);
                props.onManageCheats();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">管理金手指</Text>
            </MenuItem>
            <MenuItem
              testID="action-cheat-launch"
              disabled={
                props.plan?.always && tool() ? reason() !== "" : toolReason() !== ""
              }
              onSelect={() => {
                props.onActionsOpen(false);
                props.onCheatLaunch();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">
                {props.plan?.always && tool()
                  ? "本次正常启动"
                  : "本次使用金手指启动" + (tool() ? " · " + tool()!.name : "")}
              </Text>
            </MenuItem>
            <MenuItem
              testID="action-cheat-open"
              disabled={toolReason() !== ""}
              onSelect={() => {
                props.onActionsOpen(false);
                props.onCheatOpenRunning();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">打开金手指（游戏运行中）</Text>
            </MenuItem>
            <MenuItem
              testID="action-cheat-always"
              disabled={reason() !== ""}
              onSelect={() => {
                props.onActionsOpen(false);
                props.onCheatToggleAlways();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">
                {props.plan?.always
                  ? "取消始终使用金手指（本机）"
                  : "始终使用金手指启动（本机）"}
              </Text>
            </MenuItem>
            <MenuItem
              testID="action-reference-cheat"
              onSelect={() => {
                props.onActionsOpen(false);
                props.onOpenReference();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">金手指速查</Text>
            </MenuItem>
            <MenuItem
              testID="action-open-screenshots"
              onSelect={() => {
                props.onActionsOpen(false);
                props.onOpenScreenshots();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">打开截图文件夹</Text>
            </MenuItem>
            <If when={!props.archived}>
              <MenuItem
                testID="action-edit"
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onEdit();
                }}
                class={menuItemClass}
              >
                <Text class="text-sm text-foreground">
                  {props.game.installed ? "编辑" : "配置本机安装"}
                </Text>
              </MenuItem>
            </If>
            <If when={!props.archived && props.game.installed}>
              <MenuItem
                testID="action-saves"
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onSaves();
                }}
                class={menuItemClass}
              >
                <Text class="text-sm text-foreground">存档</Text>
              </MenuItem>
            </If>
            <If when={props.game.installed}>
              <MenuItem
                testID="action-link"
                onSelect={() => {
                  props.onActionsOpen(false);
                  props.onLink();
                }}
                class={menuItemClass}
              >
                <Text class="text-sm text-foreground">关联条目</Text>
              </MenuItem>
            </If>
            <MenuItem
              testID="action-archive"
              onSelect={() => {
                props.onActionsOpen(false);
                props.onArchive();
              }}
              class={menuItemClass}
            >
              <Text class="text-sm text-foreground">{props.archived ? "恢复" : "归档"}</Text>
            </MenuItem>
          </View>
        </Popover>
      </View>

      <If when={reason() !== ""}>
        <View testID="play-reason">
          <Text class="text-sm text-muted-foreground">{reason()}</Text>
        </View>
      </If>
      <If when={props.cheatNotice !== ""}>
        <View testID="cheat-notice">
          <Text class="text-xs text-muted-foreground">{props.cheatNotice}</Text>
        </View>
      </If>

      <View class="flex flex-col gap-3">
        {stat("添加时间", added(), "game-added")}
        {stat("最近游玩", lastPlayed(), "game-last-played")}
        {stat("累计游玩时长", totalPlayed(), "game-total-played")}
      </View>
    </View>
  );
}

/** The game library page: search, grid of entries, the selected entry's details and the dialogs they open. */
export function LibraryPage(props: {
  api?: LibraryApi;
  cheatsApi?: CheatsApi;
  savesApi?: SavesApi;
  coversApi?: CoversApi;
  onOpenCheats?: (gameId: number) => void;
  /** Opens the reference window for a game; rejects with a message for the status line. */
  onOpenReference?: (gameId: number) => Promise<void> | void;
  /** Follows a launched game in the reference window, so the toggle key opens it. */
  onFollowReference?: (gameId: number) => Promise<void> | void;
}) {
  const api = props.api ?? nativeLibraryApi();
  const cheats = props.cheatsApi ?? nativeCheatsApi();
  const saves = props.savesApi ?? nativeSavesApi();
  const covers = props.coversApi ?? nativeCoversApi();

  const entries = signal<GameOverview[]>([]);
  const cheatCatalog = signal<Catalog | null>(null);
  const search = signal("");
  const showingArchive = signal(false);
  const selectedId = signal<number | null>(null);
  const status = signal("正在读取游戏库…");
  const initialLoading = signal(true);
  const busy = signal(false);
  const loadingSelected = signal(false);
  const areaWidth = signal(0);
  const actionsOpen = signal(false);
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

  const filtered = computed(() => filterEntries(entries(), search()));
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
  const columns = computed(() => Math.max(1, Math.min(6, Math.floor(areaWidth() / 160))));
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
  const planGame = computed(() => selected()?.id);
  const planResult = resource(planGame, async (id) => {
    try {
      return { id, plan: await api.cheatPlan(id) };
    } catch (error) {
      return {
        id,
        plan: {
          always: false,
          tool: null,
          reason: "无法读取默认金手指 · " + errorText(error),
        } satisfies CheatPlan,
      };
    }
  });
  const cheatPlan = computed((): CheatPlan | null => {
    const id = planGame();
    const value = planResult();
    return id !== undefined && value && value.id === id ? value.plan : null;
  });
  const cheatNotice = (): string => {
    const game = selected();
    if (!game || showingArchive() || !game.installed) return "";
    const plan = cheatPlan();
    if (!plan?.always) return "";
    return plan.tool
      ? "本机设置为始终使用金手指启动 · " +
          plan.tool.name +
          "。可在「…」中的「金手指」菜单单次正常启动。"
      : "本机设置为始终使用金手指启动，但" +
          (plan.reason ?? "默认金手指不可用") +
          "，将正常启动。";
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
      const results = filterEntries(next, search());
      const wanted = preferredId !== undefined ? preferredId : selectedId();
      selectedId.set((results.find((game) => game.id === wanted) ?? results[0])?.id ?? null);
      status.set(message ?? libraryStatus(results.length, archived, search()));
    } catch (error) {
      if (version !== loadVersion) return;
      status.set((message ? message + "。" : "") + "无法读取游戏库 · " + errorText(error));
    } finally {
      setActivity("library-load", false);
      if (version === loadVersion) {
        busy.set(false);
        loadingSelected.set(false);
        initialLoading.set(false);
      }
    }
  }

  async function checkLibraryActivity(): Promise<void> {
    if (checking || busy() || initialLoading()) return;
    checking = true;
    const version = loadVersion;
    const archived = showingArchive();
    try {
      const { entries: next } = await api.libraryOverview(archived);
      if (version !== loadVersion || busy()) return;
      const previous = entries();
      const unchanged =
        next.length === previous.length &&
        next.every((game, index) => {
          const old = previous[index];
          return (
            old !== undefined &&
            game.id === old.id &&
            game.title === old.title &&
            game.has_cover === old.has_cover &&
            game.installed === old.installed &&
            game.added_unix_ms === old.added_unix_ms
          );
        });
      if (!unchanged) {
        entries.set(next);
        coverEpoch.update((count) => count + 1);
        status.set(libraryStatus(filterEntries(next, search()).length, archived, search()));
      }
      statsRefresh.update((count) => count + 1);
    } catch (error) {
      console.warn("无法更新游戏库", error);
    } finally {
      checking = false;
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

  // Cheat summaries for the cards: read on mount (the page remounts when coming back from the cheats tab).
  effect(() => {
    queueMicrotask(() => {
      void untracked(() => {
        void cheats.cheatCatalog().then(
          (catalog) => cheatCatalog.set(catalog),
          () => {},
        );
      });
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
    status.set(libraryStatus(filterEntries(entries(), value).length, showingArchive(), value));
  }

  function toggleArchive(): void {
    if (busy() || initialLoading()) return;
    actionsOpen.set(false);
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

  function openReference(game: GameOverview): void {
    void Promise.resolve(props.onOpenReference?.(game.id)).catch((error) => {
      status.set("无法打开金手指速查 · " + errorText(error));
    });
  }

  function launchSelected(): void {
    const game = selected();
    if (!game || launching() || busy()) return;
    if (showingArchive() || !game.installed) return;
    actionsOpen.set(false);
    const plan = cheatPlan();
    const tool = plan?.always && plan.tool ? { resource: plan.tool.resource, version: plan.tool.version } : null;
    void launchForGame(game, { kind: "automatic" }, tool);
  }

  function launchCheat(game: GameOverview): void {
    const plan = cheatPlan();
    if (launching() || busy() || showingArchive() || !game.installed || !plan) return;
    if (plan.always && plan.tool) {
      void launchForGame(game, { kind: "automatic" }, null);
    } else if (plan.tool) {
      void launchForGame(game, { kind: "automatic" }, {
        resource: plan.tool.resource,
        version: plan.tool.version,
      });
    }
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

  async function toggleCheatAlways(game: GameOverview): Promise<void> {
    const always = !Boolean(cheatPlan()?.always);
    try {
      const plan = await api.setCheatPreference(game.id, always);
      planResult.mutate({ id: game.id, plan });
    } catch (error) {
      status.set("无法保存启动偏好 · " + errorText(error));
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

  return (
    <View testID="page-library" class="flex flex-1 flex-col min-h-0 overflow-hidden" style={{ position: "relative" }}>
      <If when={selectedCover() !== undefined}>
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
            opacity: 0.22,
            pointerEvents: "none",
            zIndex: 0,
          }}
        />
      </If>
      <View class="flex flex-row items-center gap-2 border-b border-border px-4 py-3" style={{ zIndex: 1 }}>
        <Input
          testID="library-search"
          accessibilityLabel="搜索游戏"
          placeholder="搜索游戏"
          value={search()}
          onChange={(event) => changeSearch(event.value)}
          disabled={initialLoading()}
          class="h-9 flex-1 rounded-md border border-border bg-background px-3 text-sm text-foreground"
        />
        <Button
          testID="show-archive"
          accessibilityLabel="已归档"
          selected={showingArchive()}
          disabled={busy() || initialLoading()}
          onPress={toggleArchive}
          class={secondaryButton}
          classList={{ "bg-accent text-foreground": showingArchive() }}
        >
          已归档
        </Button>
        <Button
          testID="refresh-library"
          accessibilityLabel="刷新"
          disabled={busy() || initialLoading()}
          onPress={() => void refreshFromDrive()}
          class={secondaryButton}
        >
          刷新
        </Button>
        <If when={!showingArchive()}>
          <Button
            testID="add-game"
            disabled={busy() || initialLoading()}
            onPress={openEntryPicker}
            class={primaryButton}
          >
            添加游戏
          </Button>
        </If>
      </View>

      <View testID="library-status" role="status" class="px-4 pt-2" style={{ zIndex: 1 }}>
        <Text class="text-sm text-muted-foreground">{status()}</Text>
      </View>

      <View class="flex flex-1 flex-row min-h-0 gap-4 p-4" style={{ zIndex: 1 }}>
        <View
          class="flex flex-1 flex-col min-w-0 min-h-0"
          onLayout={(event) => {
            const width = event.bounds.size.width;
            if (Math.abs(width - areaWidth()) > 1) areaWidth.set(width);
          }}
        >
          <If when={initialLoading()}>
            <View testID="library-loading" class="flex flex-1 items-center justify-center">
              <Text class="text-sm text-muted-foreground">正在读取游戏库…</Text>
            </View>
          </If>
          <If when={!initialLoading()}>
            <List
              testID="library-list"
              class="flex-1"
              each={filtered()}
              keyExtractor={(game) => String(game.id)}
              numColumns={columns()}
              estimatedItemSize={170}
              empty={<EmptyState archived={showingArchive()} query={search()} onImport={openEntryPicker} />}
              children={(item) => {
                const game = item;
                return (
                  <GameCard
                    game={game}
                    selected={() => selected()?.id === game().id}
                    summary={() => cheatSummaries().get(game().id)}
                    cover={() => coverImages()[game().id]}
                    onSelect={() => {
                      actionsOpen.set(false);
                      selectedId.set(game().id);
                    }}
                  />
                );
              }}
            />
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
              onActionsOpen={actionsOpen.set}
              onPlay={launchSelected}
              onHistory={() => void openHistory(game())}
              onEdit={() => form.set({ game: game(), reuse: false, archived: false })}
              onArchive={() => void changeArchiveStatus(game(), !showingArchive())}
              onManageCheats={() => props.onOpenCheats?.(game().id)}
              onOpenReference={() => openReference(game())}
              onOpenScreenshots={() => void openScreenshots(game())}
              onSaves={() => saveDialog.set({ id: game().id, title: game().title })}
              onLink={() => openLinkPicker(game())}
              onCheatLaunch={() => launchCheat(game())}
              onCheatOpenRunning={() => void openCheatRunning(game())}
              onCheatToggleAlways={() => void toggleCheatAlways(game())}
            />
          )}
        </If>
      </View>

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
  );
}
