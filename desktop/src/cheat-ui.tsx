import { signal, Text, View, type JSX } from "nsh";
import { AlertDialog, Button, Select } from "nsh/base";
import { secondaryButton } from "./library-styles";

/** Class strings the cheat page's cards, chips and inputs share. */
export const cardClass = "flex flex-col gap-2 rounded-lg border border-border bg-card p-3";
export const rowClass = "flex flex-row flex-wrap items-center gap-2";
export const columnClass = "flex flex-col gap-2";
export const smallButton =
  "h-8 items-center justify-center rounded-md border border-border bg-background px-2 text-xs text-foreground hover:bg-accent disabled:opacity-50";
export const multiInput =
  "min-h-20 rounded-md border border-border bg-background px-3 py-2 text-sm text-foreground focus:border-primary";

/** A labelled field in a form. */
export function Field(props: { label: string; children?: JSX.Element }) {
  return (
    <View class="flex flex-col gap-1">
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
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
        class="h-8 flex-row items-center justify-between rounded-md border border-border bg-background px-2 hover:bg-accent"
      >
        <Text class="text-sm text-foreground">{props.title}</Text>
        <Text class="text-xs text-muted-foreground">{sectionOpen(key()) ? "收起" : "展开"}</Text>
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
      popupClass="rounded-md border border-border bg-card p-1 shadow-lg"
      itemClass="h-8 min-w-40 flex-row items-center rounded-sm px-2 text-sm text-foreground hover:bg-accent focus:bg-accent selected:bg-accent"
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
          <Text class="text-sm text-foreground">{title()}</Text>
          <Text class="text-xs text-muted-foreground">▾</Text>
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
        <Text class={"text-sm " + (props.alert ? "text-destructive" : "text-muted-foreground")}>
          {props.text}
        </Text>
      </View>
    </If>
  );
}
