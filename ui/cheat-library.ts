export interface Entry {
  id: number;
  entry_id: string;
  title: string;
  archived: boolean;
  defaults: { shared: string | null; local: string | null };
}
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
}
export interface Catalog { games: Entry[]; resources: Item[] }
export const filters = ["全部", "未收录", "待验证", "可能失效", "待下载", "未关联", "待整理"];

export function downloaded({ data }: Version) {
  return data.entries.length > 0 || data.files.length > 0;
}

export function defaultVersion(item: Item, game?: Entry) {
  const id = game?.defaults.local ?? game?.defaults.shared;
  return id ? item.versions.find(v => v.id === id) : undefined;
}

function matches(item: Item, filter: string, game?: Entry) {
  const current = defaultVersion(item, game) ?? item.versions.at(-1);
  switch (filter) {
    case "未关联": return !item.entry_id;
    case "待整理": return !item.entry_id || !item.metadata.author.trim() || !item.metadata.source_url.trim();
    case "待下载": return !current || !downloaded(current);
    case "待验证": return current && downloaded(current);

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
