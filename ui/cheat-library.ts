export interface Entry {
  id: number;
  entry_id: string;
  title: string;
  archived: boolean;
  defaults: { shared: string | null; local: string | null };
  /** Pending choices for the shared default. */
  conflicts?: Conflict[];
}
/** A field two devices changed differently, with both values kept until the player chooses. */
export interface Conflict { record: string; path: string; candidates: unknown[] }
interface Metadata {
  name: string;
  kind: "ct" | "trainer" | "text" | "link";
  author: string;
  source_url: string;
  notes: string;
  tags: string[];
}
export interface Version {
  id: string;
  data: {
    release: string;
    imported_metadata: Metadata | null;
    game_name: string;
    game_version: string;
    channel: string;
    instructions: string;
    features: { original: string; zh: string; hotkey: string; note: string; source: string }[];
    entries: { category: string; name: string; content: string; usage: string }[];
    files: { path: string }[];
    personal: boolean;
    parent_id: string | null;
  };
}
export interface Item {
  id: string;
  entry_id: string | null;
  metadata: Metadata;
  versions: Version[];
  /** Missing in older payloads means every original is here. */
  availability?: Record<string, "complete" | "syncing" | "damaged">;
  timing: Timing | null;
  /** Pending choices for the resource and its version notes. */
  conflicts?: Conflict[];
}
export type Timing =
  | { mode: "before_game" } | { mode: "after_game" } | { mode: "delay"; seconds: number } | { mode: "manual" };
export interface Catalog { games: Entry[]; resources: Item[] }
export const kinds = { ct: "CT", text: "文本秘籍", trainer: "Trainer", link: "仅链接" };
export const label = (game: Entry) => game.title + " #" + game.id + (game.archived ? " · 已归档" : "");

/** The newest personal edit derived from `base`, so a saved edit stays visible under a default. */
export function latestEdit(item: Item, base: Version) {
  let latest = base;
  for (const version of item.versions) {
    let parent = version.data.parent_id;
    while (parent && parent !== base.id) parent = item.versions.find(v => v.id === parent)?.data.parent_id ?? null;
    if (parent === base.id) latest = version;
  }
  return latest;
}

export const filters = ["全部", "未收录", "待验证", "可能失效", "待下载", "未关联", "待整理"];

export function downloaded({ data }: Version) {
  return data.entries.length > 0 || data.files.length > 0;
}

export const syncLabels = { syncing: "同步中", damaged: "损坏" } as const;

/** Originals still arriving from another device, or one that failed its hash check. */
export function syncState(item: Item, version: Version): keyof typeof syncLabels | undefined {
  const state = item.availability?.[version.id] ?? "complete";
  return state === "complete" ? undefined : state;
}

export function defaultVersion(item: Item, game?: Entry) {
  const id = game?.defaults.local ?? game?.defaults.shared;
  return id ? item.versions.find(v => v.id === id) : undefined;
}

function matches(item: Item, filter: string, game?: Entry) {
  const current = defaultVersion(item, game) ?? item.versions.at(-1);
  switch (filter) {
    case "未关联": return !item.entry_id;
    case "待整理": return !item.entry_id || !!item.conflicts?.length || !item.metadata.author.trim() || !item.metadata.source_url.trim();
    case "待下载": return !current || !downloaded(current) || !!syncState(item, current);
    case "待验证": return current && downloaded(current) && !syncState(item, current);

    default: return filter === "全部";
  }
}

function searchable(value: unknown): string {
  if (typeof value === "string") return value;
  if (!value || typeof value !== "object") return "";
  return Object.values(value).map(searchable).join(" ");
}

export function libraryView({ games, resources }: Catalog, filter = "全部", query = "") {
  const terms = query.trim().toLowerCase().split(/\s+/);
  const includes = (text: string) => terms.every(term => text.includes(term));
  const byEntry = new Map<string | null, Item[]>();
  for (const item of resources) {
    const items = byEntry.get(item.entry_id) ?? [];
    items.push(item);
    byEntry.set(item.entry_id, items);
  }
  const groups: { game?: Entry; items: Item[] }[] = [];
  let covered = 0;
  for (const game of [...games, undefined]) {
    const items = byEntry.get(game?.entry_id ?? null) ?? [];
    const title = game?.title.toLowerCase() ?? "";
    if (game && items.length) covered++;
    if (!items.length && game && ["全部", "未收录"].includes(filter) && includes(title)) {
      groups.push({ game, items });
    }
    const selected = items.filter(item => matches(item, filter, game) && (!query.trim() ||
      includes(title + " " + searchable([item.metadata, ...item.versions.map(v => v.data)]).toLowerCase())));
    if (selected.length) groups.push({ game, items: selected });
  }
  return { counts: { covered, games: games.length, resources: resources.length }, groups };
}

export function syncLabel(item: Item, version: Version) {
  const state = syncState(item, version);
  return state && syncLabels[state];
}

const fields: Record<string, string> = {
  "/deleted": "删除", "/entry_id": "关联游戏", "/timing": "启动顺序", "/version_id": "共享默认",
  "/instructions": "说明", "/metadata/name": "名称", "/metadata/kind": "类型", "/metadata/author": "作者",
  "/metadata/author_url": "作者主页", "/metadata/source_url": "来源链接", "/metadata/source_status": "来源有效性", "/metadata/original_name": "原始名称",
  "/metadata/notes": "个人备注", "/metadata/tags": "标签",
};
const featureFields: Record<string, string> = { original: "原文", zh: "中文", hotkey: "快捷键", note: "备注", source: "来源" };

/** The field and each candidate of a pending choice, in words the player recognises. */
export function describeConflict(conflict: Conflict, { games, resources }: Catalog) {
  const [kind, id] = conflict.record.split("/");
  const versions = resources.flatMap(item => item.versions.map(version => ({ item, version })));
  const release = (version: Version) => version.data.release || "未标版本 " + version.id.slice(0, 8);
  const feature = /^\/features\/(\d+)(?:\/(\w+))?$/.exec(conflict.path);
  let field = feature ? "功能 " + (Number(feature[1]) + 1) + " " + (featureFields[feature[2]] ?? "")
    : fields[conflict.path] ?? conflict.path;
  if (kind === "note") {
    const found = versions.find(v => v.version.id === id);
    if (found) field = release(found.version) + " · " + field;
  }
  const word = (value: unknown): string => {
    if (conflict.path === "/deleted") return value ? "删除" : "保留（含另一台设备的修改）";
    if (conflict.path === "/version_id") {
      if (value === null) return "不设默认";
      const found = versions.find(v => v.version.id === value);
      return found ? found.item.metadata.name + " · " + release(found.version) : String(value).slice(0, 8);
    }
    if (conflict.path === "/entry_id") {
      if (value === null) return "未关联";
      const game = games.find(g => g.entry_id === value);
      return game ? label(game) : "其他游戏";
    }
    if (value === "" || value === null) return "（空）";
    return typeof value === "string" ? value : JSON.stringify(value);
  };
  return { field: field.trim(), options: conflict.candidates.map(word) };
}
