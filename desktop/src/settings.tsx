import { Scroll, signal, Text, View } from "nsh";
import { Button, Toggle, ToggleGroup } from "nsh/base";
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
import { chooseTheme, themeChoice, type ThemeChoice } from "./theme";
import { nativeUpdates, type UpdatesController } from "./updates";

const themes: { choice: ThemeChoice; label: string }[] = [
  { choice: "light", label: "浅色" },
  { choice: "dark", label: "深色" },
  { choice: "system", label: "跟随系统" },
];

/** A settings section: a large M3 card on the panel surface. */
function SettingsCard(props: { testID?: string; title: string; children?: import("nsh").JSX.Element }) {
  return (
    <View
      testID={props.testID}
      class="flex flex-col gap-3 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-6"
    >
      <Text class="text-base font-semibold text-md-sys-color-on-surface">{props.title}</Text>
      {props.children}
    </View>
  );
}

/** The appearance choice: light, dark or the system's. */
function AppearanceSection() {
  return (
    <View class="flex flex-col gap-2">
      <Text class="text-sm text-md-sys-color-on-surface-variant">选择浅色、深色，或跟随系统的外观。</Text>
      <ToggleGroup
        axis="horizontal"
        accessibilityLabel="外观"
        class="flex flex-row self-start rounded-full border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low p-1"
      >
        {themes.map(({ choice, label }) => (
          <Toggle
            testID={"theme-" + choice}
            pressed={themeChoice() === choice}
            onChange={() => chooseTheme(choice)}
            class={
              "h-9 flex-row items-center rounded-full px-4 " +
              (themeChoice() === choice
                ? "bg-md-sys-color-secondary-container"
                : "hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12")
            }
          >
            <Text
              class={
                "text-sm font-medium " +
                (themeChoice() === choice
                  ? "text-md-sys-color-on-secondary-container"
                  : "text-md-sys-color-on-surface-variant")
              }
            >
              {label}
            </Text>
          </Toggle>
        ))}
      </ToggleGroup>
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
