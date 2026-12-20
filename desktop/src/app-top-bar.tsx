import { Text, View, type ImageAsset, type JSX } from "nsh";
import { Button, TitleBar } from "nsh/base";
import type { WindowControl } from "nsh/desktop";
import { Icon, icons } from "./icons";
import { useSurfaceMode } from "./skins";
import { activeSkin } from "./theme";

/** A page of the main window, chosen in the top app bar. */
export type Page = "library" | "cheats" | "settings";

const pages: { page: Page; label: string; icon: ImageAsset }[] = [
  { page: "library", label: "游戏库", icon: icons.sportsEsports },
  { page: "cheats", label: "金手指", icon: icons.autoFixHigh },
  { page: "settings", label: "设置", icon: icons.settings },
];

function WindowButton(props: { control: WindowControl; label: string; icon: ImageAsset }) {
  return (
    <View
      desktop={{ windowControl: props.control }}
      accessibilityLabel={props.label}
      class="h-8 w-8 items-center justify-center rounded-full hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
    >
      <Icon src={props.icon} class="h-4 w-4 tint-md-sys-color-on-surface-variant" />
    </View>
  );
}

/**
 * The floating pill top app bar (Material 3): the draggable window bar with the app title, the page
 * pills, the page's actions and the window controls. Pages render it as their first row.
 */
export function AppTopBar(props: {
  title: string;
  page?: Page;
  onPage?: (page: Page) => void;
  /** The page's actions, between the title/navigation and the window controls. */
  children?: JSX.Element;
}) {
  const selected = (item: Page) => props.page === item;
  const barRecipe = () => activeSkin()?.recipes.topBar(useSurfaceMode()) ?? null;
  const titleRecipe = () => activeSkin()?.recipes.displayTitle() ?? null;
  const ornament = () => activeSkin()?.ornaments.topBarOrnament ?? null;
  return (
    <TitleBar
      testID="titlebar"
      class={
        barRecipe()
          ? ["relative h-16 w-full shrink-0 flex-row items-center gap-3 rounded-full px-6", barRecipe()!.class]
              .filter(Boolean)
              .join(" ")
          : "relative h-16 w-full shrink-0 flex-row items-center gap-3 rounded-full border border-md-sys-color-outline-variant bg-md-sys-color-panel px-6"
      }
      style={barRecipe()?.style}
      hoverStyle={barRecipe()?.hoverStyle}
      activeStyle={barRecipe()?.activeStyle}
      focusStyle={barRecipe()?.focusStyle}
      focusVisibleStyle={barRecipe()?.focusVisibleStyle}
      disabledStyle={barRecipe()?.disabledStyle}
    >
      <If when={ornament()}>{(render) => render()()}</If>
      <View class="flex flex-col justify-center">
        <Text class="text-[11px] font-medium leading-none text-md-sys-color-on-surface-variant">游戏启动器</Text>
        <Text
          class={[
            "mt-0.5 text-[22px] font-semibold leading-tight tracking-tight text-md-sys-color-on-surface",
            titleRecipe()?.class,
          ]
            .filter(Boolean)
            .join(" ")}
          style={titleRecipe()?.style}
        >
          {props.title}
        </Text>
      </View>
      <If when={props.page !== undefined && props.onPage !== undefined}>
        <View class="ml-2 flex flex-row items-center gap-1 rounded-full border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low p-1">
          {pages.map((item) => (
            <Button
              testID={"nav-" + item.page}
              selected={selected(item.page)}
              accessibilityLabel={item.label}
              onPress={() => props.onPage?.(item.page)}
              class={
                "h-9 flex-row items-center gap-1.5 rounded-full px-3.5 " +
                (selected(item.page)
                  ? "bg-md-sys-color-secondary-container"
                  : "hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12")
              }
            >
              <Icon
                src={item.icon}
                class={
                  "h-[18px] w-[18px] " +
                  (selected(item.page)
                    ? "tint-md-sys-color-on-secondary-container"
                    : "tint-md-sys-color-on-surface-variant")
                }
              />
              <Text
                class={
                  "text-sm font-medium " +
                  (selected(item.page)
                    ? "text-md-sys-color-on-secondary-container"
                    : "text-md-sys-color-on-surface-variant")
                }
              >
                {item.label}
              </Text>
            </Button>
          ))}
        </View>
      </If>
      <View class="flex-1" />
      {props.children}
      <View class="ml-1 flex flex-row items-center gap-1">
        <WindowButton control="minimize" label="最小化" icon={icons.remove} />
        <WindowButton control="maximize" label="最大化" icon={icons.cropSquare} />
        <WindowButton control="close" label="关闭" icon={icons.close} />
      </View>
    </TitleBar>
  );
}
