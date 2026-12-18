import { mount } from "nsh";
import { Application } from "nsh/desktop";
import { Shell } from "./src/shell";
import { MainWindow } from "./src/main-window";
import { restoreTheme } from "./src/theme";
import { nativeUpdates } from "./src/updates";
import { nativeReference } from "./src/reference-controller";
import { ReferenceScene } from "./src/reference-window";
import { nativeDesktop } from "./src/desktop-client";

// Open the native core first: the launcher lock and the updater's trial check happen before the
// window exists, as the Tauri shell did in its `main`.
nativeDesktop();

void restoreTheme();

const reference = nativeReference();
// Register the saved global toggle key once at launch, even while the window is hidden.
void reference.start();

// Check for updates automatically at launch when the player left that on.
const updates = nativeUpdates();
void updates.start();

mount(() => (
  <>
    <MainWindow
      onOpenChange={(event) => {
        // Closing the launcher ends the app, as the Tauri shell did; the reference window never
        // keeps it running on its own.
        if (!event.open) Application.quit();
      }}
    >
      <Shell reference={reference} updates={updates} />
    </MainWindow>
    <ReferenceScene controller={reference} />
  </>
));
