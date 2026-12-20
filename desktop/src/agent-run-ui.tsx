import { effect, signal, untracked, Text, View, type Signal } from "nsh";
import { Button, Input } from "nsh/base";
import type { AgentSuggestion, AgentTemplate, CheatsApi } from "./cheats-api";
import {
  canCancel,
  canOpen,
  canPrepare,
  canRun,
  hasBody,
  importSource,
  phaseLabel,
  resultLine,
  summaryText,
  validationLine,
  viewForGame,
  type RunView,
} from "./agent-run";
import { copyText } from "./cheat-clipboard";
import {
  cardRecipe,
  columnClass,
  rowClass,
  Section,
  smallButton,
  StatusLine,
} from "./cheat-ui";
import { errorText } from "./launch";
import { inputClass } from "./library-styles";

/** How often the page reads the run while it runs: enough to follow the log, light on the UI. */
const POLL_MS = 700;

/**
 * The command template this device runs, an editable field, a 「检测安装位置」 button that only
 * fills a suggestion, and 「保存」. Nothing is detected, chosen or run without the player.
 */
export function AgentSettings(props: { api: CheatsApi }) {
  const template = signal<AgentTemplate | undefined>(undefined);
  const command = signal("");
  const found = signal<AgentSuggestion[] | null>(null);
  const status = signal("");
  const busy = signal(false);

  const load = (next: AgentTemplate) => {
    template.set(next);
    command.set(next.command);
  };

  effect(() => {
    queueMicrotask(() => {
      void untracked(() => {
        props.api.agentSettings().then(load, (reason) => {
          status.set("无法读取设置 · " + errorText(reason));
        });
      });
    });
  });

  const card = () => cardRecipe();
  const saved = () => {
    const current = template();
    return !!current && current.command === command() && !current.example;
  };
  const title = () => {
    const current = template();
    return (
      "Agent 命令模板（本机）" +
      (current ? " · " + (current.example ? "示例，未验证" : "已保存") : "")
    );
  };

  async function perform(task: () => Promise<void>, failure: string) {
    if (busy()) return;
    busy.set(true);
    status.set("");
    try {
      await task();
    } catch (reason) {
      status.set(failure + " · " + errorText(reason));
    } finally {
      busy.set(false);
    }
  }

  const save = () =>
    perform(async () => {
      load(await props.api.saveAgentSettings(command()));
      status.set("已保存，仅本机生效");
    }, "保存失败");

  const detect = () =>
    perform(async () => {
      found.set(await props.api.detectAgents());
    }, "检测失败");

  return (
    <Section testID="agent-settings-toggle" stateKey="agent-settings" title={title()}>
      <View
        testID="agent-settings"
        class={card().class}
        style={card().style}
        hoverStyle={card().hoverStyle}
        activeStyle={card().activeStyle}
        focusStyle={card().focusStyle}
        focusVisibleStyle={card().focusVisibleStyle}
        disabledStyle={card().disabledStyle}
      >
        <Text class="text-sm text-muted-foreground">
          {"启动器按这个模板拉起外部 Agent，不内置模型、不保存密钥。{prompt} 会替换成提示词文件的绝对路径；没有占位符时提示词经标准输入传入。命令不经过 shell，&、|、> 都按普通字符处理。"}
        </Text>
        <View class={rowClass}>
          <Input
            testID="agent-command"
            accessibilityLabel="命令模板"
            value={command()}
            placeholder="codex exec --skip-git-repo-check -"
            onChange={(event) => command.set(event.value)}
            class={inputClass + " min-w-60 flex-1"}
          />
        </View>
        <If when={template()?.example === true}>
          <View testID="agent-example-note" role="status">
            <Text class="text-sm text-muted-foreground">
              当前是随附的示例，未经验证。填入你自己的命令后点「保存」。
            </Text>
          </View>
        </If>
        <If when={saved()}>
          <View testID="agent-saved-note" role="status">
            <Text class="text-sm text-muted-foreground">已保存为本机模板。</Text>
          </View>
        </If>
        <View class={rowClass}>
          <Button
            testID="agent-save"
            disabled={busy() || !command().trim() || command() === template()?.command}
            onPress={() => void save()}
            class={smallButton}
          >
            保存
          </Button>
          <Button
            testID="agent-detect"
            disabled={busy()}
            onPress={() => void detect()}
            class={smallButton}
          >
            检测安装位置
          </Button>
        </View>
        <If when={found() !== null && found()!.length === 0}>
          <View testID="agent-found-empty" role="status">
            <Text class="text-sm text-muted-foreground">
              没有在常见位置找到 codex 或 claude 的安装。可以手动填写完整命令。
            </Text>
          </View>
        </If>
        <If when={found()?.length ? found()! : undefined}>
          {(list) => (
            <View testID="agent-found" class={columnClass}>
              <Text class="text-sm text-muted-foreground">
                {"找到 " +
                  list().length +
                  " 个可用的 Agent。检测只读取文件位置，以下命令未经验证："}
              </Text>
              {list().map((item, index) => (
                <View class={rowClass}>
                  <Text class="text-xs text-muted-foreground">
                    {item.agent + " · " + item.path}
                  </Text>
                  <Button
                    testID={"agent-fill-" + index}
                    onPress={() => {
                      command.set(item.command);
                      status.set("已填入建议，还要点「保存」才会生效");
                    }}
                    class={smallButton}
                  >
                    填入这个
                  </Button>
                </View>
              ))}
            </View>
          )}
        </If>
        <StatusLine testID="agent-settings-status" text={status()} />
      </View>
    </Section>
  );
}

/** The run state the cheats page owns, so the running game's import entry can be greyed out. */
export interface RunState {
  view: Signal<RunView | null>;
  error: Signal<string>;
  status: Signal<string>;
  busy: Signal<boolean>;
  /** The game whose prompt the panel already prepared, so it is not prepared twice. */
  preparedGame: number | null;
  read(): Promise<void>;
  prepare(game: number): Promise<void>;
  act(action: "start" | "cancel" | "discard"): Promise<void>;
  /** Clears the panel's message and lets the next opening prepare its prompt again. */
  reset(): void;
}

/** Reads the run and follows it while it runs. The page owns this, panel open or not. */
export function createRunState(api: CheatsApi): RunState {
  const view = signal<RunView | null>(null);
  const error = signal("");
  const status = signal("");
  const busy = signal(false);
  let polling = false;

  async function update(task: () => Promise<RunView>) {
    if (busy()) return;
    busy.set(true);
    status.set("");
    try {
      view.set(await task());
      error.set("");
    } catch (reason) {
      status.set("操作失败 · " + errorText(reason));
    } finally {
      busy.set(false);
    }
  }

  const state: RunState = {
    view,
    error,
    status,
    busy,
    preparedGame: null,
    async read() {
      if (polling) return;
      polling = true;
      try {
        view.set(await api.agentView());
        error.set("");
      } catch (reason) {
        error.set("无法读取运行状态 · " + errorText(reason));
      } finally {
        polling = false;
      }
    },
    prepare: (game) => update(() => api.agentPrepare(game)),
    act(action) {
      switch (action) {
        case "start":
          return update(() => api.agentStart());
        case "cancel":
          return update(() => api.agentCancel());
        case "discard":
          return update(() => api.agentDiscard());
      }
    },
    reset() {
      status.set("");
      state.preparedGame = null;
    },
  };

  effect(() => {
    queueMicrotask(() => {
      void untracked(() => state.read());
    });
  });

  effect(() => {
    if (view()?.phase !== "running") return;
    const timer = setInterval(() => {
      void state.read();
    }, POLL_MS);
    return () => clearInterval(timer);
  });

  return state;
}

/**
 * One launcher-run Agent for a single game: what will run, how it went, the log tail, the log
 * path and the package's validation. Importing stays the player's click in the import panel.
 */
export function RunPanel(props: {
  api: CheatsApi;
  game?: { id: number; title: string };
  run: RunState;
  close: () => void;
  onImport: (manifest: string) => void;
}) {
  const run = props.run;
  const card = () => cardRecipe();

  // Opening the panel for a game with no run at all fills its prompt straight away, so the whole
  // command line is on screen before 「运行」 is pressed. A summary already there is left alone.
  effect(() => {
    const current = run.view();
    const game = props.game;
    if (!game || !current || run.preparedGame === game.id) return;
    run.preparedGame = game.id;
    if (current.phase === "idle") {
      void untracked(() => run.prepare(game.id));
    }
  });

  if (!props.game) {
    return (
      <View
        testID="run-panel"
        class={card().class}
        style={card().style}
        hoverStyle={card().hoverStyle}
        activeStyle={card().activeStyle}
        focusStyle={card().focusStyle}
        focusVisibleStyle={card().focusVisibleStyle}
        disabledStyle={card().disabledStyle}
        role="group"
        accessibilityLabel="代跑"
      >
        <Text class="text-sm text-muted-foreground">
          代跑针对单款游戏。请先在游戏库里选择一款游戏，再从它的金手指页运行。
        </Text>
      </View>
    );
  }

  const game = props.game;
  // A run for another game belongs to that game's panel, so this one shows its own empty state.
  const shown = () => {
    const current = run.view();
    return current ? viewForGame(current, game.id) : null;
  };
  const text = () => {
    const current = shown();
    return current ? summaryText(current) : "";
  };

  return (
    <View
      testID="run-panel"
      class={card().class}
      style={card().style}
      hoverStyle={card().hoverStyle}
      activeStyle={card().activeStyle}
      focusStyle={card().focusStyle}
      focusVisibleStyle={card().focusVisibleStyle}
      disabledStyle={card().disabledStyle}
      role="group"
      accessibilityLabel="代跑"
    >
      <View class={rowClass}>
        <View testID="run-heading">
          <Text class="text-sm font-medium text-foreground">
            {"代跑 · " +
              game.title +
              (shown() && shown()!.phase !== "idle" ? " · " + phaseLabel(shown()!) : "")}
          </Text>
        </View>
        <Button testID="run-close" onPress={props.close} class={smallButton}>
          关闭
        </Button>
      </View>
      <Text class="text-sm text-muted-foreground">
        启动器用设置里的命令模板拉起外部 Agent，找金手指导出资源包。运行期间这里显示状态和日志尾部；导入仍要你在导入面板里确认。复制提示词的做法一直可用。
      </Text>
      <View class={rowClass}>
        <Button
          testID="run-prepare"
          disabled={run.busy() || !shown() || !canPrepare(shown()!)}
          onPress={() => void run.prepare(game.id)}
          class={smallButton}
        >
          准备运行
        </Button>
        <Button
          testID="run-start"
          disabled={run.busy() || !shown() || !canRun(shown()!)}
          onPress={() => void run.act("start")}
          class={smallButton}
        >
          运行
        </Button>
        <Button
          testID="run-cancel"
          disabled={run.busy() || !shown() || !canCancel(shown()!)}
          onPress={() => void run.act("cancel")}
          class={smallButton}
        >
          取消
        </Button>
        <Button
          testID="run-open"
          disabled={!shown() || !canOpen(shown()!)}
          onPress={() => {
            const directory = shown()?.runDir;
            if (directory) {
              void props.api.agentOpen(directory).catch((reason) => {
                run.status.set("无法打开运行目录 · " + errorText(reason));
              });
            }
          }}
          class={smallButton}
        >
          打开目录
        </Button>
        <Button
          testID="run-copy"
          disabled={!text()}
          onPress={() =>
            void copyText(
              text(),
              (message) => run.status.set(message),
              "已复制摘要，未导入、未执行任何内容",
            )
          }
          class={smallButton}
        >
          复制
        </Button>
        <Button
          testID="run-import"
          disabled={!shown() || importSource(shown()!) === null}
          onPress={() => {
            const current = shown();
            const manifest = current ? importSource(current) : null;
            if (manifest) props.onImport(manifest);
          }}
          class={smallButton}
        >
          带入导入预览
        </Button>
        <If when={shown()?.phase === "finished"}>
          <Button
            testID="run-discard"
            disabled={run.busy()}
            onPress={() => void run.act("discard")}
            class={smallButton}
          >
            清除摘要
          </Button>
        </If>
      </View>
      <StatusLine testID="run-status" text={run.status()} />
      <If when={shown() === null}>
        <View testID="run-loading" role="status">
          <Text class="text-sm text-muted-foreground">正在读取运行状态…</Text>
        </View>
      </If>
      <If when={shown() !== null && !hasBody(shown()!) ? true : undefined}>
        <View testID="run-empty" role="status">
          <Text class="text-sm text-muted-foreground">
            还没有准备运行。点「准备运行」会填好这款游戏的提示词，并显示将执行的完整命令行。
          </Text>
        </View>
      </If>
      <If when={shown() && hasBody(shown()!) ? shown()! : undefined}>
        {(current) => {
          // The accessor stays live while the run changes; never capture its value here.
          const logPath = () => {
            const s = current();
            return s.logPath ? "日志：" + s.logPath : "";
          };
          const runDir = () => {
            const s = current();
            return s.runDir ? "运行目录：" + s.runDir : "";
          };
          const validation = () => {
            const s = current();
            const line = validationLine(s);
            return line && s.canImport ? line + "，可带入导入预览" : line;
          };
          const result = () => resultLine(current());
          const logTitle = () =>
            "日志末尾" + (current().phase === "running" ? "（运行中）" : "");
          const logTail = () => {
            const lines = current().logTail;
            return lines.length ? lines.join("\n") : "（还没有输出）";
          };
          return (
            <View testID="run-body" class={columnClass}>
              <StatusLine testID="run-error" alert text={current().error ?? ""} />
              <StatusLine testID="run-notice" text={current().notice ?? ""} />
              <If when={current().command !== ""}>
                <View class={columnClass}>
                  <Text class="text-sm font-medium text-foreground">将执行的命令</Text>
                  <View testID="run-command" class="rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-4 py-3">
                    <Text class="text-xs text-foreground">{current().command}</Text>
                  </View>
                  <If when={current().viaStdin}>
                    <Text testID="run-stdin" class="text-xs text-muted-foreground">
                      {"提示词经标准输入传入。提示词文件：" + current().promptPath}
                    </Text>
                  </If>
                </View>
              </If>
              <View testID="run-hint">
                <Text class="text-sm text-muted-foreground">{current().hint}</Text>
              </View>
              <If when={current().phase !== "prepared"}>
                <View testID="run-result" class={columnClass}>
                  <Text class="text-sm font-medium text-foreground">结果</Text>
                  <View testID="run-result-line">
                    <Text class="text-sm text-foreground">{result()}</Text>
                  </View>
                  <StatusLine testID="run-log-path" text={logPath()} />
                  <StatusLine testID="run-dir" text={runDir()} />
                  <StatusLine testID="run-validation" text={validation()} />
                  {(current().validation?.errors ?? []).map((problem, index) => (
                    <Text testID={"run-problem-" + index} class="text-sm text-destructive">
                      {problem.code + " · " + problem.message}
                    </Text>
                  ))}
                </View>
              </If>
              {/* The tail is shown as it arrives, so a run that never ends still says what it is doing. */}
              <If when={current().logTail.length > 0 || current().phase === "running"}>
                <View testID="run-log" class={columnClass}>
                  <Text class="text-sm font-medium text-foreground">{logTitle()}</Text>
                  <View class="rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-4 py-3">
                    <View testID="run-log-tail">
                      <Text class="text-xs text-foreground">{logTail()}</Text>
                    </View>
                  </View>
                </View>
              </If>
            </View>
          );
        }}
      </If>
      <Text class="text-xs text-muted-foreground">
        代跑只在运行目录里写文件，不接触游戏库；每次结束都可以随时丢弃。
      </Text>
    </View>
  );
}
