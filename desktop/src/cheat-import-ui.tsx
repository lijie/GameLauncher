import { effect, signal, untracked, Text, View, type Signal } from "nsh";
import { Button, Checkbox, Input } from "nsh/base";
import { copyText } from "./cheat-clipboard";
import type { Catalog, CheatsApi, Entry, Preview, Revision, Source } from "./cheats-api";
import {
  applyBatch,
  copyable,
  fileUriToPath,
  formatCheatText,
  parseCheatText,
  suggestGames,
  type TextEntry,
} from "./cheat-import";
import { kinds, label } from "./cheat-library";
import {
  cardRecipe,
  Choice,
  columnClass,
  Field,
  multiInput,
  rowClass,
  Section,
  smallButton,
  StatusLine,
} from "./cheat-ui";
import { inputClass } from "./library-styles";

const blank = (): TextEntry => ({ category: "", name: "", content: "", usage: "" });

/** Text cheats are only shown and copied. Unedited entries keep their exact original text. */
export function TextEditor(props: { entries: TextEntry[]; onChange: (entries: TextEntry[]) => void }) {
  const batch = signal<string | null>(null);
  const card = () => cardRecipe();
  const category = signal<string | null>(null);
  // Indexes into `entries`; cleared on every structural change or filter change.
  const selected = signal<number[]>([]);
  const target = signal("");
  const notice = signal("");
  const replace = (next: TextEntry[]) => {
    selected.set([]);
    props.onChange(next);
  };
  const split = () => (props.entries.length === 1 ? parseCheatText(props.entries[0].content) : []);
  const categories = () => [...new Set(props.entries.map((e) => e.category))];
  const update = (i: number, change: Partial<TextEntry>) =>
    props.onChange(props.entries.map((e, j) => (j === i ? { ...e, ...change } : e)));
  const toggleSelected = (index: number, checked: boolean) => {
    const next = selected().filter((i) => i !== index);
    if (checked) next.push(index);
    next.sort((a, b) => a - b);
    selected.set(next);
  };

  if (batch() !== null) {
    return (
      <View testID="text-editor-batch" class={columnClass}>
        <Text class="text-xs text-muted-foreground">
          每行 [分类] 设定分类，## 名称 开始一条秘籍，用法： 之后为使用方式；以 \ 开头的行按原文保留。没有标记时每段文字成为一条。
        </Text>
        <Input
          testID="batch-text"
          accessibilityLabel="批量编辑秘籍"
          multiline
          value={batch() ?? ""}
          onChange={(event) => batch.set(event.value)}
          class={multiInput + " min-h-40"}
        />
        <View class={rowClass}>
          <Button
            testID="apply-batch"
            onPress={() => {
              replace(applyBatch(props.entries, parseCheatText(batch() ?? "")));
              batch.set(null);
            }}
            class={smallButton}
          >
            {"应用批量编辑（" + parseCheatText(batch() ?? "").length + " 条）"}
          </Button>
          <Button testID="cancel-batch" onPress={() => batch.set(null)} class={smallButton}>
            放弃批量编辑
          </Button>
        </View>
      </View>
    );
  }

  return (
    <View testID="text-editor" class={columnClass}>
      <View class={rowClass}>
        <Button
          testID="category-all"
          selected={category() === null}
          onPress={() => {
            selected.set([]);
            category.set(null);
          }}
          class={smallButton + (category() === null ? " bg-accent" : "")}
        >
          全部分类
        </Button>
        {categories().map((name, index) => (
          <Button
            testID={"category-" + index}
            selected={category() === name}
            onPress={() => {
              selected.set([]);
              category.set(name);
            }}
            class={smallButton + (category() === name ? " bg-accent" : "")}
          >
            {name || "未分类"}
          </Button>
        ))}
        <Button testID="batch-edit" onPress={() => batch.set(formatCheatText(props.entries))} class={smallButton}>
          批量编辑或粘贴
        </Button>
        <Button
          testID="add-entry"
          onPress={() => replace([...props.entries, { ...blank(), category: category() ?? "" }])}
          class={smallButton}
        >
          添加一条
        </Button>
        <If when={split().length > 1}>
          <Button
            testID="split-entries"
            onPress={() =>
              replace(
                split().map((e) => ({
                  ...e,
                  category: e.category || props.entries[0].category,
                  usage: e.usage || props.entries[0].usage,
                })),
              )
            }
            class={smallButton}
          >
            {"按分类标记或段落拆分为 " + split().length + " 条"}
          </Button>
        </If>
      </View>
      <If when={selected().length > 0}>
        <View class={rowClass}>
          <Input
            testID="bulk-category"
            accessibilityLabel="批量设置分类"
            placeholder="新分类"
            value={target()}
            onChange={(event) => target.set(event.value)}
            class={inputClass + " w-40"}
          />
          <Button
            testID="bulk-move"
            onPress={() =>
              replace(
                props.entries.map((e, i) => (selected().includes(i) ? { ...e, category: target().trim() } : e)),
              )
            }
            class={smallButton}
          >
            {"将选中的 " + selected().length + " 条移到此分类"}
          </Button>
          <Button
            testID="bulk-delete"
            onPress={() => replace(props.entries.filter((_, i) => !selected().includes(i)))}
            class={smallButton}
          >
            删除选中
          </Button>
        </View>
      </If>
      <StatusLine testID="text-editor-notice" text={notice()} />
      <If when={!props.entries.length}>
        <Text class="text-sm text-muted-foreground">还没有秘籍，可添加一条或批量粘贴。</Text>
      </If>
      {props.entries.map(
        (entry, i) =>
          (category() === null || entry.category === category()) && (
            <View
              testID={"entry-" + i}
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
                  testID={"entry-" + i + "-select"}
                  accessibilityLabel={"选择第 " + (i + 1) + " 条"}
                  checked={selected().includes(i)}
                  onChange={(event) => toggleSelected(i, event.checked)}
                />
                <Input
                  testID={"entry-" + i + "-category"}
                  accessibilityLabel="分类"
                  placeholder="分类"
                  value={entry.category}
                  onChange={(event) => update(i, { category: event.value })}
                  class={inputClass + " w-32"}
                />
                <Input
                  testID={"entry-" + i + "-name"}
                  accessibilityLabel="名称"
                  placeholder="名称"
                  value={entry.name}
                  onChange={(event) => update(i, { name: event.value })}
                  class={inputClass + " flex-1"}
                />
              </View>
              <Input
                testID={"entry-" + i + "-content"}
                accessibilityLabel="秘籍内容"
                placeholder="秘籍或控制台命令（只复制，不执行）"
                multiline
                value={entry.content}
                onChange={(event) => update(i, { content: event.value })}
                class={multiInput + " min-h-24"}
              />
              <Input
                testID={"entry-" + i + "-usage"}
                accessibilityLabel="使用方式"
                placeholder="使用方式"
                multiline
                value={entry.usage}
                onChange={(event) => update(i, { usage: event.value })}
                class={multiInput + " min-h-12"}
              />
              <View class={rowClass}>
                <Button
                  testID={"copy-entry-" + i}
                  disabled={!entry.content}
                  onPress={() => void copyText(copyable(entry, false), notice.set, "已复制，未执行任何内容")}
                  class={smallButton}
                >
                  复制秘籍
                </Button>
                <Button
                  testID={"copy-usage-" + i}
                  disabled={!entry.content}
                  onPress={() => void copyText(copyable(entry, true), notice.set, "已复制，未执行任何内容")}
                  class={smallButton}
                >
                  复制含使用方式
                </Button>
                <Button
                  testID={"delete-entry-" + i}
                  onPress={() => replace(props.entries.filter((_, j) => j !== i))}
                  class={smallButton}
                >
                  删除
                </Button>
              </View>
            </View>
          ),
      )}
    </View>
  );
}

/** Read-only text view with copy buttons, used in resource history. */
export function TextEntries(props: { entries: TextEntry[] }) {
  const notice = signal("");
  const card = () => cardRecipe();
  return (
    <View testID="text-entries" class={columnClass}>
      <StatusLine testID="text-entries-notice" text={notice()} />
      {props.entries.map((entry, i) => (
        <View
          testID={"text-entry-" + i}
          class={card().class}
          style={card().style}
          hoverStyle={card().hoverStyle}
          activeStyle={card().activeStyle}
          focusStyle={card().focusStyle}
          focusVisibleStyle={card().focusVisibleStyle}
          disabledStyle={card().disabledStyle}
        >
          <Text class="text-sm font-medium text-foreground">
            {[entry.category, entry.name].filter(Boolean).join(" · ") || "第 " + (i + 1) + " 条"}
          </Text>
          <Text class="text-sm text-foreground">{entry.content}</Text>
          <If when={!!entry.usage}>
            <Text class="text-xs text-muted-foreground">{"用法：" + entry.usage}</Text>
          </If>
          <View class={rowClass}>
            <Button
              testID={"read-copy-" + i}
              onPress={() => void copyText(copyable(entry, false), notice.set, "已复制，未执行任何内容")}
              class={smallButton}
            >
              复制秘籍
            </Button>
            <Button
              testID={"read-copy-usage-" + i}
              onPress={() => void copyText(copyable(entry, true), notice.set, "已复制，未执行任何内容")}
              class={smallButton}
            >
              复制含使用方式
            </Button>
          </View>
        </View>
      ))}
    </View>
  );
}

type TextKey = Exclude<keyof Revision, "tags" | "entries">;

const revisionFields: [TextKey, string][] = [
  ["name", "名称"],
  ["author", "作者"],
  ["author_url", "作者主页"],
  ["source_url", "来源链接"],
  ["release", "资源版本"],
  ["game_name", "适用游戏名称"],
  ["channel", "渠道"],
  ["game_version", "适用游戏版本"],
];

function RevisionForm(props: { revision: Revision; kind: string; onChange: (revision: Revision) => void }) {
  return (
    <View class="flex flex-row flex-wrap gap-3">
      {revisionFields.map(([key, title]) => (
        <View class="min-w-56 flex-1">
          <Field label={title}>
            <Input
              testID={"revision-" + key}
              accessibilityLabel={title}
              value={props.revision[key]}
              onChange={(event) => props.onChange({ ...props.revision, [key]: event.value })}
              class={inputClass}
            />
          </Field>
        </View>
      ))}
      <View class="min-w-56 flex-1">
        <Field label="标签（逗号分隔）">
          <Input
            testID="revision-tags"
            accessibilityLabel="标签（逗号分隔）"
            value={props.revision.tags.join(", ")}
            onChange={(event) =>
              props.onChange({
                ...props.revision,
                tags: event.value
                  .split(/[,，]/)
                  .map((t) => t.trim())
                  .filter(Boolean),
              })
            }
            class={inputClass}
          />
        </Field>
      </View>
      <View class="min-w-64 flex-1">
        <Field label="说明">
          <Input
            testID="revision-instructions"
            accessibilityLabel="说明"
            multiline
            value={props.revision.instructions}
            onChange={(event) => props.onChange({ ...props.revision, instructions: event.value })}
            class={multiInput + " min-h-12"}
          />
        </Field>
      </View>
      <View class="min-w-64 flex-1">
        <Field label="个人备注">
          <Input
            testID="revision-notes"
            accessibilityLabel="个人备注"
            multiline
            value={props.revision.notes}
            onChange={(event) => props.onChange({ ...props.revision, notes: event.value })}
            class={multiInput + " min-h-12"}
          />
        </Field>
      </View>
      <If when={props.kind === "text"}>
        <TextEditor
          entries={props.revision.entries}
          onChange={(entries) => props.onChange({ ...props.revision, entries })}
        />
      </If>
    </View>
  );
}

const sourceName = (source: Source) => source.url ?? source.path?.split(/[\\/]/).pop() ?? "";
const size = (bytes: number) =>
  bytes < 1024
    ? bytes + " B"
    : bytes < 1048576
      ? (bytes / 1024).toFixed(1) + " KiB"
      : (bytes / 1048576).toFixed(1) + " MiB";

function Ready(props: {
  api: CheatsApi;
  preview: Extract<Preview, { status: "ready" }>;
  source: Source;
  catalog: Catalog;
  game?: Entry;
  done: (message: string) => Promise<void>;
  cancel: () => void;
  changeEntry: () => void;
}) {
  const revision = signal<Revision>(props.preview.revision);
  const card = () => cardRecipe();
  const target = signal(String(props.preview.game ?? props.game?.id ?? ""));
  const resource = signal(props.preview.resource ?? "");
  const error = signal("");
  const busy = signal(false);
  const filesOpen = signal(props.preview.files.length <= 12);
  const readmeOpen = signal(false);

  const suggestions = () =>
    suggestGames(props.catalog.games, [revision().game_name, revision().name, sourceName(props.source)])
      .filter((g) => String(g.id) !== target())
      .slice(0, 3);
  const chosen = () => props.catalog.games.find((g) => String(g.id) === target());
  const appendable = () =>
    props.catalog.resources.filter(
      (r) => r.metadata.kind === props.preview.kind || r.metadata.kind === "link",
    );
  const appendTo = () => appendable().find((r) => r.id === resource());
  const conflict = () => {
    const current = appendTo();
    const game = chosen();
    return Boolean(current && game && current.entry_id !== null && current.entry_id !== game.entry_id);
  };

  async function submit() {
    busy.set(true);
    error.set("");
    try {
      await props.api.importCheat({
        source: props.source,
        fingerprint: props.preview.fingerprint,
        revision: revision(),
        game: target() ? Number(target()) : null,
        resource: resource() || null,
      });
      await props.done("已导入「" + revision().name + "」，未运行任何文件");
    } catch (reason) {
      error.set(String(reason));
    } finally {
      busy.set(false);
    }
  }

  return (
    <View
      testID="import-preview"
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
          {"预览 · " + kinds[props.preview.kind] + " · " + sourceName(props.source)}
        </Text>
        <Text class="text-xs text-muted-foreground" tooltip={props.preview.fingerprint}>
          {"内容指纹 " + props.preview.fingerprint.slice(-12)}
        </Text>
      </View>
      <If when={!!props.preview.entry}>
        <View class={rowClass}>
          <Text class="text-sm text-foreground">
            {"启动入口：" + props.preview.entry + "（仅记录，导入时不会运行）"}
          </Text>
          <If when={props.source.entry}>
            <Button testID="import-change-entry" onPress={props.changeEntry} class={smallButton}>
              更换入口
            </Button>
          </If>
        </View>
      </If>
      <If when={props.preview.files.length > 0}>
        <View class={columnClass}>
          <Button
            testID="import-files-toggle"
            selected={filesOpen()}
            onPress={() => filesOpen.set(!filesOpen())}
            class={smallButton}
          >
            {"文件树（" + props.preview.files.length + " 个文件）" + (filesOpen() ? " · 收起" : "")}
          </Button>
          <If when={filesOpen()}>
            <View testID="import-files" class="flex flex-col gap-1">
              {props.preview.files.map(([path, bytes]) => (
                <Text class="text-xs text-muted-foreground">
                  {(path === props.preview.entry ? "▶ " : "") + path + " " + size(bytes)}
                </Text>
              ))}
            </View>
          </If>
        </View>
      </If>
      <If when={!!props.preview.readme}>
        <View class={columnClass}>
          <Button
            testID="import-readme-toggle"
            selected={readmeOpen()}
            onPress={() => readmeOpen.set(!readmeOpen())}
            class={smallButton}
          >
            {"README" + (readmeOpen() ? " · 收起" : "")}
          </Button>
          <If when={readmeOpen()}>
            <Text testID="import-readme" class="text-xs text-foreground">{props.preview.readme ?? ""}</Text>
          </If>
        </View>
      </If>
      <If when={props.preview.features > 0}>
        <Text class="text-sm text-muted-foreground">
          {"清单含 " + props.preview.features + " 项功能说明，兼容性标为待验证。"}
        </Text>
      </If>
      <If when={props.preview.duplicates.length > 0}>
        <View
          testID="import-duplicates"
          class={card().class}
          style={card().style}
          hoverStyle={card().hoverStyle}
          activeStyle={card().activeStyle}
          focusStyle={card().focusStyle}
          focusVisibleStyle={card().focusVisibleStyle}
          disabledStyle={card().disabledStyle}
        >
          <Text class="text-sm font-medium text-foreground">发现可能重复的资源</Text>
          {props.preview.duplicates.map((d) => (
            <View class={columnClass}>
              <Text class="text-sm text-foreground">
                {"「" + d.name + "」：" +
                  (d.identical ? "内容完全相同" : d.shared_files ? "共享 " + d.shared_files + " 个相同文件" : "") +
                  (d.same_source ? (d.identical || d.shared_files ? "，" : "") + "来源链接相同" : "") +
                  "。相同文件只存储一份，作者和说明各自保留。"}
              </Text>
              <If when={appendable().some((r) => r.id === d.resource_id)}>
                <Button
                  testID={"append-duplicate-" + d.resource_id}
                  onPress={() => resource.set(d.resource_id)}
                  class={smallButton}
                >
                  追加为此资源的新版本
                </Button>
              </If>
            </View>
          ))}
        </View>
      </If>
      <View class={rowClass}>
        <Choice
          testID="import-game"
          accessibilityLabel="关联游戏"
          value={target()}
          items={[
            { value: "", title: "暂不关联游戏" },
            ...props.catalog.games.map((g) => ({ value: String(g.id), title: label(g) })),
          ]}
          onChange={(value) => target.set(value)}
        />
        {suggestions().map((g) => (
          <Button
            testID={"suggest-game-" + g.id}
            onPress={() => target.set(String(g.id))}
            class={smallButton}
          >
            {"可能匹配：" + label(g)}
          </Button>
        ))}
      </View>
      <Text class="text-xs text-muted-foreground">名称相近只作为建议，同名不同渠道请手动确认。</Text>
      <View class={rowClass}>
        <Choice
          testID="import-mode"
          accessibilityLabel="导入方式"
          value={resource()}
          items={[
            { value: "", title: "作为新资源导入" },
            ...appendable().map((r) => ({
              value: r.id,
              title: "追加到「" + r.metadata.name + "」· " + r.id.slice(0, 8),
            })),
          ]}
          onChange={(value) => resource.set(value)}
        />
      </View>
      <If when={conflict()}>
        <View testID="import-conflict" role="alert">
          <Text class="text-sm text-destructive">该资源已关联其他游戏，请改选游戏或作为新资源导入。</Text>
        </View>
      </If>
      <RevisionForm revision={revision()} kind={props.preview.kind} onChange={revision.set} />
      <StatusLine testID="import-error" alert text={error()} />
      <View class={rowClass}>
        <Button
          testID="confirm-import"
          disabled={busy() || conflict() || !revision().name.trim()}
          onPress={() => void submit()}
          class={smallButton}
        >
          {busy() ? "导入中…" : "确认导入"}
        </Button>
        <Button testID="cancel-import" disabled={busy()} onPress={props.cancel} class={smallButton}>
          取消（不改动资源库）
        </Button>
      </View>
    </View>
  );
}

/** The importer's state, owned by the page so a catalog refresh keeps the queue and preview. */
export interface ImporterState {
  queue: Signal<Source[]>;
  preview: Signal<Preview | null>;
  error: Signal<string>;
  status: Signal<string>;
  hover: Signal<boolean>;
  url: Signal<string>;
  entry: Signal<string>;
  token: { value: number };
  started: boolean;
  reset(): void;
}

export function createImporterState(): ImporterState {
  const queue = signal<Source[]>([]);
  const preview = signal<Preview | null>(null);
  const error = signal("");
  const status = signal("");
  const hover = signal(false);
  const url = signal("");
  const entry = signal("");
  const token = { value: 0 };
  const state: ImporterState = {
    queue,
    preview,
    error,
    status,
    hover,
    url,
    entry,
    token,
    started: false,
    reset() {
      token.value++;
      state.started = false;
      queue.set([]);
      preview.set(null);
      error.set("");
      status.set("");
      hover.set(false);
      url.set("");
      entry.set("");
    },
  };
  return state;
}

/** Drop or choose CT, EXE, ZIP, folders, TXT, manifest.json or .url shortcuts; paste links. */
export function Importer(props: {
  api: CheatsApi;
  catalog: Catalog;
  game?: Entry;
  refresh: () => Promise<void>;
  close: () => void;
  /** Importer state owned by the page. */
  state: ImporterState;
  /** Sources to preview at once, such as the package a launcher-run Agent just left. */
  initial?: string[];
}) {
  const queue = props.state.queue;
  const card = () => cardRecipe();
  const preview = props.state.preview;
  const error = props.state.error;
  const status = props.state.status;
  const hover = props.state.hover;
  const url = props.state.url;
  const entry = props.state.entry;
  const token = props.state.token;

  const current = () => queue()[0];
  const failed = () => (current() && error() ? current() : undefined);
  const choosing = () => {
    const shown = preview();
    const source = current();
    return shown?.status === "choose_entry" && source ? { shown, source } : undefined;
  };
  const ready = () => {
    const shown = preview();
    const source = current();
    return shown?.status === "ready" && source ? { shown, source } : undefined;
  };

  function load(source: Source) {
    preview.set(null);
    error.set("");
    entry.set("");
    const id = ++token.value;
    props.api.previewCheat(source).then(
      (result) => {
        if (id === token.value) preview.set(result);
      },
      (reason) => {
        if (id === token.value) error.set(String(reason));
      },
    );
  }

  function push(sources: Source[]) {
    if (!sources.length) return;
    const wasEmpty = queue().length === 0;
    queue.set([...queue(), ...sources]);
    if (wasEmpty) load(sources[0]);
  }

  const next = () => {
    const rest = queue().slice(1);
    queue.set(rest);
    const head = rest[0];
    if (head) load(head);
    else {
      preview.set(null);
      error.set("");
    }
  };

  const replace = (source: Source) => {
    queue.set([source, ...queue().slice(1)]);
    load(source);
  };

  const drop = (event: { uris: string[]; links: string[] }) => {
    hover.set(false);
    const sources: Source[] = [
      ...event.uris.map((uri) => ({ path: fileUriToPath(uri), url: null, entry: null })),
      ...event.links
        .filter((link) => /^https?:\/\//i.test(link))
        .map((link) => ({ path: null, url: link, entry: null })),
    ];
    push(sources);
  };

  async function choose(kind: "cheat_file" | "cheat_folder") {
    try {
      const path = await props.api.choosePath(kind);
      if (path) push([{ path, url: null, entry: null }]);
    } catch (reason) {
      error.set(String(reason));
    }
  }

  // Preview the first source after the first render; a catalog refresh re-invokes this
  // component, so only the first invocation starts the queue.
  effect(() => {
    if (props.state.started) return;
    props.state.started = true;
    if (props.initial?.length) queue.set(props.initial.map((path) => ({ path, url: null, entry: null })));
    queueMicrotask(() => {
      void untracked(() => {
        const head = queue()[0];
        if (head) load(head);
      });
    });
  });

  return (
    <View
      testID="import-panel"
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <View class={rowClass}>
        <Text testID="import-heading" class="text-sm font-medium text-foreground">
          {"导入金手指" + (props.game ? " · " + label(props.game) : "")}
        </Text>
        <Button testID="import-close" onPress={props.close} class={smallButton}>
          关闭导入
        </Button>
      </View>
      <View
        testID="import-drop"
        class={card().class + (hover() ? " border-primary" : "")}
        style={card().style}
        hoverStyle={card().hoverStyle}
        activeStyle={card().activeStyle}
        focusStyle={card().focusStyle}
        focusVisibleStyle={card().focusVisibleStyle}
        disabledStyle={card().disabledStyle}
        onFileDragEnter={() => hover.set(true)}
        onFileDragLeave={() => hover.set(false)}
        onFileDrop={(event) => drop(event)}
      >
        <Text class="text-sm text-muted-foreground">
          将 CT、EXE、ZIP、目录、TXT、manifest.json 或网址快捷方式（.url）拖到此窗口，可一次拖入多项。预览只读取内容，不会运行或打开任何文件。
        </Text>
        <View class={rowClass}>
          <Button testID="import-choose-file" onPress={() => void choose("cheat_file")} class={smallButton}>
            选择文件…
          </Button>
          <Button testID="import-choose-folder" onPress={() => void choose("cheat_folder")} class={smallButton}>
            选择目录…
          </Button>
          <Input
            testID="import-url"
            accessibilityLabel="粘贴来源链接"
            placeholder="或粘贴链接 https://…"
            value={url()}
            onChange={(event) => url.set(event.value)}
            class={inputClass + " min-w-60 flex-1"}
          />
          <Button
            testID="import-preview-url"
            disabled={!url().trim()}
            onPress={() => {
              push([{ path: null, url: url().trim(), entry: null }]);
              url.set("");
            }}
            class={smallButton}
          >
            预览链接
          </Button>
        </View>
        <Text class="text-xs text-muted-foreground">
          浏览器中的链接无法直接拖入，请先拖到桌面生成 .url 文件或复制粘贴。
        </Text>
      </View>
      <StatusLine testID="import-status" text={status()} />
      <If when={queue().length > 1}>
        <Text class="text-sm text-muted-foreground">
          {"待预览 " + (queue().length - 1) + " 项：" + queue().slice(1).map(sourceName).join("、")}
        </Text>
      </If>
      <If when={!current() || (!preview() && !error())}>
        <View />
      </If>
      <If when={!!current() && !preview() && !error()}>
        <View testID="import-loading" role="status">
          <Text class="text-sm text-muted-foreground">{"正在读取 " + sourceName(current()!) + "…"}</Text>
        </View>
      </If>
      <If when={failed()}>
        {(source) => (
          <View
            testID="import-error"
            class={card().class}
            style={card().style}
            hoverStyle={card().hoverStyle}
            activeStyle={card().activeStyle}
            focusStyle={card().focusStyle}
            focusVisibleStyle={card().focusVisibleStyle}
            disabledStyle={card().disabledStyle}
          >
            <View role="alert">
              <Text class="text-sm text-destructive">
                {"无法导入 " + sourceName(source()) + "：" + error()}
              </Text>
            </View>
            <View class={rowClass}>
              <Button testID="import-skip" onPress={next} class={smallButton}>
                跳过
              </Button>
            </View>
          </View>
        )}
      </If>
      <If when={choosing()}>
        {(choice) => (
          <View
            testID="import-choose-entry"
            class={card().class}
            style={card().style}
            hoverStyle={card().hoverStyle}
            activeStyle={card().activeStyle}
            focusStyle={card().focusStyle}
            focusVisibleStyle={card().focusVisibleStyle}
            disabledStyle={card().disabledStyle}
          >
            <Text class="text-sm font-medium text-foreground">
              {sourceName(choice().source) + " 有 " + choice().shown.candidates.length + " 个可能的入口，请选择一个"}
            </Text>
            {choice().shown.candidates.map((candidate, index) => (
              <Button
                testID={"entry-candidate-" + index}
                selected={entry() === candidate}
                onPress={() => entry.set(candidate)}
                class={smallButton + (entry() === candidate ? " bg-accent" : "")}
              >
                {candidate}
              </Button>
            ))}
            <Section
              title={"全部文件（" + choice().shown.files.length + "）"}
              testID="import-all-files-toggle"
              stateKey="import-all-files"
            >
              <View class="flex flex-col gap-1">
                {choice().shown.files.map((file) => (
                  <Text class="text-xs text-muted-foreground">{file}</Text>
                ))}
              </View>
            </Section>
            <View class={rowClass}>
              <Button
                testID="use-entry"
                disabled={!entry()}
                onPress={() => replace({ ...choice().source, entry: entry() })}
                class={smallButton}
              >
                使用此入口预览
              </Button>
              <Button testID="cancel-entry" onPress={next} class={smallButton}>
                取消（不改动资源库）
              </Button>
            </View>
          </View>
        )}
      </If>
      <If when={ready()}>
        {(readyState) => (
          <Ready
            api={props.api}
            preview={readyState().shown as Extract<Preview, { status: "ready" }>}
            source={readyState().source}
            catalog={props.catalog}
            game={props.game}
            changeEntry={() => replace({ ...readyState().source, entry: null })}
            cancel={() => {
              status.set("已取消 " + sourceName(readyState().source));
              next();
            }}
            done={async (message) => {
              status.set(message);
              await props.refresh();
              next();
            }}
          />
        )}
      </If>
    </View>
  );
}

/** Creates a new text resource, or saves edits to a text version as a personal version. */
export function TextCheatForm(props: {
  initial: { name: string; entries: TextEntry[] };
  title: string;
  save: (name: string, entries: TextEntry[]) => Promise<boolean>;
  cancel: () => void;
  renameable?: boolean;
}) {
  const name = signal(props.initial.name);
  const entries = signal<TextEntry[]>(props.initial.entries.length ? props.initial.entries : [blank()]);
  const busy = signal(false);
  const renameable = () => props.renameable ?? true;
  const card = () => cardRecipe();
  return (
    <View
      testID="text-cheat-form"
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <Text class="text-sm font-medium text-foreground">{props.title}</Text>
      <Input
        testID="text-cheat-name"
        accessibilityLabel="资源名称"
        placeholder="资源名称"
        value={name()}
        disabled={!renameable()}
        onChange={(event) => name.set(event.value)}
        class={inputClass}
      />
      <If when={!renameable()}>
        <Text class="text-xs text-muted-foreground">保存后另存为个人版本，原版本保持不变。</Text>
      </If>
      <TextEditor entries={entries()} onChange={(next) => entries.set(next)} />
      <View class={rowClass}>
        <Button
          testID="save-text-cheat"
          disabled={busy() || !name().trim() || !entries().some((e) => e.content.trim())}
          onPress={() => {
            busy.set(true);
            void props.save(name(), entries()).then((saved) => {
              if (!saved) busy.set(false);
            });
          }}
          class={smallButton}
        >
          保存
        </Button>
        <Button testID="cancel-text-cheat" disabled={busy()} onPress={props.cancel} class={smallButton}>
          取消
        </Button>
      </View>
    </View>
  );
}
