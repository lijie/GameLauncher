import { host, mount, signal, Text, View } from "nsh";
import { LibraryPage } from "../src/library";
import { createFakeCheatsApi, type FakeCheatsConfig } from "./fake-cheats";
import { createFakeLibraryApi, type FakeLibraryConfig } from "./fake-library";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeLibrary ?? {}) as FakeLibraryConfig;
const api = createFakeLibraryApi(config);
const cheatConfig = (host.params.fakeCheats ?? {}) as FakeCheatsConfig;
const cheatsApi = createFakeCheatsApi(cheatConfig);
const openedCheats = signal("");
const openedReference = signal("");
const followedReference = signal("");

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <LibraryPage
      api={api}
      cheatsApi={cheatsApi}
      onOpenCheats={(id) => openedCheats.set(String(id))}
      onOpenReference={async (id) => openedReference.set(String(id))}
      onFollowReference={async (id) => followedReference.set(String(id))}
    />
    <View testID="opened-cheats">
      <Text>{openedCheats()}</Text>
    </View>
    <View testID="opened-reference">
      <Text>{openedReference()}</Text>
    </View>
    <View testID="followed-reference">
      <Text>{followedReference()}</Text>
    </View>
  </View>
));
