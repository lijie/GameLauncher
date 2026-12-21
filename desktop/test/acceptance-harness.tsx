import { host, mount, Text, View } from "nsh";
import { Button } from "nsh/base";
import { appIsBusy } from "../src/activity";
import { MainWindow } from "../src/main-window";
import { createReferenceController } from "../src/reference-controller";
import { ReferenceScene } from "../src/reference-window";
import { Shell } from "../src/shell";
import { createUpdatesController } from "../src/updates";
import type { CheatPlan } from "../src/cheats-api";
import type { AcceptanceParams } from "./acceptance-config";
import { createFakeCheatsApi } from "./fake-cheats";
import { createFakeCoversApi } from "./fake-covers";
import { createFakeLibraryApi } from "./fake-library";
import { createFakeReferenceApi, createFakeShortcuts } from "./fake-reference";
import { createFakeSavesApi } from "./fake-saves";
import { createFakeUpdatesApis } from "./fake-updates";

// The whole app in one harness, as `App.tsx` mounts it: the main window with `Shell` and
// the reference overlay window. Only this test harness reads `host.params`; the app never does.
const params = host.params as unknown as AcceptanceParams;
const sharedCheatPlans: Record<string, CheatPlan> = {
  ...(params.acceptanceLibrary.cheatPlans ?? {}),
  ...(params.acceptanceCheats.cheatPlans ?? {}),
};
const libraryApi = createFakeLibraryApi(params.acceptanceLibrary, { cheatPlans: sharedCheatPlans });
const cheatsApi = createFakeCheatsApi(params.acceptanceCheats, { cheatPlans: sharedCheatPlans });
const savesApi = createFakeSavesApi(params.acceptanceSaves);
const coversApi = createFakeCoversApi(params.acceptanceCovers);
const updateFakes = createFakeUpdatesApis(params.acceptanceUpdates);
const updates = createUpdatesController(updateFakes.updates, updateFakes.logs, {
  isBusy: appIsBusy,
});
void updates.start();
const referenceApi = createFakeReferenceApi(params.acceptanceReference);
const shortcuts = createFakeShortcuts(params.acceptanceReference);
const reference = createReferenceController(referenceApi, shortcuts);
void reference.start();

mount(() => (
  <>
    <MainWindow>
      <View class="flex flex-1 flex-col bg-background text-foreground">
        <Shell
          reference={reference}
          updates={updates}
          apis={{ library: libraryApi, cheats: cheatsApi, saves: savesApi, covers: coversApi }}
        />
        {/* Acceptance probes: the fake global key and each core's call log. */}
        <View class="flex flex-row flex-wrap items-center gap-1 border-t border-border p-1">
          <Button testID="accept-toggle-key" onPress={() => shortcuts.press()} class="rounded px-1">
            <Text class="text-xs">切换键</Text>
          </Button>
          <View testID="accept-registered">
            <Text class="text-xs">{shortcuts.joined()}</Text>
          </View>
          <View testID="accept-library-calls">
            <Text class="text-xs">{libraryApi.calls()}</Text>
          </View>
          <View testID="accept-saves-calls">
            <Text class="text-xs">{savesApi.calls()}</Text>
          </View>
          <View testID="accept-updates-calls">
            <Text class="text-xs">{updateFakes.calls()}</Text>
          </View>
          <View testID="accept-reference-calls">
            <Text class="text-xs">{referenceApi.calls()}</Text>
          </View>
        </View>
      </View>
    </MainWindow>
    <ReferenceScene controller={reference} />
  </>
));
