import { reduceMotion, Scroll, signal, Text, View } from "nsh";
import { Button, Checkbox, Toggle, ToggleGroup } from "nsh/base";
import { AboutUpdatesSection } from "./about-updates";
import { AppTopBar, type Page } from "./app-top-bar";
import { CoverSettingsSection } from "./cover-settings";
import { nativeCoversApi, type CoversApi } from "./covers-api";
import { DriveSettingsDialog } from "./drive-settings";
import { errorText } from "./launch";
import { secondaryButton } from "./library-styles";
import { ScreenshotSettingsPanel } from "./screenshot-settings";
import { driveConfiguredMessage } from "./saves";
import { nativeSavesApi, type DriveSettings, type SavesApi } from "./saves-api";
import { appearanceOptions, useSurfaceMode } from "./skins";
import { motionPaused, setMotionPaused } from "./skins/motion-controller";
import { activeSkin, chooseTheme, themeChoice } from "./theme";
import { nativeUpdates, type UpdatesController } from "./updates";

/** A settings section: a large M3 card on the panel surface. */
function SettingsCard(props: { testID?: string; title: string; children?: import("nsh").JSX.Element }) {
  const plaque = () => activeSkin()?.recipes.plaque(useSurfaceMode()) ?? null;
  const titleRecipe = () => activeSkin()?.recipes.displayTitle() ?? null;
  return (
    <View
      testID={props.testID}
      class={
        plaque()
          ? ["flex flex-col gap-3 rounded-3xl p-6", plaque()!.class].filter(Boolean).join(" ")
          : "flex flex-col gap-3 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-6"
      }
      style={plaque()?.style}
      hoverStyle={plaque()?.hoverStyle}
      activeStyle={plaque()?.activeStyle}
      focusStyle={plaque()?.focusStyle}
      focusVisibleStyle={plaque()?.focusVisibleStyle}
      disabledStyle={plaque()?.disabledStyle}
    >
      <Text
        class={["text-base font-semibold text-md-sys-color-on-surface", titleRecipe()?.class]
          .filter(Boolean)
          .join(" ")}
        style={titleRecipe()?.style}
      >
        {props.title}
      </Text>
      {props.children}
    </View>
  );
}

/** The appearance choice: base light/dark/system modes alongside built-in skins. */
function AppearanceSection() {
  const hasAnimatedBackdrop = () => activeSkin()?.hasAnimatedBackdrop === true;
  const motionChecked = () => !motionPaused() && !reduceMotion();
  return (
    <View class="flex flex-col gap-3">
      <Text class="text-sm text-md-sys-color-on-surface-variant">
        选择浅色、深色、跟随系统或内置皮肤；此设置仅保存在本机，不同步。
      </Text>
      <ToggleGroup
        axis="horizontal"
        accessibilityLabel="外观"
        class="flex flex-row flex-wrap self-start gap-1.5 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low p-1.5"
      >
        {appearanceOptions.map((option) => {
          const pressed = () => themeChoice() === option.id;
          return (
            <Toggle
              testID={"theme-" + option.id}
              pressed={pressed()}
              onChange={() => chooseTheme(option.id)}
              class={
                "flex-row items-center gap-2.5 rounded-2xl px-3.5 py-2 " +
                (pressed()
                  ? "bg-md-sys-color-secondary-container"
                  : "hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12")
              }
            >
              <View class="flex flex-row overflow-hidden rounded-full border border-md-sys-color-outline-variant">
                {option.previewColors.map((hex) => (
                  <View class="h-4 w-2.5" style={{ backgroundColor: hex }} />
                ))}
              </View>
              <View class="flex flex-col items-start">
                <Text
                  class={
                    "text-sm font-medium leading-tight " +
                    (pressed()
                      ? "text-md-sys-color-on-secondary-container"
                      : "text-md-sys-color-on-surface")
                  }
                >
                  {option.label}
                </Text>
                <Text class="text-[11px] leading-tight text-md-sys-color-on-surface-variant">
                  {option.subtitle}
                </Text>
              </View>
            </Toggle>
          );
        })}
      </ToggleGroup>
      <If when={hasAnimatedBackdrop()}>
        <View class="flex flex-row flex-wrap items-center gap-3 pt-1">
          <Checkbox
            testID="skin-motion-toggle"
            checked={motionChecked()}
            disabled={reduceMotion()}
            onChange={(event) => setMotionPaused(!event.checked)}
            class="flex-row items-center gap-2 disabled:opacity-60"
            indicatorClass="h-4 w-4 items-center justify-center rounded border border-md-sys-color-outline bg-md-sys-color-card-selected checked:border-md-sys-color-primary checked:bg-md-sys-color-primary"
            indicator={
              <If when={motionChecked()}>
                <Text class="text-[10px] font-bold text-md-sys-color-on-primary">✓</Text>
              </If>
            }
          >
            <Text class="text-sm text-md-sys-color-on-surface">启用背景动效</Text>
          </Checkbox>
          <If when={reduceMotion()}>
            <Text
              testID="skin-motion-reduce-note"
              class="text-xs text-md-sys-color-on-surface-variant"
            >
              已随系统「减弱动态效果」设置暂停
            </Text>
          </If>
        </View>
      </If>
    </View>
  );
}

/** The cloud drive entry: opens the Drive settings dialog and reports what it did. */
function DriveSection(props: { api: SavesApi }) {
  const dialog = signal<DriveSettings | null>(null);
  const status = signal("");

  async function open(): Promise<void> {
    try {
      const settings = await props.api.driveSettings();
      dialog.set(settings);
    } catch (error) {
      status.set("无法读取 Drive 设置 · " + errorText(error));
    }
  }

  return (
    <View testID="drive-settings-section" class="flex flex-col gap-2">
      <Text class="text-sm text-muted-foreground">
        游戏库和存档放在「我的云端硬盘」下的 GameLauncher 文件夹。
      </Text>
      <View class="flex flex-row items-center gap-2">
        <Button testID="drive-settings" onPress={() => void open()} class={secondaryButton}>
          Drive 设置
        </Button>
      </View>
      <If when={status() !== ""}>
        <View testID="drive-status" role="status">
          <Text class="text-sm text-muted-foreground">{status()}</Text>
        </View>
      </If>
      <If when={dialog()}>
        {(settings) => (
          <DriveSettingsDialog
            api={props.api}
            settings={settings()}
            onClose={() => dialog.set(null)}
            onConfigured={(root, warnings) => {
              dialog.set(null);
              status.set(driveConfiguredMessage(root) + warnings.join("。"));
            }}
          />
        )}
      </If>
    </View>
  );
}

/** The settings page: appearance, online covers, screenshots, cloud sync and about/updates. */
export function SettingsPage(props: {
  page?: Page;
  onPage?: (page: Page) => void;
  savesApi?: SavesApi;
  coversApi?: CoversApi;
  updates?: UpdatesController;
}) {
  const saves = props.savesApi ?? nativeSavesApi();
  const covers = props.coversApi ?? nativeCoversApi();
  const updates = props.updates ?? nativeUpdates();
  return (
    <View testID="page-settings" class="flex flex-1 flex-col min-h-0 gap-5 px-8 py-6">
      <AppTopBar title="设置" page={props.page} onPage={props.onPage} />
      <Scroll class="flex-1 min-h-0" contentClass="flex flex-col gap-4 pb-2">
        <SettingsCard title="外观">
          <AppearanceSection />
        </SettingsCard>
        <SettingsCard testID="settings-covers" title="在线封面">
          <CoverSettingsSection api={covers} />
        </SettingsCard>
        <SettingsCard testID="settings-screenshots" title="截图">
          <ScreenshotSettingsPanel api={saves} />
        </SettingsCard>
        <SettingsCard testID="settings-drive" title="云同步">
          <DriveSection api={saves} />
        </SettingsCard>
        <SettingsCard testID="settings-updates" title="关于与更新">
          <AboutUpdatesSection updates={updates} />
        </SettingsCard>
      </Scroll>
    </View>
  );
}
