import { effect, signal, Text, untracked, View } from "nsh";
import { Button, Input } from "nsh/base";
import { AppDialog as Dialog } from "./app-dialog";
import type { CoversApi } from "./covers-api";
import { errorText } from "./launch";
import { dialogClass, inputClass, primaryButtonRecipe, secondaryButton } from "./library-styles";

/** The online-cover settings dialog: save or clear the SteamGridDB API key. */
export function CoverSettingsDialog(props: {
  api: CoversApi;
  configured: boolean;
  onClose: () => void;
  /** Reports whether a key is stored once the dialog closed after saving or clearing. */
  onSaved: (configured: boolean) => void;
}) {
  const key = signal("");
  const configured = signal(props.configured);
  const error = signal("");
  const busy = signal(false);
  const primary = () => primaryButtonRecipe();
  let alive = true;

  effect(() => {
    alive = true;
    let active = true;
    void untracked(async () => {
      try {
        const stored = await props.api.coverConfigured();
        if (active) configured.set(stored);
      } catch {
        if (active) error.set("无法读取本机 API Key。");
      }
    });
    return () => {
      active = false;
      alive = false;
    };
  });

  async function save(value: string | null): Promise<void> {
    if (busy()) return;
    busy.set(true);
    error.set("");
    try {
      await props.api.configureCoverKey(value);
      if (!alive) return;
      props.onSaved(value !== null);
      props.onClose();
    } catch (failure) {
      if (alive) error.set(errorText(failure));
    } finally {
      if (alive) busy.set(false);
    }
  }

  async function openKeyPage(): Promise<void> {
    try {
      await props.api.openCoverKeyPage();
    } catch (failure) {
      if (alive) error.set(errorText(failure));
    }
  }

  return (
    <Dialog
      open
      testID="cover-settings"
      accessibilityLabel="在线封面设置"
      onOpenChange={(event) => {
        if (!event.open && !busy()) props.onClose();
      }}
      class={dialogClass}
      closeOnBackdropPress={false}
    >
      <View class="flex flex-col gap-3">
        <View testID="cover-settings-heading">
          <Text class="text-base font-medium text-foreground">在线封面设置</Text>
        </View>
        <View class="flex flex-col gap-1">
          <Text class="text-sm text-foreground">SteamGridDB API Key</Text>
          <Input
            testID="cover-key"
            accessibilityLabel="SteamGridDB API Key"
            value={key()}
            onChange={(event) => key.set(event.value)}
            masked
            autoFocus
            autoComplete="off"
            disabled={busy()}
            placeholder={configured() ? "输入新的 API Key" : ""}
            class={inputClass}
          />
        </View>
        <Text class="text-xs text-muted-foreground">
          配置后，添加游戏时会向 SteamGridDB 搜索游戏名。API Key 保存在本机。
        </Text>
        <View class="flex flex-row">
          <Button
            testID="cover-key-page"
            disabled={busy()}
            onPress={() => void openKeyPage()}
            class={secondaryButton}
          >
            获取 API Key
          </Button>
        </View>
        <If when={error() !== ""}>
          <View testID="cover-key-error" role="alert">
            <Text class="text-sm text-destructive">{error()}</Text>
          </View>
        </If>
        <View class="flex flex-row justify-end gap-2">
          <Button
            testID="cover-settings-cancel"
            disabled={busy()}
            onPress={props.onClose}
            class={secondaryButton}
          >
            取消
          </Button>
          <If when={configured()}>
            <Button
              testID="cover-key-clear"
              disabled={busy()}
              onPress={() => void save(null)}
              class={secondaryButton}
            >
              清除 API Key
            </Button>
          </If>
          <Button
            testID="cover-key-save"
            disabled={busy() || key().trim() === ""}
            onPress={() => void save(key())}
            class={primary().class}
            style={primary().style}
            hoverStyle={primary().hoverStyle}
            activeStyle={primary().activeStyle}
            focusStyle={primary().focusStyle}
            focusVisibleStyle={primary().focusVisibleStyle}
            disabledStyle={primary().disabledStyle}
          >
            保存
          </Button>
        </View>
      </View>
    </Dialog>
  );
}

/** The settings page's online-cover section: configured state and the key dialog. */
export function CoverSettingsSection(props: { api: CoversApi }) {
  const configured = signal<boolean | null>(null);
  const loadError = signal("");
  const status = signal("");
  const dialog = signal(false);

  effect(() => {
    let active = true;
    void untracked(async () => {
      try {
        const stored = await props.api.coverConfigured();
        if (active) configured.set(stored);
      } catch (error) {
        if (active) loadError.set("无法读取本机 API Key · " + errorText(error));
      }
    });
    return () => {
      active = false;
    };
  });

  const statusText = () => {
    if (loadError() !== "") return loadError();
    if (configured() === null) return "正在读取在线封面设置…";
    return configured()
      ? "已配置 SteamGridDB API Key，添加游戏时会自动查找封面。"
      : "未配置 SteamGridDB API Key，添加游戏时可配置后在线查找封面。";
  };

  return (
    <View testID="settings-covers-section" class="flex flex-col gap-2">
      <View testID="cover-settings-status" role="status">
        <Text class="text-sm text-muted-foreground">{statusText()}</Text>
      </View>
      <View class="flex flex-row items-center gap-2">
        <Button
          testID="cover-settings-open"
          onPress={() => dialog.set(true)}
          class={secondaryButton}
        >
          在线封面设置
        </Button>
      </View>
      <If when={status() !== ""}>
        <View testID="cover-settings-saved" role="status">
          <Text class="text-sm text-muted-foreground">{status()}</Text>
        </View>
      </If>
      <If when={dialog()}>
        <CoverSettingsDialog
          api={props.api}
          configured={configured() === true}
          onClose={() => dialog.set(false)}
          onSaved={(stored) => {
            configured.set(stored);
            status.set(stored ? "已保存 SteamGridDB API Key。" : "已清除 SteamGridDB API Key。");
          }}
        />
      </If>
    </View>
  );
}
