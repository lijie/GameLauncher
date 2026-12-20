import { colorScheme, host, mount, reduceMotion, setColorScheme, setTheme, signal, Text, View } from "nsh";
import { Button, Scrollbar } from "nsh/base";
import { Window } from "nsh/desktop";
import { SettingsPage } from "../src/settings";
import { qingyaosuyueSkin } from "../src/skins/qingyaosuyue";
import { createBackdropMotionController, motionPaused, restoreMotionPreference } from "../src/skins/motion-controller";
import { SurfaceContext, useSurfaceMode } from "../src/skins";
import {
  activeSkin,
  bindThemeLogger,
  chooseTheme,
  configureThemeRuntimeForTest,
  resetThemeForTest,
  restoreTheme,
  themeChoice,
} from "../src/theme";
import type { CoversApi } from "../src/covers-api";
import type { SavesApi } from "../src/saves-api";
import type { UpdatesController } from "../src/updates";

const fakeLogs = signal<string[]>([]);
const shaderFailed = signal(false);
const simulatedShadersAvailable = signal(true);
const schemeApplied = signal("system");
const scrollbarApplied = signal("null");

const recordLog = async (level: string, message: string) => {
  fakeLogs.update((list) => [...list, `${level}:${message}`]);
};

if (host.params.injectSetThemeError === true) {
  configureThemeRuntimeForTest({
    setTheme: (theme) => {
      if (theme !== null) throw new TypeError("simulated setTheme failure");
      setTheme(null);
    },
    setColorScheme: (scheme) => {
      schemeApplied.set(scheme);
      setColorScheme(scheme);
    },
    setScrollbarTheme: (theme) => {
      scrollbarApplied.set(theme ? "themed" : "null");
      Scrollbar.setTheme(theme);
    },
    logger: recordLog,
  });
} else {
  bindThemeLogger(recordLog);
}

void restoreTheme();
void restoreMotionPreference();

const fakeSavesApi = {
  driveSettings: async () => ({ root: "", confirmed: true, available: false }),
  saveDriveRoot: async () => ({ warnings: [] }),
  driveSync: async () => ({ warnings: [] }),
  saveStatus: async () => ({ has_local: false, has_cloud: false, can_share: false, versions: [], heads: [] }),
  saveBackup: async () => undefined,
  saveRestore: async () => undefined,
  choosePath: async () => null,
  screenshotSettings: async () => ({ folder: "", shortcut: null }),
  saveScreenshotSettings: async () => ({ folder: "", shortcut: null }),
  openScreenshots: async () => undefined,
} as unknown as SavesApi;

const fakeCoversApi = {
  coverSettings: async () => ({ configured: false, masked_key: null }),
  saveCoverKey: async () => undefined,
  clearCoverKey: async () => undefined,
  coverSearch: async () => [],
  coverApply: async () => undefined,
  coverImage: async () => null,
  coverCandidates: async () => [],
} as unknown as CoversApi;

const fakeUpdates: UpdatesController = {
  version: () => "0.6.0",
  enabled: () => false,
  automatic: () => false,
  status: () => "",
  notice: () => "",
  checking: () => false,
  progress: () => 0,
  ready: () => null,
  installing: () => false,
  logLevel: () => "info",
  logFolder: () => "",
  start: async () => undefined,
  touch: () => undefined,
  setAutomatic: () => undefined,
  setVerbose: async () => undefined,
  openLogs: async () => undefined,
  openReleasePage: async () => undefined,
  check: async () => undefined,
  installNow: async () => undefined,
  dismissNotice: () => undefined,
};

function SurfaceProbe() {
  const mode = () => useSurfaceMode();
  return (
    <View testID="probe-surface-mode">
      <Text>{mode()}</Text>
    </View>
  );
}

function HarnessApp() {
  const motion = createBackdropMotionController({
    skinHasAnimatedBackdrop: () => activeSkin()?.hasAnimatedBackdrop ?? false,
    windowState: () => ({ focused: true, minimized: false, visible: true }),
    reduceMotion,
    userPaused: motionPaused,
    shadersAvailable: simulatedShadersAvailable,
    shaderFailed,
    logger: { uiLog: recordLog },
  });

  const surfaceMode = () => (motion.renderMode() === "shader" ? "glass" : "solid");

  return (
    <Window id="main" title="Skins Test Harness" defaultSize={{ width: 960, height: 760 }}>
      <SurfaceContext.Provider value={surfaceMode}>
        <View
          testID="skins-harness-root"
          class="flex flex-1 flex-col min-h-0 bg-md-sys-color-background text-foreground"
          style={{ position: "relative" }}
        >
          <If when={activeSkin()?.id === "qingyaosuyue"}>
            {qingyaosuyueSkin.ornaments.backdrop?.({
              paused: () => !motion.shouldAnimate(),
              renderMode: () => (motion.renderMode() === "shader" ? "shader" : "static"),
              onShaderError: (msg) => {
                shaderFailed.set(true);
                void recordLog("error", msg);
              },
            })}
          </If>

          <View class="flex flex-row flex-wrap items-center gap-2 px-4 pt-3" style={{ zIndex: 2 }}>
            <View testID="probe-theme-choice"><Text>{themeChoice()}</Text></View>
            <View testID="probe-active-skin"><Text>{activeSkin()?.id ?? "none"}</Text></View>
            <View testID="probe-color-scheme"><Text>{colorScheme()}</Text></View>
            <View testID="probe-scheme-applied"><Text>{schemeApplied()}</Text></View>
            <View testID="probe-scrollbar-applied"><Text>{scrollbarApplied()}</Text></View>
            <View testID="probe-render-mode"><Text>{motion.renderMode()}</Text></View>
            <SurfaceProbe />
            <View testID="probe-logs"><Text>{fakeLogs().join(" | ")}</Text></View>
            <Button
              testID="simulate-shader-error"
              onPress={() => shaderFailed.set(true)}
              class="h-7 rounded-full border border-border px-2 text-xs"
            >
              触发 Shader 错误
            </Button>
            <Button
              testID="simulate-no-shaders"
              onPress={() => simulatedShadersAvailable.set(false)}
              class="h-7 rounded-full border border-border px-2 text-xs"
            >
              关闭 shadersAvailable
            </Button>
            <Button
              testID="harness-reset-theme"
              onPress={() => {
                shaderFailed.set(false);
                simulatedShadersAvailable.set(true);
                resetThemeForTest();
                chooseTheme("system");
              }}
              class="h-7 rounded-full border border-border px-2 text-xs"
            >
              重置
            </Button>
          </View>

          <View class="flex flex-1 flex-col min-h-0" style={{ zIndex: 1 }}>
            <SettingsPage
              page="settings"
              onPage={() => undefined}
              savesApi={fakeSavesApi}
              coversApi={fakeCoversApi}
              updates={fakeUpdates}
            />
          </View>
        </View>
      </SurfaceContext.Provider>
    </Window>
  );
}

mount(() => <HarnessApp />);
