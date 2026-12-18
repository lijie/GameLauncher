import { effect, signal, untracked, Scroll, Text, View } from "nsh";
import { Button, Checkbox, Select, Slider } from "nsh/base";
import { Window } from "nsh/desktop";
import type { TextEntry } from "./cheat-import";
import { Choice, smallButton } from "./cheat-ui";
import { copyText } from "./cheat-clipboard";
import { errorText } from "./launch";
import type { ReferenceController } from "./reference-controller";
import {
  collisions,
  defaultShortcut,
  keyOptions,
  latestOnly,
  shortcutLabel,
  type GameChoice,
  type Sheet,
  type SheetResource,
  type Shortcut,
} from "./reference";

const kinds = { ct: "CT", text: "文本秘籍", trainer: "Trainer", link: "仅链接" };
const sourceStates: Partial<Record<SheetResource["source_status"], string>> = {
  login_required: "来源需要登录",
  unreachable: "来源暂不可达",
  dead: "来源已失效",
};

const headerButton =
  "h-8 shrink-0 flex-row items-center justify-center gap-1 rounded-full border border-md-sys-color-outline-variant px-3 text-xs font-medium text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12 disabled:opacity-50";

function resourceMeta(item: SheetResource): string {
  const version = item.version;
  const parts = [kinds[item.kind]];
  if (version) parts.push(version.release || "未标版本");
  if (version?.game_version) parts.push("适用 " + version.game_version);
  if (item.author) parts.push("作者 " + item.author);
  if (item.source_url) parts.push("出处 " + item.source_url);
  const source = sourceStates[item.source_status];
  if (source) parts.push(source);
  return parts.join(" · ");
}

function Entry(props: {
  entry: TextEntry;
  testID: string;
  notify: (message: string) => void;
}) {
  const title = () => props.entry.name || "未命名";
  return (
    <View testID={props.testID} class="flex flex-col gap-1 rounded-2xl border border-md-sys-color-outline-variant p-2.5">
      <View class="flex flex-row flex-wrap items-center gap-1">
        <Text class="text-xs font-semibold text-foreground">{title()}</Text>
        <If when={props.entry.category !== ""}>
          <Text class="text-xs text-muted-foreground">{props.entry.category}</Text>
        </If>
        <View class="flex-1" />
        <Button
          testID={props.testID + "-copy"}
          accessibilityLabel={"复制秘籍 " + props.entry.name}
          onPress={() => void copyText(props.entry.content, props.notify, "已复制")}
          class={smallButton}
        >
          复制
        </Button>
      </View>
      <Text class="font-mono text-xs text-foreground">{props.entry.content}</Text>
      <If when={props.entry.usage !== ""}>
        <Text class="text-xs text-muted-foreground">{"使用方式：" + props.entry.usage}</Text>
      </If>
    </View>
  );
}

function Resource(props: { item: SheetResource; shortcut: Shortcut | null; notify: (message: string) => void }) {
  const version = () => props.item.version;
  const clashing = () => new Set(collisions(props.shortcut, version()?.features ?? []));
  return (
    <View
      testID={"reference-resource-" + props.item.id}
      accessibilityLabel={props.item.name}
      class="flex flex-col gap-1"
    >
      <View class="flex flex-row items-baseline gap-1">
        <Text class="text-sm font-semibold text-foreground">{props.item.name}</Text>
        <If when={props.item.default}>
          <Text class="text-xs text-muted-foreground">· 默认</Text>
        </If>
      </View>
      <Text testID={"reference-meta-" + props.item.id} class="text-xs text-muted-foreground">
        {resourceMeta(props.item)}
      </Text>
      <If when={props.item.notes !== ""}>
        <Text class="text-xs text-muted-foreground">{"备注：" + props.item.notes}</Text>
      </If>
      <If when={!version()}>
        <Text class="text-xs text-muted-foreground">暂无版本，只收藏了链接。</Text>
      </If>
      <If when={version()}>
        {(shown) => (
          <View class="flex flex-col gap-1">
            <If when={shown().instructions !== ""}>
              <Text class="text-xs text-foreground">{shown().instructions}</Text>
            </If>
            <If when={shown().features.length > 0}>
              <View class="flex flex-col">
                <View class="flex flex-row items-start gap-1 border-b border-md-sys-color-outline-variant py-1">
                  <Text class="flex-1 text-xs font-semibold text-muted-foreground">功能</Text>
                  <Text class="w-24 text-xs font-semibold text-muted-foreground">快捷键</Text>
                  <Text class="flex-1 text-xs font-semibold text-muted-foreground">备注与出处</Text>
                </View>
                {shown().features.map((feature, index) => (
                  <View
                    testID={"reference-feature-" + props.item.id + "-" + index}
                    class="flex flex-row items-start gap-1 border-b border-md-sys-color-outline-variant py-1"
                  >
                    <View class="flex-1">
                      <Text class="text-xs text-foreground">{feature.zh || feature.original}</Text>
                      <If when={!!feature.zh && !!feature.original && feature.zh !== feature.original}>
                        <Text class="text-xs text-muted-foreground">{feature.original}</Text>
                      </If>
                    </View>
                    <View class="w-24">
                      <If when={feature.hotkey !== ""}>
                        <View
                          testID={"reference-hotkey-" + props.item.id + "-" + index}
                          accessibilityLabel={
                            clashing().has(feature)
                              ? feature.hotkey + "（与速查窗口切换键相同）"
                              : feature.hotkey
                          }
                          class={
                            "self-start rounded border px-1 " +
                            (clashing().has(feature) ? "border-destructive" : "border-md-sys-color-outline-variant")
                          }
                        >
                          <Text
                            class={
                              "font-mono text-xs " +
                              (clashing().has(feature) ? "text-destructive" : "text-foreground")
                            }
                          >
                            {feature.hotkey}
                          </Text>
                        </View>
                      </If>
                    </View>
                    <View class="flex-1">
                      <If when={feature.note !== ""}>
                        <Text class="text-xs text-foreground">{feature.note}</Text>
                      </If>
                      <If when={feature.source !== ""}>
                        <Text class="text-xs text-muted-foreground">{"出处：" + feature.source}</Text>
                      </If>
                    </View>
                  </View>
                ))}
              </View>
            </If>
            {shown().entries.map((entry, index) => (
              <Entry
                testID={"reference-entry-" + props.item.id + "-" + index}
                entry={entry}
                notify={props.notify}
              />
            ))}
          </View>
        )}
      </If>
    </View>
  );
}

function Settings(props: {
  controller: ReferenceController;
  onPreview: (opacity: number | null) => void;
  onClose: () => void;
}) {
  const initial = props.controller.layout();
  const opacity = signal(initial.opacity);
  const enabled = signal(initial.shortcut !== null);
  const shortcut = signal<Shortcut>(initial.shortcut ?? { ...defaultShortcut });
  const error = signal("");
  const busy = signal(false);

  async function save() {
    busy.set(true);
    error.set("");
    try {
      await props.controller.configure(
        opacity(),
        props.controller.layout().on_top,
        enabled() ? shortcut() : null,
      );
      props.onClose();
    } catch (failure) {
      error.set(errorText(failure));
    } finally {
      busy.set(false);
    }
  }

  const modifier = (key: "ctrl" | "alt" | "shift", label: string) => (
    <Checkbox
      testID={"shortcut-" + key}
      checked={shortcut()[key]}
      disabled={!enabled()}
      onChange={(event) => shortcut.update((current) => ({ ...current, [key]: event.checked }))}
      class="flex-row items-center gap-1"
    >
      <Text class="text-xs text-foreground">{label}</Text>
    </Checkbox>
  );

  return (
    <View
      testID="reference-settings-panel"
      accessibilityLabel="速查窗口设置"
      class="flex flex-col gap-2 border-t border-md-sys-color-outline-variant px-3 py-2"
    >
      <View class="flex flex-row items-center gap-2">
        <Text class="text-xs text-foreground">透明度</Text>
        <View class="flex-1">
          <Slider
            testID="reference-opacity"
            accessibilityLabel="透明度"
            class="h-6 w-40"
            trackClass="h-1.5 justify-center rounded-full bg-muted"
            indicatorClass="rounded-full bg-primary"
            thumbClass="h-4 w-4 rounded-full border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low"
            min={30}
            max={100}
            value={Math.round(opacity() * 100)}
            onChange={(event) => {
              if (typeof event.value !== "number") return;
              const next = event.value / 100;
              opacity.set(next);
              props.onPreview(next);
            }}
          />
        </View>
        <View testID="reference-opacity-value" class="w-10">
          <Text class="text-right text-xs text-foreground">
            {Math.round(opacity() * 100) + "%"}
          </Text>
        </View>
      </View>
      <View class="flex flex-row flex-wrap items-center gap-2">
        <Checkbox
          testID="shortcut-enabled"
          checked={enabled()}
          onChange={(event) => enabled.set(event.checked)}
          class="flex-row items-center gap-1"
        >
          <Text class="text-xs text-foreground">全局切换键</Text>
        </Checkbox>
        {modifier("ctrl", "Ctrl")}
        {modifier("alt", "Alt")}
        {modifier("shift", "Shift")}
        <Choice
          testID="shortcut-key"
          accessibilityLabel="按键"
          value={String(shortcut().key)}
          disabled={!enabled()}
          items={keyOptions.map(([code, name]) => ({ value: String(code), title: name }))}
          onChange={(value) =>
            shortcut.update((current) => ({ ...current, key: Number(value) }))
          }
        />
      </View>
      <Text class="text-xs text-muted-foreground">
        切换键在全系统生效，游戏收不到这次按键。可选功能键，或 Ctrl/Alt 搭配字母或数字。
      </Text>
      <If when={error() !== ""}>
        <View testID="settings-error" role="alert">
          <Text class="text-xs text-destructive">{error()}</Text>
        </View>
      </If>
      <View class="flex flex-row justify-end gap-2">
        <Button testID="settings-cancel" onPress={props.onClose} class={smallButton}>
          取消
        </Button>
        <Button testID="settings-save" disabled={busy()} onPress={() => void save()} class={smallButton}>
          保存
        </Button>
      </View>
    </View>
  );
}

/** The reference window's content: what the followed game's cheats say, and its look settings. */
export function ReferenceWindow(props: { controller: ReferenceController }) {
  const controller = props.controller;
  const games = signal<GameChoice[]>([]);
  const sheet = signal<Sheet | null>(null);
  const error = signal("");
  const notice = signal("");
  const settings = signal(false);
  /** The opacity the settings panel previews while sliding; `null` shows the saved layout's. */
  const preview = signal<number | null>(null);

  const loadSheet = latestOnly<Sheet>(
    (next) => {
      sheet.set(next);
      error.set("");
    },
    (failure) => {
      sheet.set(null);
      error.set("无法读取金手指 · " + errorText(failure));
    },
  );

  // Clear the previous game's content at once, then show only the answer for the newest choice.
  effect(() => {
    const api = controller.api;
    const id = controller.game();
    queueMicrotask(() => {
      if (controller.game() !== id) return;
      untracked(() => {
        sheet.set(null);
        error.set("");
      });
      if (id === null) return;
      void loadSheet(api.sheet(id));
    });
  });

  // Refresh the games to switch to when the followed game changes (a launch may add one).
  effect(() => {
    const api = controller.api;
    controller.game();
    queueMicrotask(() => {
      void untracked(() => {
        api.games().then(
          (list) => games.set(list),
          () => {},
        );
      });
    });
  });

  effect(() => {
    if (!notice()) return;
    let live = true;
    const timer = setTimeout(() => {
      if (live) notice.set("");
    }, 1800);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  /** A game picked here is remembered, so the toggle key and a restart reopen it. */
  function pick(id: number | null) {
    void controller.choose(id).catch((failure) => error.set(errorText(failure)));
  }

  async function pin() {
    const current = controller.layout();
    try {
      await controller.configure(current.opacity, !current.on_top, current.shortcut);
    } catch (failure) {
      error.set(errorText(failure));
    }
  }

  const choices = () => {
    const id = controller.game();
    const current = sheet();
    const list = games();
    return id !== null && !list.some((game) => game.id === id) && current
      ? [{ id: current.game, title: current.title }, ...list]
      : list;
  };
  const clashes = () => {
    const current = sheet();
    const shortcut = controller.layout().shortcut;
    return current && shortcut
      ? collisions(shortcut, current.resources.flatMap((item) => item.version?.features ?? []))
      : [];
  };
  const gameItems = () => [
    { value: "", title: "选择游戏" },
    ...choices().map((choice) => ({ value: String(choice.id), title: choice.title })),
  ];
  const gameValue = () => (controller.game() === null ? "" : String(controller.game()));
  const notify = (message: string) => notice.set(message);

  return (
    <View
      testID="reference-window"
      style={{ opacity: preview() ?? controller.layout().opacity }}
      class="flex flex-1 flex-col overflow-hidden rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel text-foreground"
    >
      <View
        testID="reference-header"
        desktop={{ windowDrag: true }}
        class="flex flex-row items-center gap-1.5 border-b border-md-sys-color-outline-variant px-3 py-1.5"
      >
        <Text class="shrink-0 px-1 text-sm font-semibold text-foreground">速查</Text>
        <Select
          accessibilityLabel="切换游戏"
          items={gameItems()}
          value={gameValue()}
          popupClass="rounded-2xl border border-md-sys-color-outline-variant bg-popover p-1.5 shadow-lg"
          itemClass="h-9 min-w-44 flex-row items-center rounded-full px-3 text-sm text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 focus:bg-md-sys-color-on-surface/8 selected:bg-md-sys-color-secondary-container"
          onChange={(event) => {
            const value = event.value ?? "";
            pick(value === "" ? null : Number(value));
          }}
          trigger={
            <Button
              testID="reference-game"
              accessibilityLabel="切换游戏"
              class={headerButton + " min-w-0 flex-1 justify-between gap-1"}
            >
              <Text class="text-xs text-foreground">
                {gameItems().find((item) => item.value === gameValue())?.title ?? "选择游戏"}
              </Text>
              <Text class="text-xs text-muted-foreground">▾</Text>
            </Button>
          }
        />
        <Button
          testID="reference-pin"
          selected={controller.layout().on_top}
          accessibilityLabel="保持在其他窗口上方"
          onPress={() => void pin()}
          class={headerButton}
        >
          置顶
        </Button>
        <Button
          testID="reference-settings"
          selected={settings()}
          expanded={settings()}
          onPress={() => settings.set(!settings())}
          class={headerButton}
        >
          设置
        </Button>
        <Button
          testID="reference-hide"
          accessibilityLabel="隐藏速查窗口"
          onPress={() => controller.hide()}
          class={headerButton}
        >
          ×
        </Button>
      </View>
      <Scroll testID="reference-body" class="flex-1 min-h-0" contentClass="flex flex-col gap-2 p-3">
        <If when={controller.fullscreen()}>
          <View
            testID="reference-fullscreen"
            role="alert"
            class="rounded border border-destructive p-2"
          >
            <Text class="text-xs text-destructive">
              当前游戏以独占全屏运行，速查窗口无法显示在游戏画面上方。请在游戏设置中改用窗口化或无边框窗口模式，或按 Alt+Tab 切换查看。
            </Text>
          </View>
        </If>
        <If when={(controller.toggleKeyError() ?? "") !== ""}>
          <View testID="reference-toggle-key-error" role="alert">
            <Text class="text-xs text-destructive">
              {"切换键未生效：" + controller.toggleKeyError() + "。请在「设置」中换一个。"}
            </Text>
          </View>
        </If>
        <If when={clashes().length > 0}>
          <View testID="reference-clashes">
            <Text class="text-xs text-destructive">
              {"切换键 " +
                shortcutLabel(controller.layout().shortcut) +
                " 与 " +
                clashes().length +
                " 项金手指快捷键相同，按下时只会切换速查窗口，游戏收不到这次按键。"}
            </Text>
          </View>
        </If>
        <If when={notice() !== ""}>
          <View testID="reference-notice" role="status">
            <Text class="text-xs text-muted-foreground">{notice()}</Text>
          </View>
        </If>
        <If when={error() !== ""}>
          <View testID="reference-error" role="alert">
            <Text class="text-xs text-destructive">{error()}</Text>
          </View>
        </If>
        <If when={controller.game() === null && error() === ""}>
          <View testID="reference-empty">
            <Text class="text-sm text-muted-foreground">选择一款游戏查看它的金手指。</Text>
          </View>
        </If>
        <If when={controller.game() !== null && sheet() === null && error() === ""}>
          <View testID="reference-loading">
            <Text class="text-sm text-muted-foreground">读取中…</Text>
          </View>
        </If>
        <If when={sheet() !== null && sheet()!.resources.length === 0}>
          <View testID="reference-no-resources">
            <Text class="text-sm text-muted-foreground">
              这款游戏还没有关联金手指。可在启动器的「金手指」页添加。
            </Text>
          </View>
        </If>
        <If when={sheet()}>
          {(current) => (
            <View testID="reference-resources" class="flex flex-col gap-3">
              {current().resources.map((item) => (
                <Resource item={item} shortcut={controller.layout().shortcut} notify={notify} />
              ))}
            </View>
          )}
        </If>
      </Scroll>
      <If when={settings()}>
        <Settings
          controller={controller}
          onPreview={preview.set}
          onClose={() => {
            preview.set(null);
            settings.set(false);
          }}
        />
      </If>
      <View testID="reference-footer" class="border-t border-md-sys-color-outline-variant px-3 py-1">
        <Text class="text-xs text-muted-foreground">
          {"普通置顶窗口，不注入游戏。切换键 " + shortcutLabel(controller.layout().shortcut)}
        </Text>
      </View>
    </View>
  );
}

/**
 * The reference window itself: an ordinary floating window of the app's own, shown over the game
 * without taking focus when the global toggle opens it. Closing it hides it.
 */
export function ReferenceScene(props: { controller: ReferenceController }) {
  const controller = props.controller;
  return (
    <Window
      id="reference"
      title="金手指速查"
      defaultSize={{ width: 420, height: 640 }}
      minSize={{ width: 260, height: 160 }}
      titleBar={{ style: "hidden", controls: "app" }}
      level={controller.layout().on_top ? "floating" : "normal"}
      transparent
      restoreBounds
      minimizable={false}
      maximizable={false}
      closeOnPress={false}
      open={controller.open()}
      activate={controller.activate()}
      onClosePress={() => controller.hide()}
      onOpenChange={(event) => {
        if (!event.open) controller.hide();
      }}
    >
      <ReferenceWindow controller={controller} />
    </Window>
  );
}
