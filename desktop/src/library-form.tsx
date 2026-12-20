import { effect, Image, Scroll, signal, Text, untracked, View } from "nsh";
import { Button, Input, Select } from "nsh/base";
import { AppDialog as Dialog } from "./app-dialog";
import type { CoverEdit, DirectoryEdit, Game, GameSave } from "desktop-native";
import {
  autoSearchNotice,
  coverPathText,
  coverPlaceholder,
  coverPreviewSource,
  coverRemovable,
  exactMatch,
  findCoverLabel,
  gameLabel,
  lookupFailure,
  onlineCoverChoice,
  type CoverConfiguration,
  type CoverMode,
  type CoverSelection,
  type GameMatch,
  type Grid,
} from "./covers";
import { nativeCoversApi, type CoversApi } from "./covers-api";
import { CoverSettingsDialog } from "./cover-settings";
import { formatArguments, nameMatches, parseArguments } from "./format";
import { errorText } from "./launch";
import type { LibraryApi, PathKind } from "./library-api";
import { dialogClass, inputClass, primaryButtonRecipe, secondaryButton } from "./library-styles";
import { checkDrive, linkInstallationItems, linkMessage } from "./saves";
import type { InstallationChoice, SavesApi } from "./saves-api";

/** An existing entry in the add-game picker, with whether it is in the archive. */
export interface EntryCandidate extends Game {
  archived: boolean;
}

/**
 * Looks through the library's entries to configure an existing one locally, or start a new entry.
 * With `linkSource`, picks another entry to link to it instead and asks which local installation
 * to keep when both have one.
 */
export function EntryPickerDialog(props: {
  api: LibraryApi;
  /** When given, syncs Drive before listing and shows its warning, as the old picker did. */
  saves?: SavesApi;
  linkSource?: Game;
  onCancel: () => void;
  onPick: (game: EntryCandidate) => void;
  onCreate: (title: string) => void;
  /** Reports the linked target's message and archive state; the library reloads that list. */
  onLinked?: (message: string, archived: boolean) => void;
}) {
  const linking = Boolean(props.linkSource);
  const primary = () => primaryButtonRecipe();
  const query = signal(props.linkSource?.title ?? "");
  const candidates = signal<EntryCandidate[]>([]);
  const loading = signal(true);
  const notice = signal("");
  const target = signal<EntryCandidate | null>(null);
  const needsChoice = signal(false);
  const installations = signal<{ source: string; target: string } | null>(null);
  const choice = signal("");
  const busy = signal(false);
  let alive = true;

  effect(() => {
    alive = true;
    let active = true;
    void untracked(async () => {
      try {
        notice.set("正在检查游戏条目…");
        const warning = props.saves ? await checkDrive(props.saves) : undefined;
        const [current, archived] = await Promise.all([
          props.api.games(false, false),
          props.api.games(true, false),
        ]);
        if (!active) return;
        candidates.set(
          [
            ...current.entries.map((game) => ({ ...game, archived: false })),
            ...archived.entries.map((game) => ({ ...game, archived: true })),
          ].filter((game) => game.id !== props.linkSource?.id),
        );
        notice.set(warning ?? "");
      } catch (error) {
        if (active) notice.set("无法读取条目 · " + errorText(error));
      } finally {
        if (active) loading.set(false);
      }
    });
    return () => {
      active = false;
      alive = false;
    };
  });

  const results = () => candidates().filter((game) => nameMatches(game.title, query()));
  const heading = () => (props.linkSource ? "关联游戏条目 · " + props.linkSource.title : "添加游戏");

  function changeQuery(value: string): void {
    query.set(value);
    const current = target();
    if (current && !nameMatches(current.title, value)) {
      target.set(null);
      needsChoice.set(false);
      installations.set(null);
      choice.set("");
    }
  }

  async function chooseLinkTarget(game: EntryCandidate): Promise<void> {
    const source = props.linkSource;
    if (!source || busy()) return;
    target.set(game);
    choice.set("");
    installations.set(null);
    const both = source.installed && game.installed;
    needsChoice.set(both);
    if (!both) return;
    busy.set(true);
    try {
      const [from, to] = await Promise.all([
        props.api.gameDetails(source.id),
        props.api.gameDetails(game.id),
      ]);
      if (!alive) return;
      installations.set({
        source: from.installation?.executable ?? "",
        target: to.installation?.executable ?? "",
      });
    } catch (error) {
      if (!alive) return;
      notice.set("无法读取本机安装 · " + errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  async function link(): Promise<void> {
    const source = props.linkSource;
    const chosen = target();
    if (!source || !chosen || busy() || !props.saves) return;
    if (needsChoice() && choice() === "") return;
    busy.set(true);
    try {
      const result = await props.saves.linkGame(
        source.id,
        chosen.id,
        needsChoice() ? (choice() as InstallationChoice) : null,
      );
      if (!alive) return;
      props.onLinked?.(linkMessage(chosen.title, result.warnings), chosen.archived);
    } catch (error) {
      if (!alive) return;
      notice.set("无法关联条目 · " + errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  const installationItems = () => {
    const values = installations();
    return values ? linkInstallationItems(values.source, values.target) : [];
  };
  const installationTitle = () =>
    installationItems().find((item) => item.value === choice())?.title ?? "请选择本机安装";
  const canLink = () =>
    target() !== null && !busy() && !loading() && (!needsChoice() || choice() !== "");

  return (
    <Dialog
      open
      testID="entry-picker"
      accessibilityLabel={heading()}
      onOpenChange={(event) => {
        if (!event.open && !loading() && !busy()) props.onCancel();
      }}
      class={dialogClass}
    >
      <View class="flex flex-col gap-3">
        <View testID="entry-picker-heading">
          <Text class="text-base font-medium text-foreground">{heading()}</Text>
        </View>
        <Text class="text-sm text-muted-foreground">按名称查找已有游戏条目</Text>
        <Input
          testID="entry-search"
          accessibilityLabel="按名称查找已有游戏条目"
          value={query()}
          onChange={(event) => changeQuery(event.value)}
          placeholder="按名称查找已有游戏条目"
          autoFocus
          selectTextOnFocus
          disabled={loading() || busy()}
          class={inputClass}
        />
        <Scroll testID="entry-results" accessibilityLabel="匹配的游戏条目" class="max-h-72" contentClass="flex flex-col gap-1">
          <If when={results().length === 0}>
            <Text class="px-2 py-4 text-sm text-muted-foreground">没有匹配的游戏条目</Text>
          </If>
          {results().map((game) => (
            <Button
              testID={"entry-result-" + game.id}
              selected={linking && target()?.id === game.id}
              disabled={loading() || busy()}
              onPress={() => {
                if (linking) void chooseLinkTarget(game);
                else props.onPick(game);
              }}
              class="flex flex-row items-center gap-3 rounded-2xl border border-transparent px-3 py-2.5 text-left hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12 disabled:opacity-50"
            >
              <View class="flex flex-1 flex-col gap-1">
                <Text class="text-sm font-medium text-foreground">{game.title}</Text>
                <Text class="text-xs text-muted-foreground">
                  {(game.installed ? "已配置本机安装" : "未配置本机安装") + (game.archived ? " · 已归档" : "")}
                </Text>
              </View>
            </Button>
          ))}
        </Scroll>
        <If when={needsChoice()}>
          <View class="flex flex-col gap-1">
            <Text class="text-sm text-foreground">保留哪份本机安装</Text>
            <Select
              accessibilityLabel="保留哪份本机安装"
              items={installationItems()}
              value={choice() === "" ? null : choice()}
              placeholder="请选择本机安装"
              disabled={busy() || loading()}
              popupClass="rounded-2xl border border-md-sys-color-outline-variant bg-popover p-1.5 shadow-lg"
              itemClass="h-9 min-w-44 flex-row items-center rounded-full px-3 text-sm text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 focus:bg-md-sys-color-on-surface/8 selected:bg-md-sys-color-secondary-container"
              onChange={(event) => choice.set(event.value ?? "")}
              trigger={
                <Button
                  testID="entry-installation"
                  accessibilityLabel="保留哪份本机安装"
                  disabled={busy() || loading()}
                  class={secondaryButton + " justify-between gap-2"}
                >
                  <Text class="text-sm text-foreground">{installationTitle()}</Text>
                  <Text class="text-xs text-muted-foreground">▾</Text>
                </Button>
              }
            />
          </View>
        </If>
        <If when={notice() !== ""}>
          <View testID="entry-notice" role="status">
            <Text class="text-sm text-muted-foreground">{notice()}</Text>
          </View>
        </If>
        <View class="flex flex-row justify-end gap-2">
          <Button
            testID="entry-cancel"
            disabled={loading() || busy()}
            onPress={props.onCancel}
            class={secondaryButton}
          >
            取消
          </Button>
          <If when={!linking}>
            <Button
              testID="entry-create"
              disabled={loading() || busy()}
              onPress={() => props.onCreate(query().trim())}
              class={primary().class}
              style={primary().style}
              hoverStyle={primary().hoverStyle}
              activeStyle={primary().activeStyle}
              focusStyle={primary().focusStyle}
              focusVisibleStyle={primary().focusVisibleStyle}
              disabledStyle={primary().disabledStyle}
            >
              新建游戏条目
            </Button>
          </If>
          <If when={linking}>
            <Button
              testID="entry-link"
              disabled={!canLink()}
              onPress={() => void link()}
              class={primary().class}
              style={primary().style}
              hoverStyle={primary().hoverStyle}
              activeStyle={primary().activeStyle}
              focusStyle={primary().focusStyle}
              focusVisibleStyle={primary().focusVisibleStyle}
              disabledStyle={primary().disabledStyle}
            >
              关联到所选条目
            </Button>
          </If>
        </View>
      </View>
    </Dialog>
  );
}

/** What the game form is for: a new entry, editing one, or configuring an existing entry's local install. */
export interface GameFormTarget {
  game?: Game;
  /** Chosen from the entry picker: the title stays and the cover is kept. */
  reuse: boolean;
  /** The list to show again after saving (an entry picked from the archive stays archived). */
  archived: boolean;
  newTitle?: string;
}

/** What a saved form reports to the library page. */
export interface GameFormResult {
  game: Game;
  message: string;
  archived: boolean;
  added: boolean;
}

interface FormValues {
  title: string;
  executable: string;
  argumentText: string;
  workingDirectory: string;
  saveDirectory: string;
}

/** A title lookup's matches and, once one game was chosen, its covers. */
interface CoverLookup {
  query: string;
  matches: GameMatch[];
  gallery?: { game: GameMatch; grids: Grid[] };
}

/** One cover thumbnail in the online cover picker. */
function CoverChoice(props: {
  grid: Grid;
  index: number;
  selected: boolean;
  onPick: () => void;
}) {
  const failed = signal(false);
  return (
    <Button
      testID={"cover-choice-" + props.index}
      accessibilityLabel={"选择封面 " + props.index}
      selected={props.selected}
      onPress={props.onPick}
      class="h-40 w-28 items-center justify-center overflow-hidden rounded-2xl border border-md-sys-color-outline-variant p-0"
    >
      <If when={!failed()}>
        <Image
          src={props.grid.thumb}
          onError={() => failed.set(true)}
          class="h-full w-full"
          style={{ objectFit: "cover" }}
        />
      </If>
      <If when={failed()}>
        <Text class="p-2 text-center text-xs text-muted-foreground">
          {"封面 " + props.index + " 预览不可用"}
        </Text>
      </If>
    </Button>
  );
}

/** Adds a game, edits one, or gives an existing entry its local installation. */
export function GameFormDialog(props: {
  api: LibraryApi;
  covers?: CoversApi;
  target: GameFormTarget;
  onCancel: () => void;
  onSaved: (result: GameFormResult) => void;
  onLoadError: (message: string) => void;
}) {
  const coversApi = props.covers ?? nativeCoversApi();
  const primary = () => primaryButtonRecipe();
  const game = props.target.game;
  const reuse = props.target.reuse;
  const mode: CoverMode = reuse ? "reuse" : game ? "edit" : "add";
  const title = signal(game ? "" : props.target.newTitle ?? "");
  const executable = signal("");
  const argumentText = signal("");
  const workingDirectory = signal("");
  const saveDirectory = signal("");
  const cover = signal<CoverSelection>({ kind: "original" });
  const originalHasCover = signal(false);
  const originalCover = signal<string | undefined>(undefined);
  const configuration = signal<CoverConfiguration>("checking");
  const coverStatus = signal("");
  const coverPreviewFailed = signal(false);
  const pickerOpen = signal(false);
  const pickerQuery = signal("");
  const pickerStatus = signal("");
  const pickerMatches = signal<GameMatch[]>([]);
  const pickerGallery = signal<{ game: GameMatch; grids: Grid[] } | null>(null);
  const pickerConfigure = signal(false);
  const settingsOpen = signal(false);
  const initial = signal<FormValues | null>(null);
  const loading = signal(Boolean(game));
  const saving = signal(false);
  const picking = signal(false);
  const error = signal("");
  const offerKeepOriginal = signal(false);

  let alive = true;
  let autoRequest = 0;
  let pickerRequest = 0;
  let autoQuery: string | undefined;
  let lookup: CoverLookup | undefined;

  effect(() => {
    alive = true;
    return () => {
      alive = false;
    };
  });

  effect(() => {
    if (!game) return;
    let active = true;
    void (async () => {
      try {
        const details = await props.api.gameDetails(game.id);
        if (!active) return;
        const installation = details.installation;
        const values: FormValues = {
          title: details.title,
          executable: installation?.executable ?? "",
          argumentText: formatArguments(installation?.args ?? []),
          workingDirectory: installation?.working_directory ?? "",
          saveDirectory: installation?.save_directory ?? "",
        };
        title.set(values.title);
        executable.set(values.executable);
        argumentText.set(values.argumentText);
        workingDirectory.set(values.workingDirectory);
        saveDirectory.set(values.saveDirectory);
        originalHasCover.set(details.has_cover);
        initial.set(values);
        if (details.has_cover) {
          void coversApi
            .coverImage(game.id)
            .then((url) => {
              if (active && url) originalCover.set(url);
            })
            .catch(() => undefined);
        }
      } catch (error) {
        if (active) props.onLoadError(errorText(error));
      } finally {
        if (active) loading.set(false);
      }
    })();
    return () => {
      active = false;
    };
  });

  // Whether online cover lookup can be used; the form's button label follows it.
  effect(() => {
    if (mode === "reuse") return;
    queueMicrotask(() => {
      void untracked(async () => {
        try {
          const configured = await coversApi.coverConfigured();
          if (!alive) return;
          configuration.set(configured ? "ready" : "missing");
          if (mode === "add" && title().trim() !== "") void autoSearch();
        } catch {
          if (!alive) return;
          configuration.set("invalid");
          coverStatus.set("无法读取本机 API Key。");
        }
      });
    });
  });

  const heading = () =>
    reuse || (game && !game.installed) ? "配置本机安装" : game ? "编辑游戏" : "新建游戏条目";
  const saveLabel = () => (game ? "保存更改" : "添加到游戏库");
  const fieldsDisabled = () => loading() || saving() || picking();
  const previewSource = () => coverPreviewSource(cover(), originalCover());
  const findDisabled = () => fieldsDisabled() || configuration() === "checking";

  function choose(next: CoverSelection): void {
    autoRequest++;
    cover.set(next);
    coverPreviewFailed.set(false);
    coverStatus.set("");
    if (!offerKeepOriginal()) return;
    offerKeepOriginal.set(false);
    error.set("");
  }

  function handleLookupError(failure: unknown, target: "form" | "picker"): void {
    const { kind, message } = lookupFailure(failure);
    if (kind === "configuration") {
      configuration.set("invalid");
      pickerConfigure.set(true);
    }
    if (target === "form") coverStatus.set(message);
    else pickerStatus.set(message);
  }

  async function autoSearch(): Promise<void> {
    const query = title().trim();
    if (
      mode !== "add" ||
      configuration() !== "ready" ||
      query === "" ||
      query === autoQuery ||
      cover().kind !== "original" ||
      pickerOpen()
    ) {
      return;
    }
    autoQuery = query;
    const request = ++autoRequest;
    const current = () => alive && request === autoRequest;
    coverStatus.set("正在查找封面…");
    try {
      const matches = await coversApi.searchCoverGames(query);
      if (!current()) return;
      const found: CoverLookup = { query, matches };
      lookup = found;
      const exact = exactMatch(query, matches);
      if (!exact) {
        coverStatus.set(autoSearchNotice(matches));
        return;
      }
      const grids = await coversApi.coverGrids(exact.id);
      if (!current()) return;
      found.gallery = { game: exact, grids };
      if (grids.length) choose({ kind: "online", grid: grids[0], automatic: true });
      else coverStatus.set("未找到可用的竖版封面。");
    } catch (failure) {
      if (current()) handleLookupError(failure, "form");
    }
  }

  function changeTitle(value: string): void {
    title.set(value);
    if (mode === "reuse" || value.trim() === autoQuery) return;
    lookup = undefined;
    autoQuery = undefined;
    autoRequest++;
    const selection = cover();
    if (selection.kind === "online" && selection.automatic) choose({ kind: "original" });
    else coverStatus.set("");
  }

  function showMatches(found: CoverLookup): void {
    pickerGallery.set(null);
    pickerMatches.set([...found.matches]);
    pickerStatus.set(
      found.matches.length ? "请选择匹配的游戏。" : "未找到匹配游戏，试试另一个名字。",
    );
  }

  function showGallery(art: { game: GameMatch; grids: Grid[] }): void {
    pickerGallery.set(art);
    pickerMatches.set([]);
    const label = gameLabel(art.game);
    pickerStatus.set(art.grids.length ? label : `${label}暂无可用的竖版封面。`);
  }

  async function showGameGrids(found: CoverLookup, matched: GameMatch): Promise<void> {
    const request = ++pickerRequest;
    if (found.gallery?.game.id === matched.id) {
      showGallery(found.gallery);
      return;
    }
    pickerGallery.set(null);
    pickerMatches.set([]);
    pickerStatus.set("正在查找封面…");
    try {
      const grids = await coversApi.coverGrids(matched.id);
      if (!alive || !pickerOpen() || request !== pickerRequest) return;
      found.gallery = { game: matched, grids };
      showGallery(found.gallery);
    } catch (failure) {
      if (alive && pickerOpen() && request === pickerRequest) {
        handleLookupError(failure, "picker");
      }
    }
  }

  async function searchPicker(): Promise<void> {
    const term = pickerQuery().trim();
    const request = ++pickerRequest;
    pickerGallery.set(null);
    pickerMatches.set([]);
    pickerConfigure.set(false);
    lookup = undefined;
    if (!term) {
      pickerStatus.set("请输入要查找的游戏名。");
      return;
    }
    pickerStatus.set("正在查找游戏…");
    try {
      const matches = await coversApi.searchCoverGames(term);
      if (!alive || !pickerOpen() || request !== pickerRequest) return;
      const found: CoverLookup = { query: term, matches };
      lookup = found;
      const exact = exactMatch(term, matches);
      if (exact) await showGameGrids(found, exact);
      else showMatches(found);
    } catch (failure) {
      if (alive && pickerOpen() && request === pickerRequest) {
        handleLookupError(failure, "picker");
      }
    }
  }

  function openPicker(): void {
    if (configuration() !== "ready") {
      settingsOpen.set(true);
      return;
    }
    autoRequest++;
    pickerRequest++;
    coverStatus.set("");
    pickerQuery.set(lookup?.query ?? title().trim());
    pickerConfigure.set(false);
    pickerOpen.set(true);
    if (lookup?.gallery) showGallery(lookup.gallery);
    else if (lookup && lookup.matches.length && !exactMatch(lookup.query, lookup.matches)) {
      showMatches(lookup);
    } else void searchPicker();
  }

  function changeGame(): void {
    pickerRequest++;
    if (lookup) showMatches(lookup);
  }

  function chooseGrid(grid: Grid): void {
    choose({ kind: "online", grid, automatic: false });
    pickerOpen.set(false);
  }

  function coverSettingsSaved(configured: boolean): void {
    autoRequest++;
    autoQuery = undefined;
    lookup = undefined;
    configuration.set(configured ? "ready" : "missing");
    coverStatus.set("");
    if (pickerOpen() && configured) void searchPicker();
    else if (pickerOpen()) pickerOpen.set(false);
    else void autoSearch();
  }

  function isSelectedGrid(grid: Grid): boolean {
    const selection = cover();
    return selection.kind === "online" && selection.grid.id === grid.id;
  }

  async function pick(kind: PathKind): Promise<void> {
    if (fieldsDisabled()) return;
    picking.set(true);
    error.set("");
    try {
      const selected = await props.api.choosePath(kind);
      if (selected === null) return;
      if (kind === "executable") executable.set(selected);
      else if (kind === "working_directory") workingDirectory.set(selected);
      else if (kind === "save_directory") saveDirectory.set(selected);
      else choose({ kind: "local", path: selected });
    } catch (failure) {
      error.set("无法选择路径 · " + errorText(failure));
    } finally {
      picking.set(false);
    }
  }

  async function save(): Promise<void> {
    if (fieldsDisabled()) return;
    error.set("");
    offerKeepOriginal.set(false);
    if (!reuse && !title().trim()) {
      error.set("请填写游戏名称");
      return;
    }
    if (!executable().trim()) {
      error.set("请选择游戏程序");
      return;
    }
    saving.set(true);
    try {
      let result: GameSave;
      if (game) {
        const base = initial();
        if (!base) return;
        const saveDir = saveDirectory().trim() ? saveDirectory() : null;
        const cwdEdit: DirectoryEdit | undefined =
          workingDirectory() !== base.workingDirectory
            ? workingDirectory().trim()
              ? { kind: "set", path: workingDirectory() }
              : { kind: "clear" }
            : undefined;
        const saveDirEdit: DirectoryEdit | undefined =
          saveDirectory() !== base.saveDirectory
            ? saveDir === null
              ? { kind: "clear" }
              : { kind: "set", path: saveDir }
            : undefined;
        const selection = cover();
        const coverEdit: CoverEdit | undefined =
          selection.kind === "local"
            ? { kind: "set", path: selection.path }
            : selection.kind === "cleared"
              ? { kind: "clear" }
              : undefined;
        const onlineCover = reuse ? null : onlineCoverChoice(selection);
        result = await props.api.editGame(
          game.id,
          {
            title: reuse || title() === base.title ? undefined : title(),
            executable: executable() === base.executable ? undefined : executable(),
            args: argumentText() === base.argumentText ? undefined : parseArguments(argumentText()),
            working_directory: cwdEdit,
            save_directory: saveDirEdit,
            cover: reuse ? undefined : coverEdit,
          },
          onlineCover,
        );
      } else {
        const saveDir = saveDirectory().trim() ? saveDirectory() : null;
        const selection = cover();
        result = await props.api.addGame(
          title(),
          {
            executable: executable().trim(),
            args: parseArguments(argumentText()),
            working_directory: workingDirectory().trim() || null,
            save_directory: saveDir,
          },
          selection.kind === "local" ? selection.path : null,
          onlineCoverChoice(selection),
        );
      }
      if (result.status === "cover_download_failed") {
        error.set(result.message + "。可以重试保存，或继续使用原来的封面设置。");
        offerKeepOriginal.set(true);
        return;
      }
      props.onSaved({
        game: result.game,
        message:
          (game ? "已保存 " : "已添加 ") + result.game.title + (result.cover_warning ? " · 推荐封面下载失败" : ""),
        archived: props.target.archived,
        added: !game,
      });
    } catch (failure) {
      error.set((game ? "无法保存更改" : "无法添加游戏") + " · " + errorText(failure));
    } finally {
      saving.set(false);
    }
  }

  function keepOriginal(): void {
    if (saving()) return;
    choose({ kind: "original" });
    offerKeepOriginal.set(false);
    void save();
  }

  return (
    <>
    <Dialog
      open
      testID="game-dialog"
      accessibilityLabel={heading()}
      onOpenChange={(event) => {
        if (!event.open && !saving() && !picking()) props.onCancel();
      }}
      class={dialogClass}
      closeOnBackdropPress={false}
    >
      <View class="flex flex-col gap-3">
        <View testID="game-heading">
          <Text class="text-base font-medium text-foreground">{heading()}</Text>
        </View>

        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">游戏名称</Text>
          <Input
            testID="game-title"
            accessibilityLabel="游戏名称"
            value={title()}
            onChange={(event) => changeTitle(event.value)}
            onBlur={() => {
              if (mode === "add") void autoSearch();
            }}
            readonly={reuse}
            disabled={loading() || saving()}
            autoFocus={!game}
            class={inputClass}
          />
        </View>

        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">游戏程序（.exe）</Text>
          <View class="flex flex-row gap-2">
            <Input
              testID="game-executable"
              accessibilityLabel="游戏程序"
              value={executable()}
              onChange={(event) => executable.set(event.value)}
              disabled={fieldsDisabled()}
              class={inputClass + " flex-1"}
            />
            <Button
              testID="browse-executable"
              disabled={fieldsDisabled()}
              onPress={() => void pick("executable")}
              class={secondaryButton}
            >
              选择文件
            </Button>
          </View>
        </View>

        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">启动参数（可选，每行一个）</Text>
          <Input
            testID="game-args"
            accessibilityLabel="启动参数"
            value={argumentText()}
            onChange={(event) => argumentText.set(event.value)}
            multiline
            disabled={fieldsDisabled()}
            class={inputClass + " py-2"}
            style={{ height: 72 }}
          />
        </View>

        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">工作目录（可选）</Text>
          <View class="flex flex-row gap-2">
            <Input
              testID="game-cwd"
              accessibilityLabel="工作目录"
              value={workingDirectory()}
              onChange={(event) => workingDirectory.set(event.value)}
              disabled={fieldsDisabled()}
              class={inputClass + " flex-1"}
            />
            <Button
              testID="browse-cwd"
              disabled={fieldsDisabled()}
              onPress={() => void pick("working_directory")}
              class={secondaryButton}
            >
              选择文件夹
            </Button>
          </View>
        </View>

        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">存档位置（可选）</Text>
          <View class="flex flex-row gap-2">
            <Input
              testID="game-save-dir"
              accessibilityLabel="存档位置"
              value={saveDirectory()}
              onChange={(event) => saveDirectory.set(event.value)}
              disabled={fieldsDisabled()}
              class={inputClass + " flex-1"}
            />
            <Button
              testID="browse-save-dir"
              accessibilityLabel="选择存档文件夹"
              disabled={fieldsDisabled()}
              onPress={() => void pick("save_directory")}
              class={secondaryButton}
            >
              选择文件夹
            </Button>
          </View>
        </View>

        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">封面（可选）</Text>
          <View class="flex flex-row gap-2">
            <Input
              testID="game-cover"
              accessibilityLabel="封面"
              value={coverPathText(cover())}
              placeholder={coverPlaceholder(cover(), originalHasCover())}
              readonly
              disabled={fieldsDisabled()}
              class={inputClass + " flex-1"}
            />
            <Button
              testID="browse-cover"
              disabled={fieldsDisabled() || reuse}
              onPress={() => void pick("cover")}
              class={secondaryButton}
            >
              选择图片
            </Button>
            <If when={mode !== "reuse"}>
              <Button
                testID="find-online-cover"
                disabled={findDisabled()}
                onPress={openPicker}
                class={secondaryButton}
              >
                <Text testID="find-online-cover-label" class="text-sm text-foreground">
                  {findCoverLabel(configuration(), cover())}
                </Text>
              </Button>
            </If>
            <If when={coverRemovable(cover(), mode, originalHasCover())}>
              <Button
                testID="remove-cover"
                disabled={fieldsDisabled()}
                onPress={() => choose({ kind: "cleared" })}
                class={secondaryButton}
              >
                移除封面
              </Button>
            </If>
          </View>
          <If when={previewSource() !== undefined && !coverPreviewFailed()}>
            <View class="flex flex-row">
              <Image
                testID="game-cover-preview"
                accessibilityLabel="封面预览"
                src={previewSource()!}
                onError={() => coverPreviewFailed.set(true)}
                class="h-40 w-28 rounded-2xl border border-md-sys-color-outline-variant"
                style={{ objectFit: "cover" }}
              />
            </View>
          </If>
          <If when={coverStatus() !== ""}>
            <View testID="online-cover-status" role="status">
              <Text class="text-xs text-muted-foreground">{coverStatus()}</Text>
            </View>
          </If>
        </View>

        <If when={error() !== ""}>
          <View testID="game-form-error" role="alert">
            <Text class="text-sm text-destructive">{error()}</Text>
          </View>
        </If>

        <View class="flex flex-row justify-end gap-2">
          <Button testID="cancel-game" disabled={saving() || picking()} onPress={props.onCancel} class={secondaryButton}>
            取消
          </Button>
          <If when={offerKeepOriginal()}>
            <Button testID="keep-original-cover" disabled={saving()} onPress={keepOriginal} class={secondaryButton}>
              {originalHasCover() ? "保留原封面并保存" : "不带封面保存"}
            </Button>
          </If>
          <Button
            testID="save-game"
            disabled={fieldsDisabled()}
            onPress={() => void save()}
            class={primary().class}
            style={primary().style}
            hoverStyle={primary().hoverStyle}
            activeStyle={primary().activeStyle}
            focusStyle={primary().focusStyle}
            focusVisibleStyle={primary().focusVisibleStyle}
            disabledStyle={primary().disabledStyle}
          >
            {saveLabel()}
          </Button>
        </View>
      </View>
    </Dialog>
    <If when={pickerOpen()}>
      <Dialog
        open
        testID="cover-picker"
        accessibilityLabel="在线找封面"
        onOpenChange={(event) => {
          if (!event.open) pickerOpen.set(false);
        }}
        class={dialogClass}
        closeOnBackdropPress={false}
      >
        <View class="flex flex-col gap-3">
          <Text class="text-base font-medium text-foreground">在线找封面</Text>
          <View class="flex flex-col gap-1">
            <Text class="text-sm text-foreground">游戏搜索词</Text>
            <View class="flex flex-row gap-2">
              <Input
                testID="cover-query"
                accessibilityLabel="游戏搜索词"
                placeholder="试试游戏原名或发行年份"
                value={pickerQuery()}
                onChange={(event) => pickerQuery.set(event.value)}
                onSubmit={() => void searchPicker()}
                autoFocus
                class={inputClass + " flex-1"}
              />
              <Button
                testID="cover-search"
                disabled={pickerQuery().trim() === ""}
                onPress={() => void searchPicker()}
                class={secondaryButton}
              >
                搜索
              </Button>
            </View>
          </View>
          <If when={pickerStatus() !== ""}>
            <View testID="cover-picker-status" role="status">
              <Text class="text-xs text-muted-foreground">{pickerStatus()}</Text>
            </View>
          </If>
          <If when={pickerGallery() === null && pickerMatches().length > 0}>
            <Scroll
              testID="cover-matches"
              accessibilityLabel="匹配的游戏"
              class="max-h-64"
              contentClass="flex flex-col gap-1"
            >
              {pickerMatches().map((matched) => (
                <Button
                  testID={"cover-match-" + matched.id}
                  onPress={() => {
                    const found = lookup ?? { query: pickerQuery(), matches: pickerMatches() };
                    void showGameGrids(found, matched);
                  }}
                  class="flex-row items-center rounded-2xl border border-md-sys-color-outline-variant px-3 py-2.5 hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
                >
                  <Text class="text-sm text-foreground">{gameLabel(matched)}</Text>
                </Button>
              ))}
            </Scroll>
          </If>
          <If when={pickerGallery()}>
            {(gallery) => (
              <View
                testID="cover-gallery"
                accessibilityLabel="候选封面"
                class="flex flex-row flex-wrap gap-2"
              >
                {gallery().grids.map((grid, index) => (
                  <CoverChoice
                    grid={grid}
                    index={index + 1}
                    selected={isSelectedGrid(grid)}
                    onPick={() => chooseGrid(grid)}
                  />
                ))}
              </View>
            )}
          </If>
          <View class="flex flex-row justify-end gap-2">
            <If when={pickerConfigure()}>
              <Button
                testID="cover-picker-configure"
                onPress={() => settingsOpen.set(true)}
                class={secondaryButton}
              >
                配置 API Key
              </Button>
            </If>
            <If when={pickerGallery() !== null}>
              <Button testID="cover-change-game" onPress={changeGame} class={secondaryButton}>
                切换匹配的游戏
              </Button>
            </If>
            <Button
              testID="cover-picker-close"
              onPress={() => pickerOpen.set(false)}
              class={secondaryButton}
            >
              关闭
            </Button>
          </View>
        </View>
      </Dialog>
    </If>
    <If when={settingsOpen()}>
      <CoverSettingsDialog
        api={coversApi}
        configured={configuration() === "ready"}
        onClose={() => settingsOpen.set(false)}
        onSaved={coverSettingsSaved}
      />
    </If>
    </>
  );
}
