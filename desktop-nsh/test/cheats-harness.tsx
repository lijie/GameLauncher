import { host, mount, View } from "nsh";
import { CheatsPage } from "../src/cheats";
import { createFakeCheatsApi, type FakeCheatsConfig } from "./fake-cheats";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeCheats ?? {}) as FakeCheatsConfig;
const initialGame = typeof host.params.initialGame === "number" ? host.params.initialGame : null;
const api = createFakeCheatsApi(config);

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <CheatsPage api={api} initialGame={initialGame} />
  </View>
));
