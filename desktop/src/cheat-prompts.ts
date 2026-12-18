/** The fields the launcher fills into an Agent template. The player can correct any of them. */
export interface Fields {
  gameNameZh: string;
  gameName: string;
  channel: string;
  platform: string;
  exeName: string;
  gameVersion: string;
  resources: string;
  preferences: string;
  missingGames: string;
  directory: string;
}

export const blankFields = (): Fields => ({
  gameNameZh: "", gameName: "", channel: "", platform: "", exeName: "",
  gameVersion: "", resources: "", preferences: "", missingGames: "", directory: "",
});

/** Labels match the template placeholders, so the form reads like the filled text. */
export const fieldLabels: [keyof Fields, string][] = [
  ["gameNameZh", "游戏中文名"],
  ["gameName", "游戏英文名"],
  ["channel", "渠道或商店"],
  ["platform", "平台"],
  ["exeName", "启动程序名"],
  ["gameVersion", "已知游戏版本"],
  ["resources", "已有资源摘要"],
  ["preferences", "搜索偏好"],
  ["missingGames", "未收录清单"],
  ["directory", "用户限定的本地目录"],
];

export interface PromptItem {
  template: string;
  title: string;
  file: string;
  status: "ready" | "needs_game" | "library_wide";
  game?: { id: number; title: string; archived: boolean } | null;
  text?: string;
}

export const statusLabels: Record<PromptItem["status"], string> = {
  ready: "可复制",
  needs_game: "请先选择游戏",
  library_wide: "面向整个库",
};

/** The six templates the release ships, in the order the spec lists them. */
export const templates = [
  "find-game-cheats", "find-missing-cheats", "update-game-cheats",
  "organize-local-cheats", "translate-game-cheats", "verify-cheat-sources",
];

/** A template still asking for a game has nothing to copy; the ones beside it still can. */
export function copyable(item: PromptItem) {
  return item.status !== "needs_game" && !!item.text;
}
