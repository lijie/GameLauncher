import { signal, Text, View, type JSX } from "nsh";
import { Tab, Tabs, TitleBar } from "nsh/base";
import type { WindowControl } from "nsh/desktop";
import { SettingsPage } from "./settings";

/** A page of the main window, chosen in the title bar. */
export type Page = "library" | "cheats" | "settings";

function Placeholder(props: { page: Page; title: string }) {
  return (
    <View testID={"page-" + props.page} class="flex flex-1 items-center justify-center">
      <Text class="text-muted-foreground">{props.title}</Text>
    </View>
  );
}

/** Each page's tab label and content; the library and cheats pages arrive with their tickets. */
const pages: { page: Page; label: string; content: () => JSX.Element }[] = [
  { page: "library", label: "游戏库", content: () => <Placeholder page="library" title="游戏库" /> },
  { page: "cheats", label: "金手指", content: () => <Placeholder page="cheats" title="金手指" /> },
  { page: "settings", label: "设置", content: () => <SettingsPage /> },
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

/** The main window's content: the title bar over the page chosen in it. */
export function Shell() {
  const page = signal<Page>("library");
  return (
    <View testID="shell" class="flex flex-1 flex-col bg-background text-foreground">
      <MainTitleBar page={page()} onPage={page.set} />
      {pages.find((entry) => entry.page === page())!.content()}
    </View>
  );
}
