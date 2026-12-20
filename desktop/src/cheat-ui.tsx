import { signal, Text, View, type JSX } from "nsh";
import { AlertDialog, Button, Select } from "nsh/base";
import { secondaryButton } from "./library-styles";
import { useSurfaceMode, type SkinRecipe } from "./skins";
import { activeSkin } from "./theme";

/** Class strings the cheat page's cards, chips and inputs share (Material 3). */
export const cardClass =
  "flex flex-col gap-3 rounded-3xl border border-md-sys-color-outline-variant bg-md-sys-color-panel p-5";

/** Reactive card/plaque recipe following the active skin and `SurfaceContext` (call inside JSX props). */
export function cardRecipe(extra?: string): SkinRecipe {
  const skin = activeSkin();
  if (!skin) {
    return { class: extra ? `${cardClass} ${extra}` : cardClass };
  }
  const mode = useSurfaceMode();
  const base = skin.recipes.plaque(mode);
  const layoutClass = "flex flex-col gap-3 rounded-3xl p-5";
  return {
    ...base,
    class: [layoutClass, base.class, extra].filter(Boolean).join(" "),
  };
}
export const rowClass = "flex flex-row flex-wrap items-center gap-2";
export const columnClass = "flex flex-col gap-3";
export const smallButton =
  "h-9 flex-row items-center justify-center gap-1 rounded-full border border-md-sys-color-outline-variant px-3.5 text-sm text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12 disabled:opacity-50";
export const multiInput =
  "min-h-20 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-4 py-3 text-sm text-md-sys-color-on-surface focus:border-md-sys-color-primary";

/** A labelled field in a form. */
export function Field(props: { label: string; children?: JSX.Element }) {
  return (
    <View class="flex flex-col gap-1.5">
      <Text class="text-[13px] text-md-sys-color-on-surface-variant">{props.label}</Text>
      {props.children}
    </View>
  );
}

// UI state that outlives a catalog refresh: nsh re-invokes components whose
// inputs changed, so a section's open state must live outside the component.
const openSections = signal<Record<string, boolean>>({});

/** Whether a collapsible section is open. */
export function sectionOpen(key: string): boolean {
  return openSections()[key] === true;
}

/** Opens or closes a collapsible section. */
export function toggleSection(key: string): void {
  openSections.update((map) => ({ ...map, [key]: !map[key] }));
}

/** A collapsible group: the content is only mounted while it is open. */
export function Section(props: {
  title: string;
  testID?: string;
  stateKey?: string;
  children?: JSX.Element;
}) {
  const key = () => props.stateKey ?? props.testID ?? props.title;
  return (
    <View class="flex flex-col gap-2">
      <Button
        testID={props.testID}
        selected={sectionOpen(key())}
        onPress={() => toggleSection(key())}
        class="h-10 flex-row items-center justify-between rounded-full border border-md-sys-color-outline-variant px-4 hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12"
      >
        <Text class="text-sm font-medium text-md-sys-color-on-surface">{props.title}</Text>
        <Text class="text-xs text-md-sys-color-on-surface-variant">
          {sectionOpen(key()) ? "收起" : "展开"}
        </Text>
      </Button>
      <If when={sectionOpen(key())}>{props.children}</If>
    </View>
  );
}

/** A `Select` with a button trigger showing the chosen item's title. */
export function Choice(props: {
  testID: string;
  accessibilityLabel: string;
  value: string;
  items: { value: string; title: string }[];
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  const title = () => props.items.find((item) => item.value === props.value)?.title ?? "";
  return (
    <Select
      accessibilityLabel={props.accessibilityLabel}
      items={props.items}
      value={props.value}
      disabled={props.disabled}
      popupClass="rounded-2xl border border-md-sys-color-outline-variant bg-popover p-1.5 shadow-lg"
      itemClass="h-9 min-w-44 flex-row items-center rounded-full px-3 text-sm text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 focus:bg-md-sys-color-on-surface/8 selected:bg-md-sys-color-secondary-container"
      onChange={(event) => {
        if (event.value !== null) props.onChange(event.value);
      }}
      trigger={
        <Button
          testID={props.testID}
          accessibilityLabel={props.accessibilityLabel}
          disabled={props.disabled}
          class={secondaryButton + " justify-between gap-2"}
        >
          <Text class="text-sm text-md-sys-color-on-surface">{title()}</Text>
          <Text class="text-xs text-md-sys-color-on-surface-variant">▾</Text>
        </Button>
      }
    />
  );
}

/** Asks the player before a destructive action. Resolves true only when they confirm. */
export async function confirmDialog(
  title: string,
  description: string,
  action: string,
): Promise<boolean> {
  const result = await AlertDialog.show({
    title,
    description,
    actions: [
      { id: "cancel", label: "取消", role: "cancel" },
      { id: "confirm", label: action, role: "destructive" },
    ],
  });
  return result.action === "confirm";
}

/** A status or alert line inside a card. */
export function StatusLine(props: { testID?: string; role?: "status" | "alert"; text: string; alert?: boolean }) {
  return (
    <If when={props.text !== ""}>
      <View testID={props.testID} role={props.role ?? (props.alert ? "alert" : "status")}>
        <Text
          class={
            "text-[13px] " +
            (props.alert
              ? "text-destructive"
              : "text-md-sys-color-on-surface-variant")
          }
        >
          {props.text}
        </Text>
      </View>
    </If>
  );
}
