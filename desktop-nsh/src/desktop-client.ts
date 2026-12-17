import { Desktop } from "desktop-native";

let shared: Desktop | null = null;

/** The app's one native `Desktop`, opened the first time a page asks for it. */
export function nativeDesktop(): Desktop {
  return (shared ??= new Desktop());
}
