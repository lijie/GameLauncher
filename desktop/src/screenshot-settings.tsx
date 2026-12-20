import { effect, signal, Text, untracked, View } from "nsh";
import { Button, Checkbox, Input } from "nsh/base";
import { Choice } from "./cheat-ui";
import { errorText } from "./launch";
import { inputClass, primaryButtonRecipe, secondaryButton } from "./library-styles";
import {
  buildScreenshotSettings,
  defaultScreenshotKey,
  normaliseScreenshotKey,
  screenshotKeyItems,
} from "./screenshots";
import type { SavesApi } from "./saves-api";

/** The screenshot settings form: capture toggle, shortcut key and modifiers, folder and sound. */
export function ScreenshotSettingsPanel(props: { api: SavesApi }) {
  const loaded = signal(false);
  const loadError = signal("");
  const enabled = signal(false);
  const key = signal(defaultScreenshotKey);
  const ctrl = signal(false);
  const alt = signal(false);
  const shift = signal(false);
  const root = signal("");
  const sound = signal(false);
  const busy = signal(false);
  const failure = signal("");
  const saved = signal("");
  const primary = () => primaryButtonRecipe();
  let alive = true;

  effect(() => {
    alive = true;
    let active = true;
    void untracked(async () => {
      try {
        const settings = await props.api.screenshotSettings();
        if (!active) return;
        enabled.set(settings.enabled);
        // The old form's refresh(): a letter or digit key without Ctrl or Alt falls back to F12.
        key.set(normaliseScreenshotKey(settings.key, settings.ctrl, settings.alt));
        ctrl.set(settings.ctrl);
        alt.set(settings.alt);
        shift.set(settings.shift);
        root.set(settings.root);
        sound.set(settings.sound);
      } catch (error) {
        if (active) loadError.set("无法读取截图设置 · " + errorText(error));
      } finally {
        if (active) loaded.set(true);
      }
    });
    return () => {
      active = false;
      alive = false;
    };
  });

  function setModifier(name: "ctrl" | "alt" | "shift", checked: boolean): void {
    const next = {
      ctrl: name === "ctrl" ? checked : ctrl(),
      alt: name === "alt" ? checked : alt(),
      shift: name === "shift" ? checked : shift(),
    };
    ctrl.set(next.ctrl);
    alt.set(next.alt);
    shift.set(next.shift);
    key.set(normaliseScreenshotKey(key(), next.ctrl, next.alt));
  }

  function reset(): void {
    ctrl.set(false);
    alt.set(false);
    shift.set(false);
    key.set(defaultScreenshotKey);
  }

  async function browse(): Promise<void> {
    if (busy()) return;
    busy.set(true);
    failure.set("");
    try {
      const selected = await props.api.choosePath("screenshots");
      if (alive && selected) root.set(selected);
    } catch (error) {
      if (alive) failure.set(errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  async function save(): Promise<void> {
    if (busy()) return;
    const settings = buildScreenshotSettings({
      enabled: enabled(),
      key: key(),
      ctrl: ctrl(),
      alt: alt(),
      shift: shift(),
      root: root(),
      sound: sound(),
    });
    busy.set(true);
    failure.set("");
    saved.set("");
    try {
      await props.api.saveScreenshotSettings(settings);
      if (!alive) return;
      root.set(settings.root);
      key.set(settings.key);
      saved.set("已保存截图设置。");
    } catch (error) {
      if (alive) failure.set(errorText(error));
    } finally {
      if (alive) busy.set(false);
    }
  }

  const modifier = (name: "ctrl" | "alt" | "shift", label: string) => (
    <Checkbox
      testID={"screenshot-" + name}
      checked={name === "ctrl" ? ctrl() : name === "alt" ? alt() : shift()}
      disabled={busy()}
      onChange={(event) => setModifier(name, event.checked)}
      class="flex-row items-center gap-1"
    >
      <Text class="text-sm text-foreground">{label}</Text>
    </Checkbox>
  );

  return (
    <View testID="screenshot-settings" class="flex flex-col gap-3">
      <If when={!loaded()}>
        <View testID="screenshot-loading">
          <Text class="text-sm text-muted-foreground">正在读取截图设置…</Text>
        </View>
      </If>
      <If when={loaded() && loadError() !== ""}>
        <View testID="screenshot-load-error" role="alert">
          <Text class="text-sm text-destructive">{loadError()}</Text>
        </View>
      </If>
      <If when={loaded() && loadError() === ""}>
        <View testID="screenshot-form" class="flex flex-col gap-3">
          <Checkbox
            testID="screenshot-enabled"
            checked={enabled()}
            disabled={busy()}
            onChange={(event) => enabled.set(event.checked)}
            class="flex-row items-center gap-1"
          >
            <Text class="text-sm text-foreground">启用游戏截图</Text>
          </Checkbox>
          <View class="flex flex-col gap-1">
            <Text class="text-sm text-foreground">截图快捷键</Text>
            <View class="flex flex-row flex-wrap items-center gap-2">
              {modifier("ctrl", "Ctrl")}
              {modifier("alt", "Alt")}
              {modifier("shift", "Shift")}
              <Choice
                testID="screenshot-key"
                accessibilityLabel="截图快捷键"
                value={String(key())}
                disabled={busy()}
                items={screenshotKeyItems(ctrl(), alt())}
                onChange={(value) => key.set(Number(value))}
              />
              <Button
                testID="screenshot-reset"
                disabled={busy()}
                onPress={reset}
                class={secondaryButton}
              >
                恢复默认
              </Button>
            </View>
            <Text class="text-xs text-muted-foreground">
              勾选 Ctrl 或 Alt 后，也可以选择字母或数字键。
            </Text>
          </View>
          <View class="flex flex-col gap-1">
            <Text class="text-sm text-foreground">截图保存位置</Text>
            <View class="flex flex-row items-center gap-2">
              <Input
                testID="screenshot-root"
                accessibilityLabel="截图保存位置"
                value={root()}
                onChange={(event) => root.set(event.value)}
                disabled={busy()}
                class={inputClass + " flex-1"}
              />
              <Button
                testID="screenshot-browse"
                disabled={busy()}
                onPress={() => void browse()}
                class={secondaryButton}
              >
                浏览
              </Button>
            </View>
          </View>
          <Checkbox
            testID="screenshot-sound"
            checked={sound()}
            disabled={busy()}
            onChange={(event) => sound.set(event.checked)}
            class="flex-row items-center gap-1"
          >
            <Text class="text-sm text-foreground">播放截图提示音</Text>
          </Checkbox>
          <Text class="text-xs text-muted-foreground">
            设置仅限本机，下次启动游戏时生效。更改保存位置不会移动已有截图。
          </Text>
          <If when={failure() !== ""}>
            <View testID="screenshot-error" role="alert">
              <Text class="text-sm text-destructive">{failure()}</Text>
            </View>
          </If>
          <If when={saved() !== ""}>
            <View testID="screenshot-feedback" role="status">
              <Text class="text-sm text-muted-foreground">{saved()}</Text>
            </View>
          </If>
          <View class="flex flex-row justify-end">
            <Button
              testID="screenshot-save"
              disabled={busy()}
              onPress={() => void save()}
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
      </If>
    </View>
  );
}
