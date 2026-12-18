import { host, mount, signal, Text, View } from "nsh";
import { CheatsPage } from "../src/cheats";
import { createFakeCheatsApi, type FakeCheatsConfig } from "./fake-cheats";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeCheats ?? {}) as FakeCheatsConfig;
const initialGame = typeof host.params.initialGame === "number" ? host.params.initialGame : null;
const api = createFakeCheatsApi(config);

const openedReference = signal("");
const openError = typeof host.params.openReferenceError === "string" ? host.params.openReferenceError : "";

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <CheatsPage
      api={api}
      initialGame={initialGame}
      onOpenReference={async (id) => {
        if (openError) throw openError;
        openedReference.set(String(id));
      }}
    />
    <View testID="opened-reference">
      <Text>{openedReference()}</Text>
    </View>
  </View>
));
