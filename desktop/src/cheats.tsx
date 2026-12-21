import { effect, signal, untracked, Scroll, Text, View } from "nsh";
import { Button, Checkbox, Input } from "nsh/base";
import type { Catalog, Change, CheatPlan, CheatsApi, ExportScope, Entry, Item, Version } from "./cheats-api";
import { nativeCheatsApi } from "./cheats-api";
import {
  candidateVersions,
  compareVersions,
  compatibilityOf,
  compatibilityText,
  defaultVersion,
  describeConflict,
  downloaded,
  favouriteAuthor,
  filters,
  kinds,
  label,
  latestEdit,
  libraryView,
  migrationSummary,
  release,
  sourceLabels,
  syncLabel,
  syncState,
  trashSummary,
  type Conflict,
  type FavoriteAuthor,
  type TrashedItem,
} from "./cheat-library";
import { AgentSettings, createRunState, RunPanel } from "./agent-run-ui";
import { busyGame } from "./agent-run";
import { createImporterState, Importer, TextCheatForm, TextEntries } from "./cheat-import-ui";
import { Prompts } from "./cheat-prompts-ui";
import { CeSettings, ToolPanel } from "./cheat-tools";
import {
  cardRecipe,
  Choice,
  columnClass,
  confirmDialog,
  multiInput,
  rowClass,
  Section,
  smallButton,
  StatusLine,
} from "./cheat-ui";
import { errorText } from "./launch";
import { inputClass, secondaryButton } from "./library-styles";
import { AppTopBar, type Page } from "./app-top-bar";
import { Icon, icons } from "./icons";

type Save = (change: Change) => Promise<boolean>;
/** Writes a migration export of `scope` to a folder the player picks. */
type Transfer = (scope: ExportScope) => Promise<void>;
type Panel = "import" | "text" | "prompts" | "authors" | "trash" | "run" | null;

// UI results that outlive a catalog refresh: nsh re-invokes components when
// their inputs change, so these cannot live in component-local signals.
const inspectStatus = signal<Record<string, string>>({});
const editingTextIds = signal<Record<string, boolean>>({});

function LinkForm(props: { item?: Item; game?: Entry; save: Save }) {
  const name = signal("");
  const url = signal("");
  // An existing item shows its current source; a refresh with a new source resets the field.
  effect(() => {
    const existing = props.item?.metadata.source_url;
    untracked(() => url.set(existing ?? ""));
  });
  async function submit() {
    const value = url().trim();
    const saved = await props.save(
      props.item
        ? { kind: "source", resource: props.item.id, url: value }
        : { kind: "add", game: props.game?.id ?? null, name: name(), url: value },
    );
    if (saved && !props.item) {
      name.set("");
      url.set("");
    }
  }
  return (
    <View testID="link-form" class={rowClass}>
      <If when={!props.item}>
        <Input
          testID="link-name"
          accessibilityLabel="资源名称"
          placeholder="资源名称"
          value={name()}
          onChange={(event) => name.set(event.value)}
          class={inputClass + " w-40"}
        />
      </If>
      <Input
        testID="link-url"
        accessibilityLabel="来源链接"
        placeholder="https://…"
        value={url()}
        onChange={(event) => url.set(event.value)}
        class={inputClass + " min-w-60 flex-1"}
      />
      <Button
        testID="link-save"
        disabled={!url().trim() || (!props.item && !name().trim())}
        onPress={() => void submit()}
        class={smallButton}
      >
        {props.item ? "保存来源" : props.game ? "为此游戏添加链接" : "收藏未关联链接"}
      </Button>
    </View>
  );
}

/** Fields two devices changed differently: both values are kept until the player picks one. */
function Pending(props: { conflicts: Conflict[]; catalog: Catalog; save: Save }) {
  const card = () => cardRecipe();
  return (
    <If when={props.conflicts.length > 0}>
      <View
        testID="pending-conflicts"
        role="group"
        accessibilityLabel="待裁决"
        class={card().class}
        style={card().style}
        hoverStyle={card().hoverStyle}
        activeStyle={card().activeStyle}
        focusStyle={card().focusStyle}
        focusVisibleStyle={card().focusVisibleStyle}
        disabledStyle={card().disabledStyle}
      >
        <Text class="text-sm font-medium text-foreground">
          待裁决 · 两台设备修改了同一项，选择要保留的内容
        </Text>
        {props.conflicts.map((conflict) => {
          const { field, options } = describeConflict(conflict, props.catalog);
          return (
            <View class={rowClass}>
              <Text class="text-sm text-foreground">{field}</Text>
              {options.map((option, choice) => (
                <Button
                  testID={"resolve-" + choice}
                  onPress={() =>
                    void props.save({
                      kind: "resolve",
                      record: conflict.record,
                      path: conflict.path,
                      choice,
                    })
                  }
                  class={smallButton}
                >
                  {"保留：" + option}
                </Button>
              ))}
            </View>
          );
        })}
      </View>
    </If>
  );
}

function NotesForm(props: { version: Version; save: Save }) {
  const instructions = signal(props.version.data.instructions);
  const hotkeys = signal<string[]>(props.version.data.features.map((f) => f.hotkey));
  effect(() => {
    const key =
      props.version.id +
      JSON.stringify([props.version.data.instructions, props.version.data.features]);
    void key;
    untracked(() => {
      instructions.set(props.version.data.instructions);
      hotkeys.set(props.version.data.features.map((f) => f.hotkey));
    });
  });
  async function submit() {
    const features = props.version.data.features.map((feature, i) => ({
      ...feature,
      hotkey: hotkeys()[i] ?? feature.hotkey,
    }));
    await props.save({
      kind: "notes",
      version: props.version.id,
      instructions: instructions(),
      features,
    });
  }
  return (
    <View testID="notes-form" class={columnClass}>
      <Input
        testID="notes-instructions"
        accessibilityLabel="说明"
        placeholder="说明"
        multiline
        value={instructions()}
        onChange={(event) => instructions.set(event.value)}
        class={multiInput}
      />
      {props.version.data.features.map((feature, i) => (
        <View class={rowClass}>
          <Text class="text-sm text-foreground">{feature.zh || feature.original}</Text>
          <Input
            testID={"notes-hotkey-" + i}
            accessibilityLabel={(feature.zh || feature.original) + " 快捷键"}
            value={hotkeys()[i] ?? ""}
            onChange={(event) =>
              hotkeys.set(hotkeys().map((h, j) => (j === i ? event.value : h)))
            }
            class={inputClass + " w-32"}
          />
        </View>
      ))}
      <View class={rowClass}>
        <Button testID="save-notes" onPress={() => void submit()} class={smallButton}>
          保存说明与快捷键
        </Button>
      </View>
      <Text class="text-xs text-muted-foreground">只改说明与快捷键，不改原件，也不影响本机信任。</Text>
    </View>
  );
}

function CompatibilityActions(props: { item: Item; game: Entry; version: Version; save: Save }) {
  const state = () => compatibilityOf(props.item, props.version);
  const mark = (next: "verified" | "invalid" | null) =>
    void props.save({
      kind: "compatibility",
      game: props.game.id,
      version: props.version.id,
      state: next,
    });
  return (
    <View
      testID="compatibility-actions"
      class={rowClass}
      role="group"
      accessibilityLabel="兼容性验证"
    >
      <If when={state() !== "verified"}>
        <Button testID="mark-verified" onPress={() => mark("verified")} class={smallButton}>
          标记已验证
        </Button>
      </If>
      <If when={state() !== "invalid"}>
        <Button testID="mark-invalid" onPress={() => mark("invalid")} class={smallButton}>
          标记已失效
        </Button>
      </If>
      <If when={state() !== "unverified"}>
        <Button testID="clear-compatibility" onPress={() => mark(null)} class={smallButton}>
          撤销兼容性标记
        </Button>
      </If>
      <Text class="text-xs text-muted-foreground">
        兼容性只记在本机，不改变本机信任，也不证明来源有效。
      </Text>
    </View>
  );
}

function Availability(props: {
  api: CheatsApi;
  item: Item;
  game?: Entry;
  version?: Version;
  save: Save;
}) {
  const checking = signal(false);
  const version = () => props.version;
  const statusKey = () => props.item.id + ":" + (version()?.id ?? "");
  const status = () => inspectStatus()[statusKey()] ?? "原件未校验 · 本机信任未知";
  const setStatus = (text: string) =>
    inspectStatus.update((map) => ({ ...map, [statusKey()]: text }));
  const compatibility = () => compatibilityText(props.item, version());
  const source = () =>
    props.item.metadata.source_url
      ? sourceLabels[props.item.metadata.source_status ?? "unknown"]
      : "来源缺失";
  const buildSummary = () => {
    const build = props.item.build;
    return build
      ? "游戏构建：" +
          (build.unreadable ? "无法读取 · " + build.unreadable : build.version || "无版本号")
      : "";
  };
  const needsDownload = () => !version() || !downloaded(version()!);
  const sync = () => (version() ? syncState(props.item, version()!) : undefined);
  const isText = () => props.item.metadata.kind === "text";
  const fileTool = () =>
    !needsDownload() && !sync() && !isText() ? version() : undefined;
  const gameAndVersion = () => {
    const game = props.game;
    const current = version();
    return game && current ? { game, version: current } : undefined;
  };

  async function inspect() {
    const current = version();
    if (!current) return;
    checking.set(true);
    try {
      const trusted = await props.api.inspectCheat(props.item.id, current.id);
      setStatus("原件完整 · 本机" + (trusted ? "已信任" : "未信任"));
    } catch (error) {
      setStatus("校验失败 · " + String(error) + " · 本机信任未知");
    } finally {
      checking.set(false);
    }
  }

  return (
    <View testID="availability" class={columnClass}>
      <If when={needsDownload()}>
        <Text class="text-sm text-foreground">
          {"待下载 · 兼容性：" + compatibility() + " · 来源：" + source() + " · 本机信任不适用"}
        </Text>
      </If>
      <If when={sync() === "syncing"}>
        <Text class="text-sm text-foreground">
          {"同步中 · 原件尚未全部到达，暂不可打开 · 兼容性：" +
            compatibility() +
            " · 来源：" +
            source()}
        </Text>
      </If>
      <If when={sync() === "damaged"}>
        <Text class="text-sm text-foreground">
          {"损坏 · 原件未通过校验，等待重新同步，暂不可打开 · 兼容性：" +
            compatibility() +
            " · 来源：" +
            source()}
        </Text>
      </If>
      <If when={!needsDownload() && !sync() && isText()}>
        <View class={columnClass}>
          <Text class="text-sm text-foreground">
            {"文本完整 · 兼容性：" + compatibility() + " · 来源：" + source() + " · 本机信任不适用"}
          </Text>
          <If when={buildSummary() !== ""}>
            <Text class="text-xs text-muted-foreground">{buildSummary()}</Text>
          </If>
        </View>
      </If>
      <If when={fileTool()}>
        {(current) => (
          <View class={columnClass}>
            <View class={rowClass}>
              <View testID="inspect-status" role="status">
                <Text class="text-sm text-foreground">
                  {status() +
                    " · 兼容性：" +
                    compatibility() +
                    " · 来源：" +
                    source() +
                    " · 来源有效性和本机信任都不证明兼容"}
                </Text>
              </View>
              <Button
                testID="inspect-cheat"
                disabled={checking()}
                onPress={() => void inspect()}
                class={smallButton}
              >
                {checking() ? "校验中…" : "校验原件与本机信任"}
              </Button>
            </View>
            <If when={buildSummary() !== ""}>
              <Text class="text-xs text-muted-foreground">{buildSummary()}</Text>
            </If>
            <If when={current().data.files.length > 0}>
              <ToolPanel
                api={props.api}
                item={props.item}
                version={current()}
                saveTiming={(timing) => props.save({ kind: "timing", resource: props.item.id, timing })}
              />
            </If>
          </View>
        )}
      </If>
      <If when={gameAndVersion()}>
        {(both) => (
          <CompatibilityActions
            item={props.item}
            game={both().game}
            version={both().version}
            save={props.save}
          />
        )}
      </If>
    </View>
  );
}

/** Releases after the default that arrived as candidates: the default and history stay put. */
function Candidates(props: { item: Item; game?: Entry }) {
  const current = () => defaultVersion(props.item, props.game) ?? props.item.versions.at(-1);
  const listed = () => {
    const items = candidateVersions(props.item, props.game);
    const now = current();
    return items.length && now ? { items, now } : undefined;
  };
  const card = () => cardRecipe();
  return (
    <If when={listed()}>
      {(value) => (
        <View
          testID="candidate-updates"
          role="group"
          accessibilityLabel="候选更新"
          class={card().class}
          style={card().style}
          hoverStyle={card().hoverStyle}
          activeStyle={card().activeStyle}
          focusStyle={card().focusStyle}
          focusVisibleStyle={card().focusVisibleStyle}
          disabledStyle={card().disabledStyle}
        >
          <Text class="text-sm font-medium text-foreground">
            {"候选更新（" + value().items.length + "）· 默认版本与历史不变"}
          </Text>
          {value().items.map((version) => {
            const changes = () => compareVersions(version, value().now);
            return (
              <View class={columnClass}>
                <Text class="text-sm text-foreground">
                  {release(version) +
                    " · 兼容性：" +
                    compatibilityText(props.item, version) +
                    " · 可获取性：" +
                    (syncLabel(props.item, version) ?? "完整") +
                    " · 当前默认：" +
                    release(value().now)}
                </Text>
                <Text class="text-xs text-muted-foreground">
                  {[
                    version.data.game_version && "适用 " + version.data.game_version,
                    version.data.channel,
                    version.data.evidence,
                    version.data.features.length + version.data.entries.length + " 项功能",
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </Text>
                <If when={changes().length > 0}>
                  <Text class="text-xs text-muted-foreground">
                    {"相对默认：" + changes().join("；")}
                  </Text>
                </If>
              </View>
            );
          })}
          <Text class="text-xs text-muted-foreground">
            在下方版本历史中可把候选设为默认；新版本不会自动成为默认，也不沿用旧信任或旧验证。
          </Text>
        </View>
      )}
    </If>
  );
}

function History(props: { item: Item; game?: Entry; save: Save }) {
  const current = () => defaultVersion(props.item, props.game) ?? props.item.versions.at(-1);
  const versions = () => props.item.versions.slice().reverse();
  const card = () => cardRecipe();
  return (
    <Section
      title={"版本历史与默认选择（" + props.item.versions.length + "）"}
      testID="version-history"
      stateKey={"history:" + props.item.id}
    >
      <View testID="version-list" class={columnClass}>
        {versions().map((v) => {
          const d = v.data;
          const parent = () => props.item.versions.find((p) => p.id === d.parent_id);
          const header = () =>
            [
              release(v),
              d.release && "· " + v.id.slice(0, 8),
              d.personal && "个人修改",
              parent() && "源自 " + release(parent()!),
              syncLabel(props.item, v),
            ]
              .filter(Boolean)
              .join(" ");
          const summary = () =>
            [
              d.game_name,
              d.channel,
              d.game_version,
              d.imported_metadata?.author,
              d.imported_metadata?.source_url,
              d.instructions,
            ]
              .filter(Boolean)
              .join(" · ");
          const gameForCompatibility = () => {
            const game = props.game;
            return game && v.id !== current()?.id ? game : undefined;
          };
          return (
            <View
              testID={"version-" + v.id}
              class={card().class}
              style={card().style}
              hoverStyle={card().hoverStyle}
              activeStyle={card().activeStyle}
              focusStyle={card().focusStyle}
              focusVisibleStyle={card().focusVisibleStyle}
              disabledStyle={card().disabledStyle}
            >
              <Text class="text-sm font-medium text-foreground">{header()}</Text>
              <If when={summary() !== ""}>
                <Text class="text-xs text-muted-foreground">{summary()}</Text>
              </If>
              {d.features.map((feature) => (
                <Text class="text-xs text-muted-foreground">
                  {Object.values(feature).filter(Boolean).join(" · ")}
                </Text>
              ))}
              <If when={d.entries.length > 0}>
                <TextEntries entries={d.entries} />
              </If>
              <If when={!!d.instructions || d.features.length > 0}>
                <Section
                  title="编辑说明与快捷键"
                  testID={"notes-toggle-" + v.id}
                  stateKey={"notes:" + v.id}
                >
                  <NotesForm version={v} save={props.save} />
                </Section>
              </If>
              <If when={props.game}>
                {(game) => (
                  <View class={rowClass}>
                    {(["shared", "local"] as const).map((scope) => {
                      const selected = () => game().defaults[scope] === v.id;
                      return (
                        <Button
                          testID={"default-" + scope + "-" + v.id}
                          selected={selected()}
                          onPress={() =>
                            void props.save({
                              kind: "default",
                              game: game().id,
                              scope,
                              version: selected() ? null : v.id,
                            })
                          }
                          class={smallButton + (selected() ? " bg-accent" : "")}
                        >
                          {(selected() ? "取消" : "设为") +
                            (scope === "local" ? "本机覆盖" : "共享默认")}
                        </Button>
                      );
                    })}
                    <If when={(game().defaults.local ?? game().defaults.shared) === v.id}>
                      <Text class="text-sm text-foreground">★ 当前默认</Text>
                    </If>
                  </View>
                )}
              </If>
              <If when={gameForCompatibility()}>
                {(game) => (
                  <CompatibilityActions
                    item={props.item}
                    game={game()}
                    version={v}
                    save={props.save}
                  />
                )}
              </If>
            </View>
          );
        })}
      </View>
    </Section>
  );
}

/** Favourite authors: an ordering and prompt preference. Nothing here grants trust. */
function AuthorRow(props: { author: FavoriteAuthor; first: boolean; last: boolean; save: Save }) {
  const website = signal(props.author.website);
  const rating = signal(props.author.rating);
  const notes = signal(props.author.notes);
  const card = () => cardRecipe();
  effect(() => {
    const key = JSON.stringify([
      props.author.id,
      props.author.website,
      props.author.rating,
      props.author.notes,
    ]);
    void key;
    untracked(() => {
      website.set(props.author.website);
      rating.set(props.author.rating);
      notes.set(props.author.notes);
    });
  });
  return (
    <View
      testID={"author-" + props.author.id}
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <View class={rowClass}>
        <Text class="text-sm font-medium text-foreground">{props.author.name}</Text>
        <Text class="text-xs text-muted-foreground">
          {props.author.count +
            " 份资源 · 评价 " +
            props.author.rating +
            "/5" +
            (props.author.homepage ? " · " + props.author.homepage : "")}
        </Text>
        <Button
          testID="author-up"
          disabled={props.first}
          accessibilityLabel={"上移作者 · " + props.author.name}
          onPress={() =>
            void props.save({ kind: "move_author", id: props.author.id, direction: -1 })
          }
          class={smallButton}
        >
          ↑
        </Button>
        <Button
          testID="author-down"
          disabled={props.last}
          accessibilityLabel={"下移作者 · " + props.author.name}
          onPress={() => void props.save({ kind: "move_author", id: props.author.id, direction: 1 })}
          class={smallButton}
        >
          ↓
        </Button>
        <Button
          testID="remove-author"
          onPress={() => void props.save({ kind: "remove_author", id: props.author.id })}
          class={smallButton}
        >
          取消收藏
        </Button>
      </View>
      <View class={rowClass}>
        <Input
          testID="author-website"
          accessibilityLabel={"作者网站 · " + props.author.name}
          placeholder="作者网站 https://…"
          value={website()}
          onChange={(event) => website.set(event.value)}
          class={inputClass + " min-w-48 flex-1"}
        />
        <Choice
          testID="author-rating"
          accessibilityLabel={"作者评价 · " + props.author.name}
          value={String(rating())}
          items={[0, 1, 2, 3, 4, 5].map((stars) => ({ value: String(stars), title: stars + " 星" }))}
          onChange={(value) => rating.set(Number(value))}
        />
        <Input
          testID="author-notes"
          accessibilityLabel={"作者备注 · " + props.author.name}
          placeholder="备注"
          value={notes()}
          onChange={(event) => notes.set(event.value)}
          class={inputClass + " min-w-40 flex-1"}
        />
        <Button
          testID="save-author"
          onPress={() =>
            void props.save({
              kind: "edit_author",
              id: props.author.id,
              website: website(),
              rating: rating(),
              notes: notes(),
            })
          }
          class={smallButton}
        >
          保存
        </Button>
      </View>
    </View>
  );
}

function Authors(props: { catalog: Catalog; save: Save }) {
  const authors = () => props.catalog.authors ?? [];
  const card = () => cardRecipe();
  const name = signal("");
  const homepage = signal("");
  async function add() {
    if (await props.save({ kind: "favorite_author", name: name(), homepage: homepage() })) {
      name.set("");
      homepage.set("");
    }
  }
  return (
    <View
      testID="authors-panel"
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <Text class="text-sm font-medium text-foreground">{"收藏作者（" + authors().length + "）"}</Text>
      <Text class="text-sm text-muted-foreground">
        只影响资源排序和提示词的搜索偏好，并按此顺序列出优先作者。不授信、不改变默认版本，也不证明兼容。同名不同主页是不同作者。
      </Text>
      <If when={!authors().length}>
        <View role="status">
          <Text class="text-sm text-muted-foreground">
            还没有收藏作者。可从资源旁点「收藏作者」，或在下方手动添加。
          </Text>
        </View>
      </If>
      {authors().map((author, index) => (
        <AuthorRow
          author={author}
          first={index === 0}
          last={index === authors().length - 1}
          save={props.save}
        />
      ))}
      <View class={rowClass}>
        <Input
          testID="author-name"
          accessibilityLabel="作者名称"
          placeholder="作者名称"
          value={name()}
          onChange={(event) => name.set(event.value)}
          class={inputClass + " w-40"}
        />
        <Input
          testID="author-homepage"
          accessibilityLabel="作者主页"
          placeholder="作者主页 https://…"
          value={homepage()}
          onChange={(event) => homepage.set(event.value)}
          class={inputClass + " min-w-60 flex-1"}
        />
        <Button
          testID="add-author"
          disabled={!name().trim()}
          onPress={() => void add()}
          class={smallButton}
        >
          收藏作者
        </Button>
      </View>
    </View>
  );
}

/** Deleted resources wait here for the shared retention period, then go for good. */
function Trash(props: { catalog: Catalog; save: Save }) {
  const trash = () => props.catalog.trash ?? [];
  const card = () => cardRecipe();
  const days = signal(String(props.catalog.trash_days ?? 30));
  const daysValid = () =>
    /^\d+$/.test(days().trim()) && Number(days()) >= 1 && Number(days()) <= 3650;
  effect(() => {
    const value = props.catalog.trash_days ?? 30;
    untracked(() => days.set(String(value)));
  });
  async function purge(item: TrashedItem) {
    const confirmed = await confirmDialog(
      "永久删除「" + item.metadata.name + "」？",
      "所有设备同步后都无法恢复。金手指历史中用过的版本仍会保留。",
      "永久删除",
    );
    if (confirmed) await props.save({ kind: "purge", resource: item.id });
  }
  return (
    <View
      testID="trash-panel"
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <Text class="text-sm font-medium text-foreground">{"回收站（" + trash().length + "）"}</Text>
      <Text class="text-sm text-muted-foreground">
        删除的资源在这里保留，到期后在所有设备上永久删除。恢复后关联的游戏和默认选择照常可用。永久删除只回收没有其他资源、金手指历史或待裁决项仍在使用的原件。
      </Text>
      <View class={rowClass}>
        <Text class="text-sm text-foreground">保留</Text>
        <Input
          testID="trash-days"
          accessibilityLabel="回收站保留天数"
          value={days()}
          onChange={(event) => days.set(event.value)}
          class={inputClass + " w-24"}
        />
        <Text class="text-sm text-foreground">天</Text>
        <Button
          testID="save-trash-days"
          disabled={!daysValid()}
          onPress={() => void props.save({ kind: "trash_days", days: Number(days()) })}
          class={smallButton}
        >
          保存
        </Button>
        <Text class="text-xs text-muted-foreground">所有设备共用</Text>
      </View>
      <If when={!trash().length}>
        <View role="status">
          <Text class="text-sm text-muted-foreground">回收站是空的。</Text>
        </View>
      </If>
      {trash().map((item) => (
        <View testID={"trash-" + item.id} class={rowClass}>
          <Text class="text-sm font-medium text-foreground">{item.metadata.name}</Text>
          <Text class="text-xs text-muted-foreground">
            {trashSummary(item, props.catalog.games) +
              " · 删除于 " +
              new Date(item.deleted_unix_ms).toLocaleString()}
          </Text>
          <Button
            testID={"restore-" + item.id}
            onPress={() => void props.save({ kind: "restore", resource: item.id })}
            class={smallButton}
          >
            恢复
          </Button>
          <Button
            testID={"purge-" + item.id}
            onPress={() => void purge(item)}
            class={smallButton}
          >
            永久删除
          </Button>
        </View>
      ))}
    </View>
  );
}

function Resource(props: {
  api: CheatsApi;
  item: Item;
  game?: Entry;
  catalog: Catalog;
  save: Save;
  transfer: Transfer;
  busy: boolean;
}) {
  const target = signal("");
  const card = () => cardRecipe();
  const editingText = () => editingTextIds()[props.item.id] === true;
  const setEditingText = (value: boolean) =>
    editingTextIds.update((map) => ({ ...map, [props.item.id]: value }));
  const metadata = () => props.item.metadata;
  const chosen = () => defaultVersion(props.item, props.game);
  const current = () => chosen() ?? props.item.versions.at(-1);
  const latest = () => {
    const kind = metadata().kind;
    const base = current();
    return kind === "text" && base ? latestEdit(props.item, base) : undefined;
  };
  const text = () => {
    const shown = latest();
    return shown && shown.data.entries.length > 0 ? shown : undefined;
  };
  const favorite = () => favouriteAuthor(props.catalog.authors, metadata());
  const otherGames = () => props.catalog.games.filter((g) => g !== props.game);

  async function remove() {
    const confirmed = await confirmDialog(
      "把「" + metadata().name + "」移到回收站？",
      "所有设备同步后都会移入，" +
        (props.catalog.trash_days ?? 30) +
        " 天内可恢复。若另一台设备同时修改了它，会保留修改并请你再选一次。",
      "删除资源",
    );
    if (confirmed) await props.save({ kind: "delete", resource: props.item.id });
  }

  return (
    <View
      testID={"resource-" + props.item.id}
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <View class={rowClass}>
        <Text class="text-base font-medium text-foreground">
          {(chosen() ? "★ 默认 · " : "") + metadata().name}
        </Text>
        <Text class="text-xs text-muted-foreground">
          {kinds[metadata().kind] +
            " · " +
            (metadata().author || "作者未知") +
            " · " +
            (current()
              ? release(current()!) +
                " · " +
                (current()!.data.features.length + current()!.data.entries.length) +
                " 项功能"
              : "暂无版本")}
        </Text>
        <If when={metadata().author.trim() !== ""}>
          <Button
            testID="favorite-author"
            selected={Boolean(favorite())}
            onPress={() => {
              const existing = favorite();
              void props.save(
                existing
                  ? { kind: "remove_author", id: existing.id }
                  : {
                      kind: "favorite_author",
                      name: metadata().author,
                      homepage: metadata().author_url ?? "",
                    },
              );
            }}
            class={smallButton + (favorite() ? " bg-accent" : "")}
          >
            {favorite() ? "★ 已收藏作者（点击取消）" : "收藏作者"}
          </Button>
        </If>
      </View>
      <Pending conflicts={props.item.conflicts ?? []} catalog={props.catalog} save={props.save} />
      <Candidates item={props.item} game={props.game} />
      <Availability
        api={props.api}
        item={props.item}
        game={props.game}
        version={current()}
        save={props.save}
      />
      <If when={metadata().notes !== ""}>
        <Text class="text-sm text-foreground">{metadata().notes}</Text>
      </If>
      <If when={text()}>
        {(shown) => (
          <View class={columnClass}>
            <If when={!editingText()}>
              <Section
                title={
                  "查看或复制秘籍（" +
                  shown().data.entries.length +
                  " 条 · " +
                  release(shown()) +
                  (shown() !== current() ? " · 基于默认版本的个人修改" : "") +
                  "）"
                }
                testID="resource-text-toggle"
              >
                <TextEntries entries={shown().data.entries} />
                <Button
                  testID="edit-text-entries"
                  onPress={() => setEditingText(true)}
                  class={smallButton}
                >
                  编辑秘籍
                </Button>
              </Section>
            </If>
            <If when={editingText()}>
              <TextCheatForm
                title={"编辑秘籍 · " + metadata().name}
                renameable={false}
                initial={{ name: metadata().name, entries: shown().data.entries }}
                cancel={() => setEditingText(false)}
                save={async (_, entries) => {
                  const saved = await props.save({
                    kind: "edit_text",
                    resource: props.item.id,
                    parent: shown().id,
                    entries,
                  });
                  if (saved) setEditingText(false);
                  return saved;
                }}
              />
            </If>
          </View>
        )}
      </If>
      <If when={props.item.versions.length > 0}>
        <History item={props.item} game={props.game} save={props.save} />
      </If>
      <Section
        title="编辑来源与关联"
        testID="resource-edit-toggle"
        stateKey={"edit:" + props.item.id}
      >
        <View class={columnClass}>
          <LinkForm item={props.item} save={props.save} />
          <View class={rowClass}>
            <Choice
              testID="associate-game"
              accessibilityLabel="关联游戏"
              value={target()}
              items={[
                { value: "", title: "选择游戏条目" },
                ...otherGames().map((g) => ({ value: String(g.id), title: label(g) })),
              ]}
              onChange={(value) => target.set(value)}
            />
            <Button
              testID="associate-save"
              disabled={!target()}
              onPress={() =>
                void props.save({
                  kind: "associate",
                  game: Number(target()),
                  resource: props.item.id,
                })
              }
              class={smallButton}
            >
              关联
            </Button>
            <If when={props.game}>
              <Button
                testID="disassociate"
                onPress={() =>
                  void props.save({ kind: "associate", game: null, resource: props.item.id })
                }
                class={smallButton}
              >
                解除关联
              </Button>
            </If>
          </View>
          <If when={props.game}>
            <Text class="text-xs text-muted-foreground">
              更换或解除关联会清除此资源在原游戏中的默认选择。
            </Text>
          </If>
          <View class={rowClass}>
            <Button
              testID="export-resource"
              disabled={props.busy}
              onPress={() => void props.transfer({ kind: "resource", resource: props.item.id })}
              class={smallButton}
            >
              导出（含全部版本）
            </Button>
            <Button testID="delete-resource" onPress={() => void remove()} class={smallButton}>
              删除资源
            </Button>
          </View>
        </View>
      </Section>
    </View>
  );
}

/** The cheats page: catalog, import/export, prompts, tools and trust, authors and trash. */
export function CheatsPage(props: {
  page?: Page;
  onPage?: (page: Page) => void;
  api?: CheatsApi;
  initialGame?: number | null;
  /** Opens the reference window for a game; rejects with a message for the page's error line. */
  onOpenReference?: (gameId: number) => Promise<void> | void;
}) {
  const api = props.api ?? nativeCheatsApi();
  const card = () => cardRecipe();
  const focus = signal<number | null>(props.initialGame ?? null);
  const catalog = signal<Catalog | null>(null);
  const loading = signal(true);
  const error = signal("");
  const notice = signal("");
  const busy = signal(false);
  const query = signal("");
  const filter = signal("全部");
  const panel = signal<Panel>(null);
  const importer = createImporterState();
  // The game whose import entry is greyed out while its Agent runs; the rest stays usable.
  const run = createRunState(api);
  // The package a finished run brought into the import preview, if any.
  const importSeed = signal<string[] | null>(null);
  const plan = signal<CheatPlan | null>(null);
  const planLoading = signal(false);
  const planSaving = signal(false);
  const planError = signal("");
  let request = 0;
  let planRequest = 0;
  let planRefreshQueued = false;

  function clearPlan(): void {
    planRequest += 1;
    planRefreshQueued = false;
    plan.set(null);
    planLoading.set(false);
    planSaving.set(false);
    planError.set("");
  }

  async function loadPlan(gameId: number): Promise<void> {
    const token = ++planRequest;
    planLoading.set(true);
    planSaving.set(false);
    planError.set("");
    try {
      const result = await api.cheatPlan(gameId);
      if (token !== planRequest) return;
      plan.set(result);
      planError.set("");
    } catch (reason) {
      if (token !== planRequest) return;
      plan.set(null);
      planError.set(errorText(reason));
    } finally {
      if (token === planRequest) planLoading.set(false);
    }
  }

  async function toggleCheatPreference(gameId: number, checked: boolean): Promise<void> {
    const focused = game();
    if (!focused || focused.id !== gameId || focused.archived) return;
    if (busy() || planLoading() || planSaving() || !plan()) return;
    const token = ++planRequest;
    planSaving.set(true);
    error.set("");
    try {
      const updated = await api.setCheatPreference(gameId, checked);
      if (token !== planRequest) return;
      plan.set(updated);
      planError.set("");
    } catch (reason) {
      if (token !== planRequest) return;
      error.set("无法保存启动偏好 · " + errorText(reason));
    } finally {
      if (token === planRequest) {
        planSaving.set(false);
        if (planRefreshQueued && focus() === gameId) {
          planRefreshQueued = false;
          void loadPlan(gameId);
        }
      }
    }
  }

  async function refresh(): Promise<void> {
    const token = ++request;
    try {
      const result = await api.cheatCatalog();
      if (token !== request) return;
      catalog.set(result);
      error.set("");
      const currentGame = focus();
      if (currentGame !== null) {
        if (planSaving()) {
          planRefreshQueued = true;
        } else {
          void loadPlan(currentGame);
        }
      }
    } catch (reason) {
      if (token !== request) return;
      error.set(String(reason));
    } finally {
      if (token === request) loading.set(false);
    }
  }

  // Load once on mount, after the first render.
  effect(() => {
    queueMicrotask(() => {
      void untracked(() => refresh());
    });
  });

  const game = () => catalog()?.games.find((g) => g.id === focus());
  const orphans = () => catalog()?.resources.filter((item) => !item.entry_id) ?? [];
  const view = () => {
    const current = catalog();
    return current ? libraryView(current, filter(), query()) : null;
  };
  const groups = () => {
    const listed = view();
    if (!listed) return [];
    const focused = game();
    return focused ? listed.groups.filter((group) => group.game?.id === focused.id) : listed.groups;
  };

  function select(id: number | null) {
    const changed = untracked(focus) !== id;
    focus.set(id);
    query.set("");
    filter.set("全部");
    error.set("");
    notice.set("");
    importer.reset();
    importSeed.set(null);
    run.reset();
    panel.set(null);
    if (changed) {
      clearPlan();
      if (id !== null) void loadPlan(id);
    }
  }

  const cheatEnableChecked = () => Boolean(plan()?.always);
  const cheatEnableDisabled = () => {
    const focused = game();
    return !focused || focused.archived || busy() || planLoading() || planSaving() || !plan();
  };
  const cheatEnableStatus = (): string => {
    const focused = game();
    if (!focused) return "";
    if (focused.archived) return "游戏已归档";
    if (planLoading()) return "正在读取本机启动偏好…";
    if (planError() !== "") return "无法读取本机启动偏好 · " + planError();
    const current = plan();
    if (!current) return "";
    if (current.always) {
      return current.tool
        ? "启动游戏时自动拉起 · " + current.tool.name + "（仅本机）"
        : "已启用，但" + (current.reason ?? "默认金手指不可用") + "，启动游戏时将正常启动";
    }
    return current.tool
      ? "勾选后启动游戏时自动拉起 · " + current.tool.name + "（仅本机）"
      : "勾选后启动游戏时自动拉起默认金手指（仅本机）";
  };

  function togglePanel(next: Exclude<Panel, null>) {
    const opening = panel() !== next;
    panel.set(opening ? next : null);
    if (opening && next === "import") {
      importer.reset();
      importSeed.set(null);
    }
  }

  /** The game whose Agent is running, if any: only its import entry is greyed out. */
  const runningGameId = () => {
    const current = run.view();
    return current ? busyGame(current) : null;
  };

  const save: Save = async (change) => {
    if (busy() || planSaving()) return false;
    busy.set(true);
    error.set("");
    try {
      await api.changeCheat(change);
      await refresh();
      if (change.kind === "add" || change.kind === "new_text") select(focus());
      return true;
    } catch (reason) {
      error.set(String(reason));
      return false;
    } finally {
      busy.set(false);
    }
  };

  const transfer: Transfer = async (scope) => {
    if (busy()) return;
    error.set("");
    notice.set("");
    try {
      const folder = await api.choosePath("cheat_export");
      if (!folder) return;
      busy.set(true);
      const done = await api.exportCheats(scope, folder);
      const { resources, versions, files } = done.exported;
      notice.set(
        "已导出 " +
          resources +
          " 份资源、" +
          versions +
          " 个版本、" +
          files +
          " 个原件和 README 到 " +
          done.output +
          "。不含本机信任，可在其他电脑离线导入。",
      );
    } catch (reason) {
      error.set("导出失败 · " + String(reason));
    } finally {
      busy.set(false);
    }
  };

  async function importMigration() {
    if (busy() || planSaving()) return;
    error.set("");
    notice.set("");
    try {
      const path = await api.choosePath("cheat_migration");
      if (!path) return;
      busy.set(true);
      const check = await api.importCheatExport(path, false);
      busy.set(false);
      const confirmed = await confirmDialog(
        "导入迁移包",
        migrationSummary(check, false) + "\n\n确定导入？",
        "导入",
      );
      if (!confirmed) return;
      busy.set(true);
      const done = await api.importCheatExport(path, true);
      notice.set(migrationSummary(done, true));
    } catch (reason) {
      error.set("导入迁移包失败，资源库未改变 · " + String(reason));
      busy.set(false);
      return;
    }
    // The import has committed; a failed refresh only means the list is stale.
    try {
      await refresh();
      if (error() !== "") {
        error.set("已导入，但刷新列表失败，请重新打开金手指页 · " + error());
      }
    } finally {
      busy.set(false);
    }
  }

  async function refreshChecks() {
    await refresh();
    if (error() === "") notice.set("已重新读取游戏文件、兼容性标记与候选更新");
  }

  const counts = () => view()?.counts ?? { covered: 0, games: 0, resources: 0 };
  const coverage = () =>
    "覆盖 " +
    counts().covered +
    " / " +
    counts().games +
    " 款游戏（" +
    (counts().games ? Math.round((100 * counts().covered) / counts().games) : 0) +
    "%）· " +
    counts().resources +
    " 份资源 · " +
    orphans().length +
    " 份未关联";

  return (
    <View testID="page-cheats" class="flex flex-1 flex-col min-h-0 gap-5 px-8 py-6">
      <AppTopBar title="金手指" page={props.page} onPage={props.onPage}>
        <If when={game()}>
          <Button testID="cheats-all-games" onPress={() => select(null)} class={secondaryButton}>
            全部游戏
          </Button>
        </If>
        <If when={!catalog() && error() !== ""}>
          <Button
            testID="retry-catalog"
            onPress={() => {
              loading.set(true);
              void refresh();
            }}
            class={secondaryButton}
          >
            重试
          </Button>
        </If>
      </AppTopBar>
      <View testID="cheats-heading" class="shrink-0 flex flex-row items-center gap-3">
        <If when={game() && props.onPage}>
          <Button
            testID="cheats-back"
            accessibilityLabel="返回游戏库"
            onPress={() => props.onPage?.("library")}
            class={secondaryButton}
          >
            <Icon src={icons.arrowBack} class="h-[18px] w-[18px] tint-md-sys-color-on-surface" />
            <Text class="text-sm font-medium text-md-sys-color-on-surface">返回游戏库</Text>
          </Button>
        </If>
        <Text class="text-2xl font-semibold tracking-tight text-md-sys-color-on-surface">
          {game() ? label(game()!) + " · 金手指" : "金手指"}
        </Text>
      </View>
      <Scroll testID="cheats-scroll" class="flex-1 min-h-0" contentClass="flex flex-col gap-4">
        <If when={!catalog() && loading()}>
          <View testID="cheats-loading" role="status">
            <Text class="text-sm text-muted-foreground">正在读取金手指…</Text>
          </View>
        </If>
        <If when={!game() && !!catalog()}>
          <View class={columnClass}>
            <Text testID="cheats-coverage" class="text-sm text-foreground">
              {coverage()}
            </Text>
            <Text class="text-xs text-muted-foreground">
              含归档游戏和仅链接收藏。待整理指未关联或缺少作者、来源。
            </Text>
            <CeSettings api={api} />
            <AgentSettings api={api} />
          </View>
        </If>
        <If when={game()}>
          {(focused) => (
            <View
              testID="cheat-enable-bar"
              class={card().class}
              style={card().style}
              hoverStyle={card().hoverStyle}
              activeStyle={card().activeStyle}
              focusStyle={card().focusStyle}
              focusVisibleStyle={card().focusVisibleStyle}
              disabledStyle={card().disabledStyle}
            >
              <View class={rowClass}>
                <Checkbox
                  testID="cheat-enable-toggle"
                  checked={cheatEnableChecked()}
                  disabled={cheatEnableDisabled()}
                  onChange={(event) => void toggleCheatPreference(focused().id, event.checked)}
                  class="flex-row items-center gap-2 disabled:opacity-60"
                  indicatorClass="h-4 w-4 items-center justify-center rounded border border-md-sys-color-outline bg-md-sys-color-card-selected checked:border-md-sys-color-primary checked:bg-md-sys-color-primary"
                  indicator={
                    <If when={cheatEnableChecked()}>
                      <Text class="text-[10px] font-bold text-md-sys-color-on-primary">✓</Text>
                    </If>
                  }
                >
                  <Text class="text-sm font-medium text-foreground">启用金手指</Text>
                </Checkbox>
                <View testID="cheat-enable-status" role="status">
                  <Text class="text-xs text-muted-foreground">{cheatEnableStatus()}</Text>
                </View>
              </View>
            </View>
          )}
        </If>
        <View class={rowClass}>
          <Input
            testID="cheats-search"
            accessibilityLabel="搜索金手指"
            placeholder="搜索游戏、作者、功能、秘籍…"
            value={query()}
            onChange={(event) => query.set(event.value)}
            class={inputClass + " min-w-60 flex-1"}
          />
        </View>
        <If when={!game()}>
          <View class={rowClass} role="group" accessibilityLabel="筛选资源">
            {filters.map((name, index) => (
              <Button
                testID={"filter-" + index}
                selected={filter() === name}
                onPress={() => filter.set(name)}
                class={smallButton + (filter() === name ? " bg-accent" : "")}
              >
                {name}
              </Button>
            ))}
          </View>
        </If>
        <StatusLine testID="cheats-error" alert text={error()} />
        <StatusLine testID="cheats-notice" text={notice()} />
        <View class={rowClass}>
          <Button
            testID="open-import"
            disabled={runningGameId() === game()?.id}
            tooltip={
              runningGameId() === game()?.id
                ? "这款游戏的 Agent 正在运行，结束后即可导入"
                : undefined
            }
            selected={panel() === "import"}
            onPress={() => togglePanel("import")}
            class={smallButton + (panel() === "import" ? " bg-accent" : "")}
          >
            导入
          </Button>
          <Button
            testID="import-migration"
            disabled={busy()}
            onPress={() => void importMigration()}
            class={smallButton}
          >
            导入迁移包
          </Button>
          <Button
            testID="open-text"
            selected={panel() === "text"}
            onPress={() => togglePanel("text")}
            class={smallButton + (panel() === "text" ? " bg-accent" : "")}
          >
            新建文本秘籍
          </Button>
          <Button
            testID="open-prompts"
            selected={panel() === "prompts"}
            onPress={() => togglePanel("prompts")}
            class={smallButton + (panel() === "prompts" ? " bg-accent" : "")}
          >
            批量提示词
          </Button>
          <If when={game()}>
            <Button
              testID="open-run"
              selected={panel() === "run"}
              onPress={() => togglePanel("run")}
              class={smallButton + (panel() === "run" ? " bg-accent" : "")}
            >
              代跑
            </Button>
          </If>
        </View>
        <If when={panel() === "import" ? (catalog() ?? undefined) : undefined}>
          {(current) => (
            <Importer
              api={api}
              catalog={current()}
              game={game()}
              refresh={refresh}
              state={importer}
              initial={importSeed() ?? undefined}
              close={() => {
                importer.reset();
                importSeed.set(null);
                panel.set(null);
              }}
            />
          )}
        </If>
        <If when={panel() === "prompts"}>
          <Prompts
            api={api}
            game={game()}
            close={() => panel.set(null)}
            onRun={game() ? () => panel.set("run") : undefined}
          />
        </If>
        <If when={panel() === "run"}>
          <RunPanel
            api={api}
            game={game()}
            run={run}
            close={() => {
              run.reset();
              panel.set(null);
            }}
            onImport={(manifest) => {
              importer.reset();
              importSeed.set([manifest]);
              panel.set("import");
            }}
          />
        </If>
        <If when={panel() === "authors" ? (catalog() ?? undefined) : undefined}>
          {(current) => <Authors catalog={current()} save={save} />}
        </If>
        <If when={panel() === "trash" ? (catalog() ?? undefined) : undefined}>
          {(current) => <Trash catalog={current()} save={save} />}
        </If>
        <If when={panel() === "text"}>
          <TextCheatForm
            title={"新建文本秘籍" + (game() ? " · " + label(game()!) : "（未关联）")}
            initial={{ name: game() ? game()!.title + " 秘籍" : "", entries: [] }}
            cancel={() => panel.set(null)}
            save={(name, entries) => save({ kind: "new_text", game: game()?.id ?? null, name, entries })}
          />
        </If>
        <LinkForm game={game()} save={save} />
        <If when={!!game() && orphans().length > 0}>
          <Section
            title={"有 " + orphans().length + " 份未关联资源，可手动关联到此游戏"}
            testID="associate-orphans-toggle"
          >
            <View class={rowClass}>
              {orphans().map((item) => (
                <Button
                  testID={"associate-orphan-" + item.id}
                  onPress={() =>
                    void save({ kind: "associate", resource: item.id, game: game()!.id })
                  }
                  class={smallButton}
                >
                  {"关联 " + item.metadata.name + " · " + item.id.slice(0, 8)}
                </Button>
              ))}
            </View>
          </Section>
        </If>
        <If when={!groups().length && !!catalog()}>
          <View testID="cheats-empty" role="status">
            <Text class="text-sm text-muted-foreground">没有匹配的条目</Text>
          </View>
        </If>
        {groups().map((group) => (
          <View
            testID={"group-" + (group.game ? group.game.id : "orphans")}
            class={card().class}
            style={card().style}
            hoverStyle={card().hoverStyle}
            activeStyle={card().activeStyle}
            focusStyle={card().focusStyle}
            focusVisibleStyle={card().focusVisibleStyle}
            disabledStyle={card().disabledStyle}
          >
            <View class={rowClass}>
              <Text class="text-sm font-medium text-foreground">
                {(group.game ? label(group.game) : "未关联") +
                  " · " +
                  (group.items.length ? group.items.length + " 份资源" : "未收录")}
              </Text>
              <If when={!game() && group.game ? group.game : undefined}>
                {(listed) => (
                  <Button
                    testID={"manage-game-" + listed().id}
                    onPress={() => select(listed().id)}
                    class={smallButton}
                  >
                    管理
                  </Button>
                )}
              </If>
            </View>
            <If when={group.game && (group.game.conflicts?.length ?? 0) > 0}>
              <Pending
                conflicts={group.game?.conflicts ?? []}
                catalog={catalog()!}
                save={save}
              />
            </If>
            {group.items.map((item) => (
              <Resource
                api={api}
                item={item}
                game={group.game}
                catalog={catalog()!}
                save={save}
                transfer={transfer}
                busy={busy()}
              />
            ))}
          </View>
        ))}
      </Scroll>
      <View class="flex shrink-0 flex-row flex-wrap items-center gap-2">
        <If when={!game()}>
          <Button
            testID="refresh-cheats"
            onPress={() => void refreshChecks()}
            class={smallButton}
          >
            检查更新
          </Button>
        </If>
        <If when={game()}>
          {(listed) => (
            <Button
              testID="open-reference"
              onPress={() => {
                void Promise.resolve(props.onOpenReference?.(listed().id)).catch((failure) =>
                  error.set("无法打开金手指速查 · " + errorText(failure)),
                );
              }}
              class={smallButton}
            >
              速查
            </Button>
          )}
        </If>
        <Button
          testID="export-cheats"
          disabled={busy()}
          onPress={() =>
            void transfer(game() ? { kind: "game", game: game()!.id } : { kind: "library" })
          }
          class={smallButton}
        >
          {game() ? "导出此游戏的金手指" : "导出全库"}
        </Button>
        <If when={!game()}>
          <Button
            testID="open-authors"
            selected={panel() === "authors"}
            onPress={() => togglePanel("authors")}
            class={smallButton + (panel() === "authors" ? " bg-accent" : "")}
          >
            {"收藏作者（" + (catalog()?.authors?.length ?? 0) + "）"}
          </Button>
          <Button
            testID="open-trash"
            selected={panel() === "trash"}
            onPress={() => togglePanel("trash")}
            class={smallButton + (panel() === "trash" ? " bg-accent" : "")}
          >
            {"回收站（" + (catalog()?.trash?.length ?? 0) + "）"}
          </Button>
        </If>
      </View>
      <View class="shrink-0">
        <Text class="text-xs text-muted-foreground">
          在版本历史中设为默认并在本页勾选「启用金手指」后，启动游戏时会自动拉起默认金手指（仅本机生效）；也可在游戏详情的「...」菜单中选择「打开金手指（游戏运行中）」。启动前会先保留使用前恢复点。可在资源的「本机信任与运行设置」中确认信任、设置 Trainer 启动顺序并做运行前检查。文本秘籍只显示和复制，不会执行。兼容性只由本机确认的游戏构建决定：游戏更新后需重新验证，默认版本与历史保持不变。收藏作者只影响排序与提示词，不授信。删除的资源先进入回收站，到期或确认后才永久删除。导出会生成 README、可读清单与原件，可在其他电脑离线「导入迁移包」，不含本机信任。
        </Text>
      </View>
    </View>
  );
}
