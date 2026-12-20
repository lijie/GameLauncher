import { effect, signal, Text, untracked, View } from "nsh";
import { Button, Select } from "nsh/base";
import { AppDialog as Dialog } from "./app-dialog";
import type { SaveSource, SaveStatus, SaveVersion } from "desktop-native";
import { errorText } from "./launch";
import { dialogClass, primaryButtonRecipe, secondaryButton } from "./library-styles";
import type { GameSummary } from "./library-types";
import {
  saveActions,
  saveLocalText,
  saveRestoredMessage,
  saveSourceLabel,
  saveStatusText,
  saveVersionLabel,
  saveVersionsEmptyNotice,
  type SaveActions,
} from "./saves";
import type { SavesApi } from "./saves-api";

const noActions: SaveActions = {
  listSync: false,
  listLocal: false,
  listBackup: false,
  snapshot: false,
  legacyVisible: false,
  legacy: false,
  retryVisible: false,
};

/** The save dialog of one entry: its status, snapshot, legacy folder, Drive retry, version lists and restore. */
export function SaveDialog(props: {
  api: SavesApi;
  game: GameSummary;
  onClose: () => void;
  /** Follows a game restored and launched from here, so the reference toggle key opens it. */
  onFollowReference?: (gameId: number) => void;
  /** Reports the restore-and-launch result to the library's status line. */
  onStatus: (message: string) => void;
}) {
  const status = signal<SaveStatus | null>(null);
  const busy = signal(false);
  const feedback = signal("");
  const failure = signal("");
  const source = signal<SaveSource>("sync");
  const versions = signal<SaveVersion[]>([]);
  const choicesOpen = signal(false);
  const selected = signal("");
  const primary = () => primaryButtonRecipe();
  let alive = true;

  const actions = (): SaveActions => (status() ? saveActions(status()!) : noActions);
  const localText = () => (status() ? saveLocalText(status()!) : "");
  const statusText = () => (status() ? saveStatusText(status()!) : "");

  function showSettings(details: SaveStatus): void {
    status.set(details);
    choicesOpen.set(false);
    selected.set("");
  }

  async function runAction<T>(
    progress: string,
    action: () => Promise<T>,
    onSuccess: (result: T) => Promise<void> | void,
  ): Promise<void> {
    if (busy()) return;
    busy.set(true);
    failure.set("");
    feedback.set(progress);
    try {
      const result = await action();
      if (!alive) return;
      feedback.set("");
      await onSuccess(result);
    } catch (error) {
      if (!alive) return;
      feedback.set("");
      failure.set(errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  effect(() => {
    alive = true;
    void untracked(async () => {
      await runAction("正在读取存档状态…", () => props.api.saveStatus(props.game.id), (details) => {
        showSettings(details);
      });
    });
    return () => {
      alive = false;
    };
  });

  function snapshot(): void {
    choicesOpen.set(false);
    void runAction(
      "正在保存版本…",
      () => props.api.saveSnapshot(props.game.id),
      async () => {
        const details = await props.api.saveStatus(props.game.id);
        if (!alive) return;
        showSettings(details);
        if (!details.drive_configured) feedback.set("已写入 Drive 目录。");
      },
    );
  }

  function retry(): void {
    void runAction(
      "正在重试写入 Drive…",
      async () => {
        await props.api.driveSync();
        return props.api.saveStatus(props.game.id);
      },
      (details) => {
        showSettings(details);
      },
    );
  }

  function legacy(): void {
    void runAction(
      "正在选择旧版存档目录…",
      async () => {
        const folder = await props.api.choosePath("legacy_save_directory");
        if (folder === null) return null;
        const result = await props.api.saveLegacyFolder(props.game.id, folder);
        const details = await props.api.saveStatus(props.game.id);
        return { result, details };
      },
      (picked) => {
        if (!picked) return;
        showSettings(picked.details);
        feedback.set(picked.result.warnings.join("。") || "已登记旧版存档目录。");
      },
    );
  }

  function loadVersions(next: SaveSource): void {
    choicesOpen.set(false);
    void runAction(
      "正在读取存档版本…",
      () => props.api.saveVersions(props.game.id, next),
      (list) => {
        if (!list.length) {
          feedback.set(saveVersionsEmptyNotice(next));
          return;
        }
        source.set(next);
        versions.set(list);
        selected.set("");
        choicesOpen.set(true);
      },
    );
  }

  function restore(): void {
    const version = selected();
    if (version === "") return;
    const chosen = { source: source(), version };
    void runAction(
      "正在备份、恢复并启动…",
      () => props.api.saveRestoreLaunch(props.game.id, chosen),
      () => {
        props.onClose();
        props.onFollowReference?.(props.game.id);
        props.onStatus(saveRestoredMessage(props.game.title));
      },
    );
  }

  const versionItems = () =>
    versions().map((version) => ({ value: version.id, title: saveVersionLabel(version) }));
  const selectedTitle = () => {
    const current = versions().find((version) => version.id === selected());
    return current ? saveVersionLabel(current) : "请选择存档版本";
  };

  return (
    <Dialog
      open
      testID="save-dialog"
      accessibilityLabel={props.game.title + " · 云端存档"}
      onOpenChange={(event) => {
        if (!event.open) props.onClose();
      }}
      class={dialogClass}
    >
      <View class="flex flex-col gap-3">
        <View testID="save-heading">
          <Text class="text-base font-medium text-foreground">{props.game.title + " · 云端存档"}</Text>
        </View>
        <View testID="save-local">
          <Text class="text-sm text-muted-foreground">{localText()}</Text>
        </View>
        <View testID="save-status" role="status">
          <Text class="text-sm text-muted-foreground">{statusText()}</Text>
        </View>
        <If when={status()}>
          <View testID="save-fields" class="flex flex-col gap-3">
            <View class="flex flex-row flex-wrap gap-2">
              <Button
                testID="save-snapshot"
                disabled={busy() || !actions().snapshot}
                onPress={snapshot}
                class={secondaryButton}
              >
                立即保存版本
              </Button>
              <If when={actions().legacyVisible}>
                <Button
                  testID="save-legacy"
                  disabled={busy() || !actions().legacy}
                  onPress={legacy}
                  class={secondaryButton}
                >
                  选择旧版存档目录
                </Button>
              </If>
              <If when={actions().retryVisible}>
                <Button
                  testID="save-retry"
                  disabled={busy()}
                  onPress={retry}
                  class={secondaryButton}
                >
                  重试写入 Drive
                </Button>
              </If>
              <Button
                testID="save-list-sync"
                disabled={busy() || !actions().listSync}
                onPress={() => loadVersions("sync")}
                class={secondaryButton}
              >
                云端存档版本
              </Button>
              <Button
                testID="save-list-local"
                disabled={busy() || !actions().listLocal}
                onPress={() => loadVersions("local")}
                class={secondaryButton}
              >
                本机保存版本
              </Button>
              <Button
                testID="save-list-backup"
                disabled={busy() || !actions().listBackup}
                onPress={() => loadVersions("backup")}
                class={secondaryButton}
              >
                本机备份
              </Button>
            </View>
            <If when={choicesOpen()}>
              <View testID="save-choices" class="flex flex-col gap-2">
                <View testID="save-choices-label">
                  <Text class="text-sm text-foreground">{saveSourceLabel(source())}</Text>
                </View>
                <Select
                  accessibilityLabel="存档版本"
                  items={versionItems()}
                  value={selected() === "" ? null : selected()}
                  placeholder="请选择存档版本"
                  disabled={busy()}
                  popupClass="rounded-2xl border border-md-sys-color-outline-variant bg-popover p-1.5 shadow-lg"
                  itemClass="h-9 min-w-44 flex-row items-center rounded-full px-3 text-sm text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 focus:bg-md-sys-color-on-surface/8 selected:bg-md-sys-color-secondary-container"
                  onChange={(event) => selected.set(event.value ?? "")}
                  trigger={
                    <Button
                      testID="save-versions"
                      accessibilityLabel="存档版本"
                      disabled={busy()}
                      class={secondaryButton + " justify-between gap-2"}
                    >
                      <Text class="text-sm text-foreground">{selectedTitle()}</Text>
                      <Text class="text-xs text-muted-foreground">▾</Text>
                    </Button>
                  }
                />
                <Text class="text-xs text-muted-foreground">恢复前会备份当前本机存档。</Text>
                <Button
                  testID="save-restore-launch"
                  disabled={busy() || selected() === ""}
                  onPress={restore}
                  class={primary().class}
                  style={primary().style}
                  hoverStyle={primary().hoverStyle}
                  activeStyle={primary().activeStyle}
                  focusStyle={primary().focusStyle}
                  focusVisibleStyle={primary().focusVisibleStyle}
                  disabledStyle={primary().disabledStyle}
                >
                  恢复所选版本并启动
                </Button>
              </View>
            </If>
          </View>
        </If>
        <If when={feedback() !== ""}>
          <View testID="save-feedback" role="status">
            <Text class="text-sm text-muted-foreground">{feedback()}</Text>
          </View>
        </If>
        <If when={failure() !== ""}>
          <View testID="save-error" role="alert">
            <Text class="text-sm text-destructive">{failure()}</Text>
          </View>
        </If>
        <View class="flex flex-row justify-end">
          <Button testID="save-close" onPress={props.onClose} class={secondaryButton}>
            关闭
          </Button>
        </View>
      </View>
    </Dialog>
  );
}
