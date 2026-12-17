import { Text, View } from "nsh";
import { Toggle, ToggleGroup } from "nsh/base";
import { chooseTheme, themeChoice, type ThemeChoice } from "./theme";

const themes: { choice: ThemeChoice; label: string }[] = [
  { choice: "light", label: "浅色" },
  { choice: "dark", label: "深色" },
  { choice: "system", label: "跟随系统" },
];

/** The settings page: the appearance now; Drive, covers, screenshots and updates join it later. */
export function SettingsPage() {
  return (
    <View testID="page-settings" class="flex flex-1 flex-col gap-6 p-6">
      <View class="flex flex-col gap-2">
        <Text class="text-sm font-medium text-foreground">外观</Text>
        <ToggleGroup
          axis="horizontal"
          accessibilityLabel="外观"
          class="flex flex-row self-start rounded-md border border-border bg-card p-1"
        >
          {themes.map(({ choice, label }) => (
            <Toggle
              testID={"theme-" + choice}
              pressed={themeChoice() === choice}
              onChange={() => chooseTheme(choice)}
              class="rounded-sm px-3 py-1 hover:bg-accent aria-pressed:bg-primary"
            >
              <Text
                class={"text-sm " + (themeChoice() === choice ? "text-primary-foreground" : "text-foreground")}
              >
                {label}
              </Text>
            </Toggle>
          ))}
        </ToggleGroup>
      </View>
    </View>
  );
}
