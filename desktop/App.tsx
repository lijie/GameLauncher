import { mount, signal } from "nsh";
import { Application, Window } from "nsh/desktop";
import { Shell } from "./src/shell";
import { MainWindow } from "./src/main-window";
import { bindThemeLogger, restoreTheme } from "./src/theme";
import { restoreMotionPreference } from "./src/skins/motion-controller";
import { nativeUpdates } from "./src/updates";
import { nativeReference } from "./src/reference-controller";
import { ReferenceScene } from "./src/reference-window";
import { nativeGuideApi } from "./src/guide-api";
import { GuideScene } from "./src/guide-window";
import { nativeDesktop } from "./src/desktop-client";
import { nativeLogsApi } from "./src/logs-api";

// Open the native core first: the launcher lock and the updater's trial check happen before the
// window exists, as the Tauri shell did in its `main`.
nativeDesktop();

const logsApi = nativeLogsApi();
bindThemeLogger(logsApi.uiLog);

void restoreTheme();
void restoreMotionPreference();

const reference = nativeReference();
// Register the saved global toggle key once at launch, even while the window is hidden.
void reference.start();

// Check for updates automatically at launch when the player left that on.
const updates = nativeUpdates();
void updates.start();

const guideApi = nativeGuideApi();
const guideGameId = signal<number | null>(null);
const guideRevision = signal(0);
const openGuide = (id: number) => {
  guideGameId.set(id);
  Window.get("guide")?.focus();
};

mount(() => (
  <>
    <MainWindow
      onOpenChange={(event) => {
        // Closing the launcher ends the app, as the Tauri shell did; the reference window never
        // keeps it running on its own.
        if (!event.open) Application.quit();
      }}
    >
      <Shell
        reference={reference}
        updates={updates}
        apis={{ guide: guideApi }}
        openGuide={openGuide}
        guideRevision={guideRevision}
        motionLogger={logsApi}
      />
    </MainWindow>
    <ReferenceScene controller={reference} />
    <GuideScene
      gameId={guideGameId}
      onClose={() => guideGameId.set(null)}
      onProgressChanged={() => guideRevision.update((n) => n + 1)}
      api={guideApi}
    />
  </>
));
