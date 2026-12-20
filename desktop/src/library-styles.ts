import type { DialogRecipe, SkinRecipe } from "./skins";
import { activeSkin } from "./theme";

/** The class strings the app's dialogs and controls share (Material 3). */

/** A large rounded dialog card: 28px corners, panel surface, 1px outline. */
export const dialogClass =
  "w-[560px] max-w-full flex-col gap-5 rounded-[28px] border border-md-sys-color-outline-variant bg-md-sys-color-panel p-6 shadow-xl";

/** Filled pill button: primary fill, on-primary label, M3 state layers. */
export const primaryButton =
  "h-10 flex-row items-center justify-center gap-2 rounded-full bg-md-sys-color-primary px-5 text-sm font-medium text-md-sys-color-on-primary hover:bg-md-sys-color-primary/90 active:bg-md-sys-color-primary/80 disabled:opacity-50";

/** Reactive primary button recipe following the active built-in skin (call inside JSX props). */
export function primaryButtonRecipe(extra?: string): SkinRecipe {
  const skin = activeSkin();
  if (!skin) {
    return { class: extra ? `${primaryButton} ${extra}` : primaryButton };
  }
  const base = skin.recipes.primaryButton();
  return {
    ...base,
    class: extra ? `${base.class} ${extra}`.trim() : base.class,
  };
}

/** Reactive modal dialog recipe following the active built-in skin (always opaque solid panel). */
export function dialogRecipe(extra?: string): DialogRecipe {
  const skin = activeSkin();
  if (!skin) {
    return {
      class: extra ? `${dialogClass} ${extra}` : dialogClass,
      backdropClass: "bg-black/40",
    };
  }
  const base = skin.recipes.dialog();
  return {
    ...base,
    class: extra ? `${base.class} ${extra}`.trim() : base.class,
  };
}

/** Outlined pill button: transparent fill, outline stroke, on-surface label. */
export const secondaryButton =
  "h-10 flex-row items-center justify-center gap-2 rounded-full border border-md-sys-color-outline px-5 text-sm font-medium text-md-sys-color-on-surface hover:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12 disabled:opacity-50";

/** A quiet tonal pill (filter chip, secondary action). */
export const tonalButton =
  "h-10 flex-row items-center justify-center gap-2 rounded-full bg-md-sys-color-secondary-container px-4 text-sm font-medium text-md-sys-color-on-secondary-container hover:bg-md-sys-color-on-secondary-container/10 active:bg-md-sys-color-on-secondary-container/16 disabled:opacity-50";

/** Circular tonal icon button (40px). */
export const iconButton =
  "h-10 w-10 items-center justify-center rounded-full bg-md-sys-color-secondary-container hover:bg-md-sys-color-on-secondary-container/10 active:bg-md-sys-color-on-secondary-container/16 disabled:opacity-50";

/** Circular tonal icon button (44px), for the detail panel. */
export const iconButtonLarge =
  "h-11 w-11 items-center justify-center rounded-full bg-md-sys-color-secondary-container hover:bg-md-sys-color-on-secondary-container/10 active:bg-md-sys-color-on-secondary-container/16 disabled:opacity-50";

/** Outlined text field. */
export const inputClass =
  "h-10 rounded-2xl border border-md-sys-color-outline-variant bg-md-sys-color-surface-container-low px-4 text-sm text-md-sys-color-on-surface focus:border-md-sys-color-primary";

/** A popover/menu panel. */
export const popupClass =
  "min-w-48 rounded-2xl border border-md-sys-color-outline-variant bg-popover p-1.5 shadow-lg";

/** A row of a popover menu. */
export const menuItemClass =
  "h-9 flex-row items-center rounded-full px-3 hover:bg-md-sys-color-on-surface/8 focus:bg-md-sys-color-on-surface/8 active:bg-md-sys-color-on-surface/12";

/** A disabled row: no hover or press layer, so only enabled rows answer the pointer. */
export const menuItemDisabledClass = "h-9 flex-row items-center rounded-full px-3";

/** A disabled row with a reason line under its label: grows past the 36px row. */
export const menuItemHintDisabledClass =
  "min-h-9 flex-row items-center rounded-full px-3 py-1.5";

/** A menu row's label: on-surface when enabled, Material 3's disabled 38% when not. */
export function menuItemTextClass(disabled: boolean): string {
  return disabled
    ? "text-sm text-md-sys-color-on-surface/38"
    : "text-sm text-md-sys-color-on-surface";
}
