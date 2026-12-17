import { setColorScheme, signal, Storage } from "nsh";

/** The appearance the player chose: one of the two themes, or the system's. */
export type ThemeChoice = "light" | "dark" | "system";

/** The `Storage` key of the choice (the name the Tauri shell gave it in `localStorage`). */
const themeKey = "game-launcher-theme";

const choice = signal<ThemeChoice>("system");
/** The player chose in this session, so a late restore must not undo it. */
let chosen = false;

/** The theme choice shown (reactive). */
export const themeChoice = () => choice();

function apply(next: ThemeChoice): void {
  choice.set(next);
  setColorScheme(next);
}

/** Applies the saved choice; until it is read (or without one) the app follows the system. */
export async function restoreTheme(): Promise<void> {
  const saved = await Storage.getItem(themeKey).catch(() => null);
  if (!chosen && (saved === "light" || saved === "dark")) apply(saved);
}

/** Shows the app in `next` at once and remembers it for the next launch. */
export function chooseTheme(next: ThemeChoice): void {
  chosen = true;
  apply(next);
  const saving = next === "system" ? Storage.removeItem(themeKey) : Storage.setItem(themeKey, next);
  // Keep the theme for this session when the storage refuses it.
  saving.catch(() => undefined);
}
