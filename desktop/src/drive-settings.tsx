import { effect, signal, Text, View } from "nsh";
import { Button, Input } from "nsh/base";
import { AppDialog as Dialog } from "./app-dialog";
import { errorText } from "./launch";
import { dialogClass, inputClass, primaryButtonRecipe, secondaryButton } from "./library-styles";
import { driveDialogState } from "./saves";
import type { DriveSettings, SavesApi } from "./saves-api";

/** The Google Drive settings dialog: the local "My Drive" path, confirmed once per computer. */
export function DriveSettingsDialog(props: {
  api: SavesApi;
  settings: DriveSettings;
  onClose: () => void;
  /** Reports the configured root and sync warnings; the library reloads with its message. */
  onConfigured: (root: string | null, warnings: string[]) => void;
}) {
  const initial = driveDialogState(props.settings);
  const root = signal(initial.root);
  const busy = signal(false);
  const failure = signal("");
  const primary = () => primaryButtonRecipe();
  let alive = true;

  effect(() => {
    alive = true;
    return () => {
      alive = false;
    };
  });

  async function configure(value: string | null): Promise<void> {
    if (busy()) return;
    busy.set(true);
    failure.set("");
    try {
      const summary = await props.api.driveConfigure(value);
      if (!alive) return;
      props.onClose();
      props.onConfigured(value, summary.warnings);
    } catch (error) {
      if (!alive) return;
      failure.set("无法保存 Drive 设置 · " + errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  async function browse(): Promise<void> {
    if (busy()) return;
    busy.set(true);
    failure.set("");
    try {
      const selected = await props.api.choosePath("drive_root");
      if (!alive) return;
      if (selected !== null) root.set(selected);
    } catch (error) {
      if (!alive) return;
      failure.set("无法选择文件夹 · " + errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  return (
    <Dialog
      open
      testID="drive-dialog"
      accessibilityLabel="Google Drive 设置"
      onOpenChange={(event) => {
        if (event.open) return;
        if (busy()) return;
        // The first setup cannot be cancelled: closing it skips Drive sync.
        if (initial.firstSetup) {
          void configure(null);
          return;
        }
        props.onClose();
      }}
      class={dialogClass}
    >
      <View class="flex flex-col gap-3">
        <View testID="drive-heading">
          <Text class="text-base font-medium text-foreground">Google Drive 设置</Text>
        </View>
        <Text class="text-sm text-foreground">「我的云端硬盘」的本机路径</Text>
        <View class="flex flex-row items-center gap-2">
          <Input
            testID="drive-root"
            accessibilityLabel="「我的云端硬盘」的本机路径"
            value={root()}
            onChange={(event) => root.set(event.value)}
            disabled={busy()}
            class={inputClass + " flex-1"}
          />
          <Button
            testID="drive-browse"
            disabled={busy()}
            onPress={() => void browse()}
            class={secondaryButton}
          >
            选择文件夹
          </Button>
        </View>
        <Text testID="drive-help" class="text-xs text-muted-foreground">
          每台电脑确认一次。游戏库和存档都放在此路径下的 GameLauncher 文件夹，由 Drive 桌面端传输。
        </Text>
        <If when={failure() !== ""}>
          <View testID="drive-error" role="alert">
            <Text class="text-sm text-destructive">{failure()}</Text>
          </View>
        </If>
        <View class="flex flex-row justify-end gap-2">
          <If when={!initial.cancelHidden}>
            <Button
              testID="drive-cancel"
              disabled={busy()}
              onPress={props.onClose}
              class={secondaryButton}
            >
              取消
            </Button>
          </If>
          <If when={!initial.skipHidden}>
            <Button
              testID="drive-skip"
              disabled={busy()}
              onPress={() => void configure(null)}
              class={secondaryButton}
            >
              {initial.skipLabel}
            </Button>
          </If>
          <Button
            testID="drive-submit"
            disabled={busy() || root().trim() === ""}
            onPress={() => void configure(root().trim())}
            class={primary().class}
            style={primary().style}
            hoverStyle={primary().hoverStyle}
            activeStyle={primary().activeStyle}
            focusStyle={primary().focusStyle}
            focusVisibleStyle={primary().focusVisibleStyle}
            disabledStyle={primary().disabledStyle}
          >
            确认路径
          </Button>
        </View>
      </View>
    </Dialog>
  );
}
