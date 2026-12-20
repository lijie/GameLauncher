import { Text, View } from "nsh";
import { Button, Toggle, ToggleGroup } from "nsh/base";
import { AppDialog as Dialog } from "./app-dialog";
import type { LaunchChoice, PlayStats, SaveVersion, ToolRequest } from "desktop-native";
import { formatDuration, formatPlayedTime } from "./format";
import { dialogClass, primaryButtonRecipe, secondaryButton } from "./library-styles";
import type { GameSummary } from "./library-types";
import type { CheatSession, ToolRun } from "./cheats-api";

/** What the launch dialog asks: pick a save continuation, or decide how to launch after a tool was blocked. */
export type LaunchDialogState =
  | {
      kind: "needs_choice";
      game: GameSummary;
      message: string;
      local_save: boolean;
      can_share: boolean;
      versions: SaveVersion[];
      heads: string[];
      tool: ToolRequest | null;
      error: string;
    }
  | {
      kind: "tool_blocked";
      game: GameSummary;
      message: string;
      tool: ToolRequest | null;
      error: string;
    };

/** The save continuation choice, or the blocked-tool choice, after `launch_game` did not start the game. */
export function LaunchDialog(props: {
  state: LaunchDialogState;
  launching: boolean;
  version: string;
  onVersion: (version: string) => void;
  onChoose: (choice: LaunchChoice) => void;
  onNormal: () => void;
  onRepair?: () => void;
  onCancel: () => void;
}) {
  const blocked = () => props.state.kind === "tool_blocked";
  const primary = () => primaryButtonRecipe();
  const state = () => props.state;
  const choiceState = () => {
    const current = props.state;
    return current.kind === "needs_choice" ? current : null;
  };
  const versions = () => choiceState()?.versions ?? [];
  const canShare = () => choiceState()?.can_share ?? false;
  const localSave = () => choiceState()?.local_save ?? false;
  const seenHeads = () => choiceState()?.heads ?? [];
  const hasVersion = () => props.version !== "" && !props.launching;
  const choose = (choice: LaunchChoice) => {
    if (!props.launching) props.onChoose(choice);
  };

  return (
    <Dialog
      open
      testID="launch-dialog"
      accessibilityLabel={(blocked() ? state().game.title + " · 无法使用金手指启动" : state().game.title + " · 存档接续")}
      onOpenChange={(event) => {
        if (!event.open && !props.launching) props.onCancel();
      }}
      class={dialogClass}
    >
      <View class="flex flex-col gap-4">
        <View testID="launch-heading">
          <Text class="text-base font-medium text-foreground">
            {blocked() ? state().game.title + " · 无法使用金手指启动" : state().game.title + " · 存档接续"}
          </Text>
        </View>
        <View testID="launch-message">
          <Text class="text-sm text-muted-foreground">
            {blocked()
              ? state().message + "。游戏未启动，可修复后重试、不使用金手指正常启动，或取消。"
              : state().message}
          </Text>
        </View>

        <If when={versions().length > 0}>
          <View class="flex flex-col gap-2">
            <Text class="text-sm text-foreground">Drive 存档版本</Text>
            <ToggleGroup axis="vertical" accessibilityLabel="Drive 存档版本" class="flex flex-col gap-1">
              {versions().map((version) => (
                <Toggle
                  testID={"launch-version-" + version.id}
                  pressed={props.version === version.id}
                  onChange={() => props.onVersion(version.id)}
                  class="flex-row items-center rounded-full border border-md-sys-color-outline-variant px-4 py-2 hover:bg-md-sys-color-on-surface/8 aria-pressed:border-md-sys-color-primary aria-pressed:bg-md-sys-color-secondary-container"
                >
                  <Text class="text-sm text-foreground">
                    {version.device + " · " + formatPlayedTime(version.created_unix_ms)}
                  </Text>
                </Toggle>
              ))}
            </ToggleGroup>
            <View class="flex flex-row flex-wrap gap-2">
              <Button
                testID="launch-restore"
                disabled={!hasVersion()}
                onPress={() => choose({ kind: "restore", source: "sync", version: props.version })}
                class={secondaryButton}
              >
                恢复所选版本并启动
              </Button>
              <If when={canShare()}>
                <Button
                  testID="launch-share-version"
                  disabled={!hasVersion()}
                  onPress={() => choose({ kind: "share_version", version: props.version, seen_heads: seenHeads() })}
                  class={secondaryButton}
                >
                  发布所选进度并启动
                </Button>
              </If>
            </View>
          </View>
        </If>

        <If when={state().error !== ""}>
          <View testID="launch-error" role="alert">
            <Text class="text-sm text-destructive">{state().error}</Text>
          </View>
        </If>

        <View class="flex flex-row flex-wrap justify-end gap-2">
          <Button testID="launch-cancel" disabled={props.launching} onPress={props.onCancel} class={secondaryButton}>
            取消
          </Button>
          <If when={blocked()}>
            <If when={props.onRepair}>
              <Button
                testID="launch-repair"
                disabled={props.launching}
                onPress={() => props.onRepair?.()}
                class={secondaryButton}
              >
                修复
              </Button>
            </If>
            <Button
              testID="launch-normal"
              disabled={props.launching}
              onPress={() => {
                if (!props.launching) props.onNormal();
              }}
              class={secondaryButton}
            >
              不使用金手指，正常启动
            </Button>
            <Button
              testID="launch-retry"
              disabled={props.launching}
              onPress={() => choose({ kind: "automatic" })}
              class={primary().class}
              style={primary().style}
              hoverStyle={primary().hoverStyle}
              activeStyle={primary().activeStyle}
              focusStyle={primary().focusStyle}
              focusVisibleStyle={primary().focusVisibleStyle}
              disabledStyle={primary().disabledStyle}
            >
              重试
            </Button>
          </If>
          <If when={!blocked()}>
            <Button
              testID="launch-retry"
              disabled={props.launching}
              onPress={() => choose({ kind: "automatic" })}
              class={primary().class}
              style={primary().style}
              hoverStyle={primary().hoverStyle}
              activeStyle={primary().activeStyle}
              focusStyle={primary().focusStyle}
              focusVisibleStyle={primary().focusVisibleStyle}
              disabledStyle={primary().disabledStyle}
            >
              重新检查
            </Button>
            <If when={localSave()}>
              <Button
                testID="launch-local"
                disabled={props.launching}
                onPress={() => choose({ kind: "continue_local" })}
                class={secondaryButton}
              >
                本次使用本机存档
              </Button>
              <If when={canShare()}>
                <Button
                  testID="launch-share-local"
                  disabled={props.launching}
                  onPress={() => choose({ kind: "share_local", seen_heads: seenHeads() })}
                  class={secondaryButton}
                >
                  发布本机进度并启动
                </Button>
              </If>
            </If>
            <If when={!localSave()}>
              <Button
                testID="launch-new"
                disabled={props.launching}
                onPress={() => choose({ kind: "start_new" })}
                class={secondaryButton}
              >
                开始新进度
              </Button>
            </If>
          </If>
        </View>
      </View>
    </Dialog>
  );
}

/** The play history of one entry: first and last play and the total duration, with cheat history. */
export type HistoryState =
  | { status: "loading"; game: GameSummary }
  | {
      status: "ready";
      game: GameSummary;
      stats: PlayStats;
      cheatHistory: { sessions: CheatSession[] } | { error: string };
    }
  | { status: "error"; game: GameSummary; error: string };

const runEnds: Record<NonNullable<ToolRun["end"]>, string> = {
  exited_first: "工具先退出",
  closed: "游戏退出后已请求关闭",
  kept_open: "关闭请求后仍保留（可能有未保存提示）",
  not_closable: "无法请求关闭，已保留",
};

/** Opened tools only record that Windows started them; nothing claims a cheat took effect. */
function sessionLines(session: CheatSession): string[] {
  const lines = [
    formatPlayedTime(session.started_unix_ms) +
      (session.session_id === null
        ? " · 游戏未启动"
        : session.running
          ? " · 游戏运行中"
          : " · 游玩 " + formatDuration(session.duration_ms ?? 0)),
  ];
  if (!session.runs.length) lines.push("使用金手指启动 · 仅手动打开，启动器未打开工具");
  for (const run of session.runs) {
    const outcome = run.outcome === "opened" ? "已打开" : run.outcome === "failed" ? "未能打开" : "已取消";
    lines.push(
      [
        outcome + " " + run.name,
        run.release ?? "版本 " + run.version_id.slice(0, 8),
        run.while_running ? "运行中打开" : "",
        run.end ? runEnds[run.end] : "",
        run.detail ?? "",
      ]
        .filter(Boolean)
        .join(" · "),
    );
  }
  if (session.session_id !== null) {
    lines.push(session.restore_point ? "使用前恢复点 " + session.restore_point : "没有使用前恢复点");
    lines.push(
      session.exit_save
        ? "退出存档 " + session.exit_save
        : session.running
          ? "退出存档待生成"
          : "没有退出存档",
    );
  }
  return lines;
}

export function HistoryDialog(props: { state: HistoryState; onClose: () => void }) {
  const cheatSessions = () => {
    const state = props.state;
    return state.status === "ready" && "sessions" in state.cheatHistory
      ? state.cheatHistory.sessions
      : undefined;
  };
  const cheatError = () => {
    const state = props.state;
    return state.status === "ready" && "error" in state.cheatHistory ? state.cheatHistory.error : "";
  };
  const row = (label: string, value: string, testID: string) => (
    <View class="flex flex-row items-baseline justify-between gap-4">
      <Text class="text-sm text-muted-foreground">{label}</Text>
      <View testID={testID}>
        <Text class="text-sm text-foreground">{value}</Text>
      </View>
    </View>
  );
  return (
    <Dialog
      open
      testID="history-dialog"
      accessibilityLabel={props.state.game.title + " · 游玩记录"}
      onOpenChange={(event) => {
        if (!event.open) props.onClose();
      }}
      class={dialogClass}
    >
      <View class="flex flex-col gap-4">
        <View testID="history-heading">
          <Text class="text-base font-medium text-foreground">
            {props.state.game.title + " · 游玩记录"}
          </Text>
        </View>
        <If when={props.state.status === "loading"}>
          <View testID="history-loading">
            <Text class="text-sm text-muted-foreground">正在读取游玩记录…</Text>
          </View>
        </If>
        <If when={props.state.status === "error"}>
          <View testID="history-error" role="alert">
            <Text class="text-sm text-destructive">
              {"无法读取游玩记录 · " + (props.state.status === "error" ? props.state.error : "")}
            </Text>
          </View>
        </If>
        <If when={props.state.status === "ready"}>
          <View class="flex flex-col gap-2">
            {row(
              "首次游玩",
              formatPlayedTime(props.state.status === "ready" ? props.state.stats.first_played_unix_ms : null),
              "history-first",
            )}
            {row(
              "最近游玩",
              formatPlayedTime(props.state.status === "ready" ? props.state.stats.last_played_unix_ms : null),
              "history-last",
            )}
            {row(
              "累计游玩时长",
              formatDuration(props.state.status === "ready" ? props.state.stats.total_played_ms : 0),
              "history-total",
            )}
          </View>
        </If>
        <If when={props.state.status === "ready"}>
          <View testID="history-cheats" class="flex flex-col gap-2">
            <Text class="text-sm font-medium text-foreground">已打开金手指</Text>
            <If when={cheatError() !== ""}>
              <View testID="history-cheats-error" role="alert">
                <Text class="text-sm text-destructive">{"无法读取金手指历史 · " + cheatError()}</Text>
              </View>
            </If>
            <If when={cheatSessions()}>
              {(sessions) => (
                <View class="flex flex-col gap-2">
                  <If when={sessions().length === 0}>
                    <Text class="text-sm text-muted-foreground">没有使用金手指的游玩记录。</Text>
                  </If>
                  {sessions().map((session, index) => (
                    <View testID={"cheat-session-" + index}>
                      <Text class="text-sm text-foreground">{sessionLines(session).join("\n")}</Text>
                    </View>
                  ))}
                  <Text class="text-xs text-muted-foreground">
                    「已打开」只表示启动器打开了工具，不代表表格已加载或效果已启用。存档版本可在「存档」中恢复。
                  </Text>
                </View>
              )}
            </If>
          </View>
        </If>
        <View class="flex flex-row justify-end">
          <Button testID="history-close" onPress={props.onClose} class={secondaryButton}>
            关闭
          </Button>
        </View>
      </View>
    </Dialog>
  );
}
