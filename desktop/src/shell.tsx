import { signal, Text, View } from "nsh";
import { Button, Tab, Tabs, TitleBar } from "nsh/base";
import type { WindowControl } from "nsh/desktop";
import { CheatsPage } from "./cheats";
import type { CheatsApi } from "./cheats-api";
import type { CoversApi } from "./covers-api";
import { LibraryPage } from "./library";
import type { LibraryApi } from "./library-api";
import type { ReferenceController } from "./reference-controller";
import type { SavesApi } from "./saves-api";
import { SettingsPage } from "./settings";
import { nativeUpdates, type UpdatesController } from "./updates";

/** A page of the main window, chosen in the title bar. */
export type Page = "library" | "cheats" | "settings";

const pages: { page: Page; label: string }[] = [
  { page: "library", label: "游戏库" },
  { page: "cheats", label: "金手指" },
  { page: "settings", label: "设置" },
];

function WindowButton(props: { control: WindowControl; label: string; glyph: string }) {
  return (
    <View
      desktop={{ windowControl: props.control }}
      accessibilityLabel={props.label}
      class={
        "flex h-10 w-11 items-center justify-center " +
        (props.control === "close" ? "hover:bg-destructive" : "hover:bg-accent")
      }
    >
      <Text class="text-muted-foreground">{props.glyph}</Text>
    </View>
  );
}

/** The app-drawn title bar: it moves the window, and holds the page tabs and the window buttons. */
function MainTitleBar(props: { page: Page; onPage: (page: Page) => void }) {
  return (
    <TitleBar testID="titlebar" class="h-10 shrink-0 items-center gap-4 border-b border-border bg-card pl-3">
      <Text class="text-sm font-medium text-foreground">游戏启动器</Text>
      <Tabs
        orientation="horizontal"
        accessibilityLabel="页面"
        class="flex flex-row gap-1"
        indicatorClass="bottom-0 h-[2px] mx-2 bg-primary"
      >
        {pages.map(({ page, label }) => (
          <Tab
            testID={"nav-" + page}
            selected={props.page === page}
            onPress={() => props.onPage(page)}
            class="h-10 justify-center px-3 rounded-md hover:bg-accent"
          >
            <Text class={"text-sm " + (props.page === page ? "text-foreground" : "text-muted-foreground")}>
              {label}
            </Text>
          </Tab>
        ))}
      </Tabs>
      <View class="flex-1" />
      <WindowButton control="minimize" label="最小化" glyph="─" />
      <WindowButton control="maximize" label="最大化" glyph="□" />
      <WindowButton control="close" label="关闭" glyph="✕" />
    </TitleBar>
  );
}

/** The pages' core interfaces; the native modules unless a test passes stand-ins. */
export interface ShellApis {
  library?: LibraryApi;
  cheats?: CheatsApi;
  saves?: SavesApi;
  covers?: CoversApi;
}

/** The main window's content: the title bar over the page chosen in it. */
export function Shell(props: {
  reference: ReferenceController;
  updates?: UpdatesController;
  apis?: ShellApis;
}) {
  const reference = props.reference;
  const updates = props.updates ?? nativeUpdates();
  const apis = props.apis ?? {};
  const page = signal<Page>("library");
  // The game the cheats page opens focused on (from the library's cheat menu).
  const cheatGame = signal<number | null>(null);
  const changePage = (next: Page) => {
    if (next === "cheats") cheatGame.set(null);
    page.set(next);
  };
  const openCheats = (gameId: number) => {
    cheatGame.set(gameId);
    page.set("cheats");
  };
  return (
    <View
      testID="shell"
      class="flex flex-1 flex-col bg-background text-foreground"
      onMouseMove={() => updates.touch()}
      onPressDown={() => updates.touch()}
      onKeyDown={() => updates.touch()}
    >
      <MainTitleBar page={page()} onPage={changePage} />
      <If when={page() === "library"}>
        <LibraryPage
          api={apis.library}
          cheatsApi={apis.cheats}
          savesApi={apis.saves}
          coversApi={apis.covers}
          onOpenCheats={openCheats}
          onOpenReference={(gameId) => reference.openFor(gameId)}
          onFollowReference={(gameId) => reference.follow(gameId)}
        />
      </If>
      <If when={page() === "cheats"}>
        <CheatsPage
          api={apis.cheats}
          initialGame={cheatGame()}
          onOpenReference={(gameId) => reference.openFor(gameId)}
        />
      </If>
      <If when={page() === "settings"}>
        <SettingsPage savesApi={apis.saves} coversApi={apis.covers} updates={updates} />
      </If>
      <If when={updates.notice() !== "" && page() !== "settings"}>
        <View testID="update-notice-bar" class="border-t border-border bg-card px-4 py-2">
          <Button
            testID="update-notice"
            onPress={() => {
              updates.dismissNotice();
              page.set("settings");
            }}
            class="items-start justify-start rounded-md px-2 py-1 text-left hover:bg-accent"
          >
            <Text class="text-sm text-foreground">{updates.notice()}</Text>
          </Button>
        </View>
      </If>
    </View>
  );
}
