import { host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import { Window } from "nsh/desktop";
import { createReferenceController } from "../src/reference-controller";
import { ReferenceScene } from "../src/reference-window";
import { restoreTheme } from "../src/theme";
import { createFakeReferenceApi, createFakeShortcuts, type FakeReferenceConfig } from "./fake-reference";

// Only the test harness reads these: the app itself never looks at host.params.
const config = (host.params.fakeReference ?? {}) as FakeReferenceConfig;
const api = createFakeReferenceApi(config);
const shortcuts = createFakeShortcuts(config);
const controller = createReferenceController(api, shortcuts);

const opened = signal("");

void restoreTheme();
void controller.start();

function report(action: Promise<void>): void {
  void action.then(
    () => opened.set("ok"),
    (error: unknown) => opened.set("error:" + String(error)),
  );
}

mount(() => (
  <>
    <Window id="main" title="测试" defaultSize={{ width: 900, height: 600 }}>
      <View class="flex flex-1 flex-col gap-2 bg-background p-4 text-foreground">
        <View class="flex flex-row flex-wrap gap-2">
          <Button testID="main-open-1" onPress={() => report(controller.openFor(1))}>
            打开速查 1
          </Button>
          <Button testID="main-open-2" onPress={() => report(controller.openFor(2))}>
            打开速查 2
          </Button>
          <Button testID="main-open-3" onPress={() => report(controller.openFor(3))}>
            打开速查 3
          </Button>
          <Button testID="main-follow-2" onPress={() => report(controller.follow(2))}>
            跟随 2
          </Button>
          <Button testID="main-toggle" onPress={() => report(controller.toggle())}>
            切换
          </Button>
          <Button testID="main-shortcut-press" onPress={() => shortcuts.press()}>
            按切换键
          </Button>
          <Button testID="main-release-state" onPress={() => api.releaseState()}>
            完成读取状态
          </Button>
        </View>
        <View testID="main-layout">
          <Text>{JSON.stringify(controller.layout())}</Text>
        </View>
        <View testID="main-registered">
          <Text>{shortcuts.joined()}</Text>
        </View>
        <View testID="main-toggle-key-error">
          <Text>{controller.toggleKeyError() ?? ""}</Text>
        </View>
        <View testID="main-open-state">
          <Text>{controller.open() ? "open" : "closed"}</Text>
        </View>
        <View testID="main-calls">
          <Text>{api.calls()}</Text>
        </View>
      </View>
    </Window>
    <ReferenceScene controller={controller} />
  </>
));
