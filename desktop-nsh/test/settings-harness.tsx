import { host, mount, Text, View } from "nsh";
import { SettingsPage } from "../src/settings";
import { createFakeSavesApi, type FakeSavesConfig } from "./fake-saves";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeSaves ?? {}) as FakeSavesConfig;
const api = createFakeSavesApi(config);

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <SettingsPage savesApi={api} />
    <View testID="saves-calls">
      <Text>{api.calls()}</Text>
    </View>
  </View>
));
