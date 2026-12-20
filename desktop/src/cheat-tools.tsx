import { effect, signal, untracked, Text, View } from "nsh";
import { Button, Input } from "nsh/base";
import type { CheatEngine, CheatsApi, TrustReview } from "./cheats-api";
import type { Item, Timing, Version } from "./cheat-library";
import {
  cardRecipe,
  Choice,
  columnClass,
  multiInput,
  rowClass,
  sectionOpen,
  smallButton,
  StatusLine,
  toggleSection,
} from "./cheat-ui";
import { inputClass, secondaryButton } from "./library-styles";

// Trust reviews and tool-check results outlive catalog refreshes: nsh re-invokes
// components when their inputs change, so these live outside the component.
const toolReviews = signal<Record<string, TrustReview>>({});
const toolStatuses = signal<Record<string, string>>({});

/** How the player reads a Trainer's launch timing. */
export function timingLabel(timing: Timing) {
  switch (timing.mode) {
    case "before_game":
      return "游戏启动前打开";
    case "after_game":
      return "游戏启动后打开";
    case "delay":
      return `游戏启动 ${timing.seconds} 秒后打开`;
    case "manual":
      return "仅手动打开";
  }
}

const engineStates: Record<CheatEngine["state"], string> = {
  not_found: "未找到，可安装后重新检测或手动选择",
  detected: "已自动发现",
  chosen: "使用本机手动选择的路径",
  stale: "手动选择的路径已失效，请重新选择或改用自动发现",
};

/** Global CE settings. The path is stored on this device only. */
export function CeSettings(props: { api: CheatsApi }) {
  const ce = signal<CheatEngine | undefined>(undefined);
  const error = signal("");
  const busy = signal(false);
  const open = () => sectionOpen("ce-settings");
  const card = () => cardRecipe();

  async function run(task: () => Promise<CheatEngine | null>) {
    busy.set(true);
    error.set("");
    try {
      const result = await task();
      if (result) ce.set(result);
    } catch (reason) {
      error.set(String(reason));
    } finally {
      busy.set(false);
    }
  }
  const detect = () => run(() => props.api.cheatEngineStatus());
  effect(() => {
    queueMicrotask(() => {
      void untracked(() => detect());
    });
  });
  async function choose() {
    const path = await props.api.choosePath("cheat_engine");
    if (path) return props.api.chooseCheatEngine(path);
    return null;
  }
  const summary = () => {
    const current = ce();
    return "Cheat Engine 设置（本机）" + (current ? " · " + engineStates[current.state].split("，")[0] : "");
  };

  return (
    <View
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <Button
        testID="ce-toggle"
        selected={open()}
        onPress={() => toggleSection("ce-settings")}
        class="h-10 flex-row items-center justify-between rounded-full px-3 hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
      >
        <Text class="text-sm font-medium text-foreground">{summary()}</Text>
        <Text class="text-xs text-muted-foreground">{open() ? "收起" : "展开"}</Text>
      </Button>
      <If when={open()}>
        <View class={columnClass}>
          <If when={ce()}>
            {(current) => (
              <View class={columnClass}>
                <View testID="ce-status" role="status">
                  <Text class="text-sm text-foreground">{engineStates[current().state]}</Text>
                </View>
                <If when={current().configured}>
                  <Text class="text-sm text-muted-foreground">{"本机选择：" + current().configured}</Text>
                </If>
                <If when={current().engine}>
                  <Text class="text-sm text-muted-foreground">
                    {"打开表格的程序：" + current().engine + " · 版本 " + (current().engine_version ?? "未知")}
                  </Text>
                </If>
                <If when={current().entry && current().entry !== current().engine}>
                  <Text class="text-sm text-muted-foreground">
                    {"关联入口：" + current().entry + " · 版本 " + (current().entry_version ?? "未知") +
                      "（入口会转交给引擎后退出，版本可能与引擎不同）"}
                  </Text>
                </If>
              </View>
            )}
          </If>
          <StatusLine testID="ce-error" text={error()} alert />
          <View class={rowClass}>
            <Button testID="ce-detect" disabled={busy()} onPress={detect} class={smallButton}>
              重新检测
            </Button>
            <Button testID="ce-choose" disabled={busy()} onPress={() => void run(choose)} class={smallButton}>
              手动选择…
            </Button>
            <If when={ce()?.configured}>
              <Button
                testID="ce-auto"
                disabled={busy()}
                onPress={() => void run(() => props.api.chooseCheatEngine(null))}
                class={smallButton}
              >
                改用自动发现
              </Button>
            </If>
            <Button
              testID="ce-site"
              disabled={busy()}
              onPress={() =>
                void run(async () => {
                  await props.api.openCheatEngineSite();
                  return null;
                })
              }
              class={smallButton}
            >
              打开官网
            </Button>
          </View>
          <Text class="text-xs text-muted-foreground">
            启动器不捆绑 CE，不会提权或更改安全设置。发现 CE 不代表信任任何表格，CE 的脚本提示和 Windows 授权提示都会保留。
          </Text>
        </View>
      </If>
    </View>
  );
}

function buildTiming(mode: Timing["mode"], seconds: number): Timing {
  switch (mode) {
    case "before_game":
      return { mode: "before_game" };
    case "after_game":
      return { mode: "after_game" };
    case "delay":
      return { mode: "delay", seconds };
    case "manual":
      return { mode: "manual" };
  }
}

const timingModes: { value: Timing["mode"]; title: string }[] = [
  { value: "after_game", title: "游戏启动后打开（默认）" },
  { value: "before_game", title: "游戏启动前打开" },
  { value: "delay", title: "游戏启动后延迟" },
  { value: "manual", title: "仅手动打开" },
];

function TimingForm(props: { item: Item; save: (timing: Timing) => Promise<boolean> }) {
  const mode = signal<Timing["mode"]>("after_game");
  const seconds = signal(10);
  // Reading the timing subscribes to it; the signal writes stay untracked.
  effect(() => {
    const timing = props.item.timing ?? ({ mode: "after_game" } as Timing);
    const key = JSON.stringify(timing);
    void key;
    untracked(() => {
      mode.set(timing.mode);
      seconds.set(timing.mode === "delay" ? timing.seconds : 10);
    });
  });
  const timing = () => props.item.timing ?? ({ mode: "after_game" } as Timing);
  const next = () => buildTiming(mode(), seconds());
  const changed = () => JSON.stringify(next()) !== JSON.stringify(timing());

  return (
    <View class={rowClass}>
      <Choice
        testID="timing-mode"
        accessibilityLabel="Trainer 启动顺序"
        value={mode()}
        items={timingModes}
        onChange={(value) => mode.set(value as Timing["mode"])}
      />
      <If when={mode() === "delay"}>
        <Input
          testID="timing-seconds"
          accessibilityLabel="延迟秒数"
          value={String(seconds())}
          onChange={(event) => seconds.set(Number(event.value) || 0)}
          class={inputClass + " w-24"}
        />
      </If>
      <Button
        testID="save-timing"
        disabled={!changed()}
        onPress={() => void props.save(next())}
        class={smallButton}
      >
        保存启动顺序
      </Button>
    </View>
  );
}

/** Local trust, trainer timing and a dry run. Nothing here starts a tool. */
export function ToolPanel(props: {
  api: CheatsApi;
  item: Item;
  version: Version;
  saveTiming: (timing: Timing) => Promise<boolean>;
}) {
  const busy = signal(false);
  const openKey = () => "tool:" + props.item.id + ":" + props.version.id;
  const open = () => sectionOpen(openKey());
  const stateKey = () => props.item.id + ":" + props.version.id;
  const review = () => toolReviews()[stateKey()];
  const status = () => toolStatuses()[stateKey()] ?? "";
  const setReview = (value: TrustReview) =>
    toolReviews.update((map) => ({ ...map, [stateKey()]: value }));
  const setStatus = (text: string) =>
    toolStatuses.update((map) => ({ ...map, [stateKey()]: text }));

  async function run(task: () => Promise<string>) {
    busy.set(true);
    try {
      setStatus(await task());
    } catch (reason) {
      setStatus("✕ " + String(reason));
    } finally {
      busy.set(false);
    }
  }
  const load = async () => {
    const result = await props.api.reviewCheatTrust(props.item.id, props.version.id);
    setReview(result);
    return result.trusted ? "本机已信任此内容" : "本机尚未信任此内容，请核对后确认";
  };
  const ids = () => ({ resource: props.item.id, version: props.version.id });
  const card = () => cardRecipe();

  return (
    <View
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
    >
      <Button
        testID="tool-panel-toggle"
        selected={open()}
        onPress={() => toggleSection(openKey())}
        class="h-10 flex-row items-center justify-between rounded-full border border-md-sys-color-outline-variant px-4 hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
      >
        <Text class="text-sm text-foreground">本机信任与运行设置</Text>
        <Text class="text-xs text-muted-foreground">{open() ? "收起" : "展开"}</Text>
      </Button>
      <If when={open()}>
        <View class={columnClass}>
          <If when={props.item.timing}>
            <TimingForm item={props.item} save={props.saveTiming} />
          </If>
          <If when={props.item.metadata.kind === "ct"}>
            <Text class="text-xs text-muted-foreground">
              CT 在游戏启动后交给 CE 打开，CE 路径见全局页的 Cheat Engine 设置。
            </Text>
          </If>
          <If when={review()}>
            {(current) => (
              <View testID="trust-review" class={columnClass}>
                <Text class="text-sm text-foreground">
                  {"作者：" + (current().author || "未知") + (current().author_url ? " · " + current().author_url : "")}
                </Text>
                <Text class="text-sm text-foreground">{"来源：" + (current().source_url || "未记录")}</Text>
                <Text class="text-sm text-foreground">
                  {"入口：" + current().entry + " · 共 " + current().files.length + " 个文件"}
                </Text>
                <If when={current().files.length > 1}>
                  <Text class="text-xs text-muted-foreground">{current().files.join("\n")}</Text>
                </If>
                <Text class="text-sm text-foreground">{"内容指纹：" + current().fingerprint}</Text>
                <Text class="text-xs text-muted-foreground">
                  信任只保存在本机，不会同步或导出。入口、依赖或任何可执行内容变化后需要重新确认。确认不代表兼容，也不会跳过 CE 脚本提示或 Windows 授权。
                </Text>
                <View class={rowClass}>
                  <If when={current().trusted}>
                    <Button
                      testID="revoke-trust"
                      disabled={busy()}
                      onPress={() =>
                        void run(async () => {
                          await props.api.revokeCheatTrust(current().fingerprint);
                          return "已撤销本机信任 · " + (await load());
                        })
                      }
                      class={smallButton}
                    >
                      撤销本机信任
                    </Button>
                  </If>
                  <If when={!current().trusted}>
                    <Button
                      testID="confirm-trust"
                      disabled={busy()}
                      onPress={() =>
                        void run(async () => {
                          await props.api.confirmCheatTrust(
                            ids().resource,
                            ids().version,
                            current().fingerprint,
                          );
                          return "已确认 · " + (await load());
                        })
                      }
                      class={smallButton}
                    >
                      确认在本机信任此指纹
                    </Button>
                  </If>
                </View>
              </View>
            )}
          </If>
          <View class={rowClass}>
            <Button
              testID="review-trust"
              disabled={busy()}
              onPress={() => void run(load)}
              class={smallButton}
            >
              {review() ? "重新核对" : "查看作者、来源与指纹"}
            </Button>
            <Button
              testID="check-tool"
              disabled={busy()}
              onPress={() =>
                void run(async () => {
                  const check = await props.api.checkCheatTool(ids().resource, ids().version);
                  return (
                    "✓ 可以运行：" +
                    check.program +
                    (check.args.length ? " 打开 " + check.args.join(" ") : "") +
                    " · " +
                    timingLabel(check.timing)
                  );
                })
              }
              class={smallButton}
            >
              运行前检查
            </Button>
          </View>
          <StatusLine testID="tool-status" text={status()} />
          <Text class="text-xs text-muted-foreground">
            运行前检查只复核当前副本、本机信任和 CE，不会启动任何程序。
          </Text>
        </View>
      </If>
    </View>
  );
}
