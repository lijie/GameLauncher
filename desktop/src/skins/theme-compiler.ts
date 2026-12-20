import type { Theme, Tokens } from "nsh";

/** Every string color token declared in `.nsh/types/nsh/tokens.d.ts` (all 52 keys). */
export type ColorTokenKey = Exclude<keyof Tokens, "radius">;

/** Complete opaque color map verified against `Tokens`. */
export type SkinColorMap = Record<ColorTokenKey, string>;

/** Semantic opaque palette compiled into the full 52-key light/dark `Theme`. */
export interface SkinPalette {
  background: string;
  backgroundStart: string;
  backgroundEnd: string;
  /** Lowest/panel opaque surface (`card`, `md-sys-color-panel`, `surface-container-lowest`). */
  surfaceLowest: string;
  /** Low opaque surface (`md-sys-color-card`, `surface-container-low`). */
  surfaceLow: string;
  /** Standard container surface (`md-sys-color-surface-container`, `sidebar`). */
  surface: string;
  /** High container / muted surface (`muted`, `surface-container-high`). */
  surfaceHigh: string;
  /** Highest / popover / selected card surface (`popover`, `md-sys-color-card-selected`). */
  surfaceHighest: string;
  foreground: string;
  mutedForeground: string;
  primary: string;
  primaryForeground: string;
  secondary: string;
  secondaryForeground: string;
  border: string;
  outline: string;
  scrim: string;
  destructive: string;
  destructiveForeground: string;
  charts: readonly [string, string, string, string, string];
  /** Optional border radius CSS length; defaults to `"1rem"`. */
  radius?: string;
  /** Optional dark-polarity overrides; single-polarity skins reuse `light` verbatim. */
  darkOverrides?: Partial<SkinColorMap>;
}

/**
 * Compiles a semantic opaque palette into a symmetric `nsh` `Theme`.
 * Both `light` and `dark` maps are checked against all 52 color keys in `Tokens`.
 */
export function compileSkinTheme(palette: SkinPalette): Theme {
  const light = {
    accent: palette.secondary,
    "accent-foreground": palette.secondaryForeground,
    background: palette.background,
    border: palette.border,
    card: palette.surfaceLowest,
    "card-foreground": palette.foreground,
    "chart-1": palette.charts[0],
    "chart-2": palette.charts[1],
    "chart-3": palette.charts[2],
    "chart-4": palette.charts[3],
    "chart-5": palette.charts[4],
    destructive: palette.destructive,
    "destructive-foreground": palette.destructiveForeground,
    foreground: palette.foreground,
    input: palette.border,
    "md-sys-color-background": palette.background,
    "md-sys-color-background-end": palette.backgroundEnd,
    "md-sys-color-background-start": palette.backgroundStart,
    "md-sys-color-card": palette.surfaceLow,
    "md-sys-color-card-selected": palette.surfaceHighest,
    "md-sys-color-on-primary": palette.primaryForeground,
    "md-sys-color-on-secondary-container": palette.secondaryForeground,
    "md-sys-color-on-surface": palette.foreground,
    "md-sys-color-on-surface-variant": palette.mutedForeground,
    "md-sys-color-outline": palette.outline,
    "md-sys-color-outline-variant": palette.border,
    "md-sys-color-panel": palette.surfaceLowest,
    "md-sys-color-primary": palette.primary,
    "md-sys-color-scrim": palette.scrim,
    "md-sys-color-secondary-container": palette.secondary,
    "md-sys-color-surface-container": palette.surface,
    "md-sys-color-surface-container-high": palette.surfaceHigh,
    "md-sys-color-surface-container-highest": palette.surfaceHighest,
    "md-sys-color-surface-container-low": palette.surfaceLow,
    "md-sys-color-surface-container-lowest": palette.surfaceLowest,
    muted: palette.surfaceHigh,
    "muted-foreground": palette.mutedForeground,
    popover: palette.surfaceHighest,
    "popover-foreground": palette.foreground,
    primary: palette.primary,
    "primary-foreground": palette.primaryForeground,
    ring: palette.primary,
    secondary: palette.secondary,
    "secondary-foreground": palette.secondaryForeground,
    sidebar: palette.surface,
    "sidebar-accent": palette.secondary,
    "sidebar-accent-foreground": palette.secondaryForeground,
    "sidebar-border": palette.border,
    "sidebar-foreground": palette.foreground,
    "sidebar-primary": palette.primary,
    "sidebar-primary-foreground": palette.primaryForeground,
    "sidebar-ring": palette.primary,
  } satisfies Record<ColorTokenKey, string>;

  const dark = (
    palette.darkOverrides ? { ...light, ...palette.darkOverrides } : { ...light }
  ) satisfies Record<ColorTokenKey, string>;

  return {
    cssVars: {
      theme: { radius: palette.radius ?? "1rem" },
      light,
      dark,
    },
  };
}
