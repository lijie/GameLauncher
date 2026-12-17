import { host, mount, View } from "nsh";
import { LibraryPage } from "../src/library";
import { createFakeLibraryApi, type FakeLibraryConfig } from "./fake-library";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeLibrary ?? {}) as FakeLibraryConfig;
const api = createFakeLibraryApi(config);

mount(() => (
  <View class="flex flex-1 flex-col bg-background text-foreground">
    <LibraryPage api={api} />
  </View>
));
