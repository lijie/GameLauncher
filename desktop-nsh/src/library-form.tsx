import { effect, Scroll, signal, Text, View } from "nsh";
import { Button, Dialog, Input } from "nsh/base";
import type { CoverEdit, DirectoryEdit, Game, GameSave } from "desktop-native";
import { formatArguments, nameMatches, parseArguments } from "./format";
import { errorText } from "./launch";
import type { LibraryApi, PathKind } from "./library-api";
import { dialogClass, inputClass, primaryButton, secondaryButton } from "./library-styles";

/** An existing entry in the add-game picker, with whether it is in the archive. */
export interface EntryCandidate extends Game {
  archived: boolean;
}

/** Looks through the library's entries to configure an existing one locally, or start a new entry. */
export function EntryPickerDialog(props: {
  api: LibraryApi;
  onCancel: () => void;
  onPick: (game: EntryCandidate) => void;
  onCreate: (title: string) => void;
}) {
  const query = signal("");
  const candidates = signal<EntryCandidate[]>([]);
  const loading = signal(true);
  const notice = signal("");

  effect(() => {
    let active = true;
    void (async () => {
      try {
        const [current, archived] = await Promise.all([
          props.api.games(false, false),
          props.api.games(true, false),
        ]);
        if (!active) return;
        candidates.set([
          ...current.entries.map((game) => ({ ...game, archived: false })),
          ...archived.entries.map((game) => ({ ...game, archived: true })),
        ]);
      } catch (error) {
        if (active) notice.set("无法读取条目 · " + errorText(error));
      } finally {
        if (active) loading.set(false);
      }
    })();
    return () => {
      active = false;
    };
  });

  const results = () => candidates().filter((game) => nameMatches(game.title, query()));

  return (
    <Dialog
      open
      testID="entry-picker"
      accessibilityLabel="添加游戏"
      onOpenChange={(event) => {
        if (!event.open) props.onCancel();
      }}
      class={dialogClass}
      backdropClass="bg-black/40"
    >
      <View class="flex flex-col gap-3">
        <Text testID="entry-picker-heading" class="text-base font-medium text-foreground">
          添加游戏
        </Text>
        <Text class="text-sm text-muted-foreground">按名称查找已有游戏条目</Text>
        <Input
          testID="entry-search"
          accessibilityLabel="按名称查找已有游戏条目"
          value={query()}
          onChange={(event) => query.set(event.value)}
          placeholder="按名称查找已有游戏条目"
          autoFocus
          selectTextOnFocus
          disabled={loading()}
          class={inputClass}
        />
        <Scroll testID="entry-results" accessibilityLabel="匹配的游戏条目" class="max-h-72" contentClass="flex flex-col gap-1">
          <If when={results().length === 0}>
            <Text class="px-2 py-4 text-sm text-muted-foreground">没有匹配的游戏条目</Text>
          </If>
          {results().map((game) => (
            <Button
              testID={"entry-result-" + game.id}
              disabled={loading()}
              onPress={() => props.onPick(game)}
              class="flex flex-row items-center gap-3 rounded-md border border-transparent px-2 py-2 text-left hover:bg-accent disabled:opacity-50"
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
        <If when={notice() !== ""}>
          <Text testID="entry-notice" role="status" class="text-sm text-destructive">
            {notice()}
          </Text>
        </If>
        <View class="flex flex-row justify-end gap-2">
          <Button testID="entry-cancel" onPress={props.onCancel} class={secondaryButton}>
            取消
          </Button>
          <Button
            testID="entry-create"
            disabled={loading()}
            onPress={() => props.onCreate(query().trim())}
            class={primaryButton}
          >
            新建游戏条目
          </Button>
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

type CoverSelection = { kind: "original" } | { kind: "cleared" } | { kind: "local"; path: string };

/** Adds a game, edits one, or gives an existing entry its local installation. */
export function GameFormDialog(props: {
  api: LibraryApi;
  target: GameFormTarget;
  onCancel: () => void;
  onSaved: (result: GameFormResult) => void;
  onLoadError: (message: string) => void;
}) {
  const game = props.target.game;
  const reuse = props.target.reuse;
  const title = signal(game ? "" : props.target.newTitle ?? "");
  const executable = signal("");
  const argumentText = signal("");
  const workingDirectory = signal("");
  const saveDirectory = signal("");
  const cover = signal<CoverSelection>({ kind: "original" });
  const originalHasCover = signal(false);
  const initial = signal<FormValues | null>(null);
  const loading = signal(Boolean(game));
  const saving = signal(false);
  const picking = signal(false);
  const error = signal("");
  const offerKeepOriginal = signal(false);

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

  const heading = () =>
    reuse || (game && !game.installed) ? "配置本机安装" : game ? "编辑游戏" : "新建游戏条目";
  const saveLabel = () => (game ? "保存更改" : "添加到游戏库");
  const hasCoverNow = () => cover().kind === "local" || (cover().kind === "original" && originalHasCover());
  const coverPlaceholder = () =>
    cover().kind === "original" && originalHasCover() ? "已设置封面" : "未设置封面";
  const coverPath = () => {
    const selection = cover();
    return selection.kind === "local" ? selection.path : "";
  };
  const fieldsDisabled = () => loading() || saving() || picking();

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
      else cover.set({ kind: "local", path: selected });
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
        result = await props.api.editGame(game.id, {
          title: reuse || title() === base.title ? undefined : title(),
          executable: executable() === base.executable ? undefined : executable(),
          args: argumentText() === base.argumentText ? undefined : parseArguments(argumentText()),
          working_directory: cwdEdit,
          save_directory: saveDirEdit,
          cover: reuse ? undefined : coverEdit,
        });
      } else {
        const saveDir = saveDirectory().trim() ? saveDirectory() : null;
        const local = cover();
        result = await props.api.addGame(
          title(),
          {
            executable: executable().trim(),
            args: parseArguments(argumentText()),
            working_directory: workingDirectory().trim() || null,
            save_directory: saveDir,
          },
          local.kind === "local" ? local.path : null,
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
    cover.set({ kind: "original" });
    offerKeepOriginal.set(false);
    void save();
  }

  return (
    <Dialog
      open
      testID="game-dialog"
      accessibilityLabel={heading()}
      onOpenChange={(event) => {
        if (!event.open && !saving() && !picking()) props.onCancel();
      }}
      class={dialogClass}
      backdropClass="bg-black/40"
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
            onChange={(event) => title.set(event.value)}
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
              value={coverPath()}
              placeholder={coverPlaceholder()}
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
            <If when={!reuse && hasCoverNow()}>
              <Button
                testID="remove-cover"
                disabled={fieldsDisabled()}
                onPress={() => cover.set({ kind: "cleared" })}
                class={secondaryButton}
              >
                移除封面
              </Button>
            </If>
          </View>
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
          <Button testID="save-game" disabled={fieldsDisabled()} onPress={() => void save()} class={primaryButton}>
            {saveLabel()}
          </Button>
        </View>
      </View>
    </Dialog>
  );
}
