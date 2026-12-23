import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import type { Page } from "../src/app-top-bar";
import { LibraryPage } from "../src/library";
import { createFakeCheatsApi, type FakeCheatsConfig } from "./fake-cheats";
import { createFakeCoversApi, type FakeCoversConfig } from "./fake-covers";
import { createFakeLibraryApi, type FakeLibraryConfig } from "./fake-library";
import { createFakeSavesApi, type FakeSavesConfig } from "./fake-saves";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeLibrary ?? {}) as FakeLibraryConfig;
const api = createFakeLibraryApi(config);
const cheatConfig = (host.params.fakeCheats ?? {}) as FakeCheatsConfig;
const cheatsApi = createFakeCheatsApi(cheatConfig);
const savesConfig = (host.params.fakeSaves ?? {}) as FakeSavesConfig;
const savesApi = createFakeSavesApi(savesConfig);
const coversConfig = (host.params.fakeCovers ?? {}) as FakeCoversConfig;
const coversApi = createFakeCoversApi(coversConfig);
const openedCheats = signal("");
const followedReference = signal("");
const page = signal<Page | undefined>(undefined);

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <LibraryPage
      page={page()}
      api={api}
      cheatsApi={cheatsApi}
      savesApi={savesApi}
      coversApi={coversApi}
      onOpenCheats={(id) => openedCheats.set(String(id))}
      onFollowReference={async (id) => followedReference.set(String(id))}
    />
    <View testID="opened-cheats">
      <Text>{openedCheats()}</Text>
    </View>
    <View testID="followed-reference">
      <Text>{followedReference()}</Text>
    </View>
    <Button testID="release-library-plan" onPress={() => api.releaseCheatPlan()}>
      <Text>release-plan</Text>
    </Button>
    <Button testID="release-like" onPress={() => api.releaseLike()}>
      <Text>release-like</Text>
    </Button>
    <Button testID="test-leave-library" onPress={() => page.set("cheats")}>
      <Text>leave-library</Text>
    </Button>
    <Button testID="test-return-library" onPress={() => page.set("library")}>
      <Text>return-library</Text>
    </Button>
    <Button testID="test-grant-cheat-1" onPress={() => api.setHasCheats(1, true)}>
      <Text>grant-cheat-1</Text>
    </Button>
    <View testID="saves-calls">
      <Text>{savesApi.calls()}</Text>
    </View>
    <View testID="covers-calls">
      <Text>{coversApi.calls()}</Text>
    </View>
    <View testID="library-calls">
      <Text>{api.calls()}</Text>
    </View>
  </View>
));
