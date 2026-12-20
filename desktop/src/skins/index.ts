import { qingyaosuyueSkin } from "./qingyaosuyue";
import type { AppearanceId, BuiltinSkinId, SkinDefinition } from "./types";

export type {
  AppearanceId,
  BuiltinSkinId,
  DialogRecipe,
  PauseReason,
  PrimaryButtonSheenConfig,
  ScrollbarRecipe,
  SkinDefinition,
  SkinOrnaments,
  SkinRecipe,
  SkinRecipes,
  SurfaceMode,
  TextRecipe,
} from "./types";
export { SurfaceContext, useSurfaceMode } from "./types";

/** All built-in skins shipped in this version. */
export const builtinSkins: readonly SkinDefinition[] = [qingyaosuyueSkin];

/** Looks up a built-in skin by id; returns `null` for base modes or unknown ids. */
export function findSkin(id: string | null | undefined): SkinDefinition | null {
  if (!id) return null;
  return builtinSkins.find((skin) => skin.id === id) ?? null;
}

/** Type guard checking whether a persisted value matches any valid `AppearanceId`. */
export function isValidAppearance(value: unknown): value is AppearanceId {
  return (
    value === "system" ||
    value === "light" ||
    value === "dark" ||
    findSkin(typeof value === "string" ? value : null) !== null
  );
}

/** Display metadata consumed by Settings → 外观 preview cards. */
export interface AppearanceOption {
  id: AppearanceId;
  label: string;
  subtitle: string;
  previewColors: readonly [string, string, string];
  isSkin: boolean;
  skinId?: BuiltinSkinId;
}

export const appearanceOptions: readonly AppearanceOption[] = [
  {
    id: "light",
    label: "浅色",
    subtitle: "默认浅色",
    previewColors: ["#F2F4FB", "#4153A3", "#E1E5F5"],
    isSkin: false,
  },
  {
    id: "dark",
    label: "深色",
    subtitle: "默认深色",
    previewColors: ["#121318", "#B4C5FF", "#2E313D"],
    isSkin: false,
  },
  {
    id: "system",
    label: "跟随系统",
    subtitle: "随系统明暗",
    previewColors: ["#F2F4FB", "#121318", "#4153A3"],
    isSkin: false,
  },
  ...builtinSkins.map<AppearanceOption>((skin) => ({
    id: skin.id,
    label: skin.label,
    subtitle: skin.subtitle,
    previewColors: skin.previewColors,
    isSkin: true,
    skinId: skin.id,
  })),
];
