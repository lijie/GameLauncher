import { linkedSignal, reduceMotion, shadersAvailable, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { CheatsPage } from "./cheats";
import type { CheatsApi } from "./cheats-api";
import type { CoversApi } from "./covers-api";
import type { GuideApi } from "./guide-api";
import { LibraryPage } from "./library";
import type { LibraryApi } from "./library-api";
import type { LogsApi } from "./logs-api";
import type { ReferenceController } from "./reference-controller";
import type { SavesApi } from "./saves-api";
import { SettingsPage } from "./settings";
import { SurfaceContext } from "./skins";
import { createBackdropMotionController, motionPaused } from "./skins/motion-controller";
import { activeSkin } from "./theme";
import { nativeUpdates, type UpdatesController } from "./updates";
import type { Page } from "./app-top-bar";

export type { Page } from "./app-top-bar";

/** The pages' core interfaces; the native modules unless a test passes stand-ins. */
export interface ShellApis {
  library?: LibraryApi;
  cheats?: CheatsApi;
  saves?: SavesApi;
  covers?: CoversApi;
  guide?: GuideApi;
}

/** The main window's content: the page chosen in its top app bar. */
export function Shell(props: {
  reference: ReferenceController;
  updates?: UpdatesController;
  apis?: ShellApis;
  openGuide?: (gameId: number) => void;
  guideRevision?: () => number;
  /** Optional injected UI logger for backdrop motion edge logs (never calls `nativeDesktop()` here). */
  motionLogger?: Pick<LogsApi, "uiLog"> | null;
}) {
  const reference = props.reference;
  const updates = props.updates ?? nativeUpdates();
  const apis = props.apis ?? {};
  const openGuide = props.openGuide ?? (() => {});
  const guideRevision = props.guideRevision ?? (() => 0);
  const page = signal<Page>("library");
  // The game the cheats page opens focused on (from the library's cheat menu).
  const cheatGame = signal<number | null>(null);

  // Automatically resets to false when the active skin changes.
  const shaderFailed = linkedSignal(() => {
    activeSkin()?.id;
    return false;
  });

  const motion = createBackdropMotionController({
    skinHasAnimatedBackdrop: () => activeSkin()?.hasAnimatedBackdrop ?? false,
    windowState: () => Window.get("main")?.state() ?? null,
    reduceMotion,
    userPaused: motionPaused,
    shadersAvailable,
    shaderFailed,
    logger: props.motionLogger ?? null,
  });

  const surfaceMode = () => (motion.renderMode() === "shader" ? "glass" : "solid");
  const backdropOrnament = () => activeSkin()?.ornaments.backdrop ?? null;
  const noticeRecipe = () => activeSkin()?.recipes.plaque(surfaceMode()) ?? null;

  const onShaderError = (msg: string) => {
    shaderFailed.set(true);
    if (props.motionLogger) {
      void props.motionLogger.uiLog("error", `skins: shader onError: ${msg}`).catch(() => undefined);
    }
  };

  const changePage = (next: Page) => {
    if (next === "cheats") cheatGame.set(null);
    page.set(next);
  };
  const openCheats = (gameId: number) => {
    cheatGame.set(gameId);
    page.set("cheats");
  };
  return (
    <SurfaceContext.Provider value={surfaceMode}>
      <View
        testID="shell"
        desktop={{ windowDrag: true }}
        class="flex flex-1 flex-col min-h-0 bg-md-sys-color-background text-foreground"
        style={{ position: "relative" }}
        onMouseMove={() => updates.touch()}
        onPressDown={() => updates.touch()}
        onKeyDown={() => updates.touch()}
      >
        <If
          when={backdropOrnament()}
          else={
            <View
              class="bg-linear-to-br from-md-sys-color-background-start to-md-sys-color-background-end"
              style={{
                position: "absolute",
                top: 0,
                left: 0,
                width: "100%",
                height: "100%",
                pointerEvents: "none",
                zIndex: 0,
              }}
            />
          }
        >
          {(renderBackdrop) =>
            renderBackdrop()({
              paused: () => !motion.shouldAnimate(),
              renderMode: () => (motion.renderMode() === "shader" ? "shader" : "static"),
              onShaderError,
            })
          }
        </If>
        <View class="flex flex-1 flex-col min-h-0" style={{ zIndex: 1 }}>
          {/* Kept mounted while another page shows, so search, selection and the carousel's
              scroll position are still there when coming back from the cheats page. */}
          <View
            class="flex flex-1 flex-col min-h-0"
            style={{ display: page() === "library" ? "flex" : "none" }}
          >
            <LibraryPage
              page={page()}
              onPage={changePage}
              api={apis.library}
              cheatsApi={apis.cheats}
              savesApi={apis.saves}
              coversApi={apis.covers}
              onOpenCheats={openCheats}
              onOpenReference={(gameId) => reference.openFor(gameId)}
              onFollowReference={(gameId) => reference.follow(gameId)}
              onOpenGuide={openGuide}
              guideRevision={guideRevision}
            />
          </View>
          <If when={page() === "cheats"}>
            <CheatsPage
              page={page()}
              onPage={changePage}
              api={apis.cheats}
              initialGame={cheatGame()}
              onOpenReference={(gameId) => reference.openFor(gameId)}
            />
          </If>
          <If when={page() === "settings"}>
            <SettingsPage
              page={page()}
              onPage={changePage}
              savesApi={apis.saves}
              coversApi={apis.covers}
              updates={updates}
            />
          </If>
        </View>
        <If when={updates.notice() !== "" && page() !== "settings"}>
          <View testID="update-notice-bar" class="px-8 pb-5" style={{ zIndex: 1 }}>
            <Button
              testID="update-notice"
              onPress={() => {
                updates.dismissNotice();
                page.set("settings");
              }}
              class={
                noticeRecipe()
                  ? [
                      "min-h-11 flex-row items-center rounded-2xl px-5 hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12",
                      noticeRecipe()!.class,
                    ]
                      .filter(Boolean)
                      .join(" ")
                  : "min-h-11 flex-row items-center rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-panel px-5 hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
              }
              style={noticeRecipe()?.style}
              hoverStyle={noticeRecipe()?.hoverStyle}
              activeStyle={noticeRecipe()?.activeStyle}
              focusStyle={noticeRecipe()?.focusStyle}
              focusVisibleStyle={noticeRecipe()?.focusVisibleStyle}
              disabledStyle={noticeRecipe()?.disabledStyle}
            >
              <Text class="text-sm text-md-sys-color-on-surface">{updates.notice()}</Text>
            </Button>
          </View>
        </If>
      </View>
    </SurfaceContext.Provider>
  );
}
