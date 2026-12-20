import { context, type JSX, type StateStyleProps, type TextStyle, type Theme, type ViewStyle } from "nsh";
import type { ScrollbarTheme } from "nsh/base";

/** Built-in skin identifiers shipped with the desktop app. */
export type BuiltinSkinId = "qingyaosuyue";

/** Every choice offered in Settings → 外观. */
export type AppearanceId = "system" | "light" | "dark" | BuiltinSkinId;

/** Active surface material mode inside the main window (`Shell`). */
export type SurfaceMode = "glass" | "solid";

/** Reasons why the shell's animated backdrop pauses frame submission. */
export type PauseReason =
  | "reduce_motion"
  | "user_paused"
  | "window_unfocused"
  | "window_minimized"
  | "window_hidden";

/** A reusable view recipe carrying classes, inline styles, and native state styles. */
export interface SkinRecipe extends StateStyleProps<ViewStyle> {
  /** Static/semantic Tailwind class string combined with the host component's classes. */
  class: string;
  /** Native nsh ViewStyle (gradients, pure borderColor, layered boxShadow, backdropFilter, etc.). */
  style?: ViewStyle;
}

/** A reusable text recipe for semantic display titles. */
export interface TextRecipe {
  class: string;
  style?: TextStyle;
}

/** Modal dialog surface recipe (always opaque solid panel) plus its scrim class. */
export interface DialogRecipe extends SkinRecipe {
  backdropClass: string;
}

/** Explicit horizontal carousel `<Scrollbar>` track/thumb recipe. */
export interface ScrollbarRecipe {
  trackClass: string;
  trackStyle?: ViewStyle;
  thumbClass: string;
  thumbStyle?: ViewStyle;
}

/** Hover sweep sheen parameters consumed exclusively by `<SkinPrimaryButton>`. */
export interface PrimaryButtonSheenConfig {
  /** Diagonal sweep highlight color, e.g. `rgba(229, 209, 168, 0.36)`. */
  color: string;
  /** Sweep transition duration in milliseconds (default 550). */
  durationMs: number;
}

/** Tier 2 semantic surface and typography recipes. */
export interface SkinRecipes {
  topBar(mode: SurfaceMode): SkinRecipe;
  plaque(mode: SurfaceMode): SkinRecipe;
  card(mode: SurfaceMode): SkinRecipe;
  cardSelected(mode: SurfaceMode): SkinRecipe;
  primaryButton(): SkinRecipe;
  dialog(): DialogRecipe;
  divider(): SkinRecipe;
  carouselScrollbar(): ScrollbarRecipe;
  carouselContentClass(): string;
  displayTitle(): TextRecipe;
}

/** Tier 3 finite, optional, stateless, non-interactive ornament slots. */
export interface SkinOrnaments {
  /** Shell zIndex=0 backdrop receiving reactive accessors so focus changes never remount `<Shader>`. */
  backdrop?: (props: {
    paused: () => boolean;
    renderMode: () => "shader" | "static";
    onShaderError: (msg: string) => void;
  }) => JSX.Element;
  /** Decorative ornament overlaid inside `AppTopBar` (`pointerEvents="none"`). */
  topBarOrnament?: () => JSX.Element;
  /** Four-corner overlay on the selected `GameCard` (`pointerEvents="none"`). */
  selectedCardOverlay?: () => JSX.Element;
  /** Hairline frame + bottom-right watermark inside `DetailPanel` (`pointerEvents="none"`). */
  detailPanelWatermark?: () => JSX.Element;
}

/** Full contract implemented by each built-in desktop skin. */
export interface SkinDefinition {
  id: BuiltinSkinId;
  label: string;
  subtitle: string;
  /** Three-swatch preview strip shown in Settings → 外观. */
  previewColors: readonly [string, string, string];
  /** Fixed base polarity applied via `setColorScheme()` to keep native popups/titlebars aligned. */
  baseColorScheme: "light" | "dark";
  hasAnimatedBackdrop: boolean;
  /** Whether `LibraryPage` may render its blurred cover-art ambient glow (`cover-light`). */
  allowCoverAmbientLight: boolean;
  /** Tier 1 opaque base tokens covering all 52 color keys symmetrically across light/dark. */
  theme: Theme;
  /** Global `Scrollbar.setTheme()` configuration; `null` restores the system scrollbar. */
  scrollbarTheme: ScrollbarTheme | null;
  /** Optional hover sheen config for core primary buttons (`play-game`, `add-game`). */
  primaryButtonSheen?: PrimaryButtonSheenConfig;
  recipes: SkinRecipes;
  ornaments: SkinOrnaments;
}

/** Active surface mode accessor provided by `Shell`; secondary windows inherit the solid default. */
export const SurfaceContext = context<() => SurfaceMode>(() => "solid");

/** Reads the reactive surface mode from the nearest `SurfaceContext.Provider`. */
export function useSurfaceMode(): SurfaceMode {
  return SurfaceContext()();
}
