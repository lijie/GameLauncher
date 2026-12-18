import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { appIsBusy, setActivity } from "../src/activity";
import { SettingsPage } from "../src/settings";
import { createUpdatesController } from "../src/updates";
import { createFakeCoversApi, type FakeCoversConfig } from "./fake-covers";
import { createFakeSavesApi, type FakeSavesConfig } from "./fake-saves";
import { createFakeUpdatesApis, type FakeUpdatesConfig } from "./fake-updates";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeSaves ?? {}) as FakeSavesConfig;
const api = createFakeSavesApi(config);
const coversConfig = (host.params.fakeCovers ?? {}) as FakeCoversConfig;
const covers = createFakeCoversApi(coversConfig);
const updatesConfig = (host.params.fakeUpdates ?? {}) as FakeUpdatesConfig;
const fakes = createFakeUpdatesApis(updatesConfig);
const updates = createUpdatesController(fakes.updates, fakes.logs, { isBusy: appIsBusy });
void updates.start();

/** Simulates a running operation or dialog the updater has to wait for. */
function HoldBusy() {
  const held = signal(false);
  return (
    <Button
      testID="hold-busy"
      selected={held()}
      onPress={() => {
        const next = !held();
        held.set(next);
        setActivity("test", next);
      }}
      class="px-2 py-1"
    >
      <Text>{held() ? "busy" : "idle"}</Text>
    </Button>
  );
}

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <SettingsPage savesApi={api} coversApi={covers} updates={updates} />
    <HoldBusy />
    <View testID="saves-calls">
      <Text>{api.calls()}</Text>
    </View>
    <View testID="covers-calls">
      <Text>{covers.calls()}</Text>
    </View>
    <View testID="updates-calls">
      <Text>{fakes.calls()}</Text>
    </View>
  </View>
));
