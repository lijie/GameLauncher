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
  author_url?: string;
  source_url: string;
  source_status?: SourceStatus;
  notes: string;
  tags: string[];
}
export type SourceStatus = "unknown" | "reachable" | "login_required" | "unreachable" | "dead";
export const sourceLabels: Record<SourceStatus, string> = {
  unknown: "未核对", reachable: "可访问", login_required: "需要登录", unreachable: "暂不可达", dead: "已失效",
};
/** The executable read on this device. `unreadable` explains why it could not be read. */
export interface GameBuild {
  executable: string;
  version: string;
  fingerprint: string;
  unreadable: string | null;
  checkedUnixMs: number;
}
export type CompatibilityState = "unverified" | "verified" | "stale" | "invalid" | "unknown";
export interface Compatibility {
  state: CompatibilityState;
  reason?: "game_updated" | "game_file_changed" | "exe_unreadable";
  verifiedAt?: number;
  verifiedGameVersion?: string;
}
export interface Version {
  id: string;
  data: {
    release: string;
    imported_metadata: Metadata | null;
    game_name: string;
    game_version: string;
    channel: string;
    evidence?: string;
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
  /** The game build and the player's marks for its versions. */
  build?: GameBuild | null;
  compatibility?: Record<string, Compatibility>;
  timing: Timing | null;
  /** Pending choices for the resource and its version notes. */
  conflicts?: Conflict[];
}
export type Timing =
  | { mode: "before_game" } | { mode: "after_game" } | { mode: "delay"; seconds: number } | { mode: "manual" };
/** A player's favourite author: an ordering and prompt preference, never trust. */
export interface FavoriteAuthor {
  id: string;
  name: string;
  homepage: string;
  website: string;
  rating: number;
  notes: string;
  position: number;
  /** Resources from this author in the library. */
  count: number;
}
export interface Catalog {
  games: Entry[]; resources: Item[]; authors?: FavoriteAuthor[];
  /** Deleted resources, most recent first. */
  trash?: TrashedItem[];
  /** Days a deleted resource stays in the trash; shared by every device. */
  trash_days?: number;
}

/** A resource in the trash. It can be restored until `expires_unix_ms`. */
export interface TrashedItem {
  id: string;
  entry_id: string | null;
  metadata: Metadata;
  deleted_unix_ms: number;
  expires_unix_ms: number;
}

const DAY_MS = 24 * 60 * 60 * 1000;

/** Kind, former game and the days left before a trashed resource is deleted for good. */
export function trashSummary(item: TrashedItem, games: Entry[], now = Date.now()) {
  const game = games.find(g => g.entry_id === item.entry_id);
  const left = Math.ceil((item.expires_unix_ms - now) / DAY_MS);
  return [kinds[item.metadata.kind], game ? label(game) : "未关联",
    left > 0 ? left + " 天后永久删除" : "下次同步或打开时永久删除"].join(" · ");
}

/** Whether a favourite claims this resource. Same name on another homepage is another author. */
export function favouriteAuthor(authors: FavoriteAuthor[] | undefined, metadata: Metadata) {
  const folded = (value: string) => value.trim().toLowerCase();
  const homepage = (value: string) => folded(value).replace(/\/+$/, "");
  return (authors ?? []).find(author => folded(author.name) === folded(metadata.author)
    && (!homepage(author.homepage) || homepage(author.homepage) === homepage(metadata.author_url ?? "")));
}

/** Favourites come first in the player's order; everything else keeps the library's order. */
export function authorRank(authors: FavoriteAuthor[] | undefined, metadata: Metadata) {
  const index = (authors ?? []).findIndex(author => favouriteAuthor([author], metadata) !== undefined);
  return index < 0 ? Number.MAX_SAFE_INTEGER : index;
}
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

export const compatibilityLabels: Record<CompatibilityState, string> = {
  unverified: "待验证", verified: "已验证", stale: "待重新验证", invalid: "已标记失效", unknown: "未知",
};
const reasons: Partial<Record<Compatibility["reason"] & string, string>> = {
  game_updated: "游戏已更新", game_file_changed: "游戏文件已变化（同版本换文件）", exe_unreadable: "游戏文件无法读取",
};

export function compatibilityOf(item: Item, version?: Version): CompatibilityState {
  return version ? item.compatibility?.[version.id]?.state ?? "unverified" : "unverified";
}

/** The state in the player's words, with why it awaits review and what it was checked against. */
export function compatibilityText(item: Item, version?: Version) {
  const info = version ? item.compatibility?.[version.id] : undefined;
  const state = info?.state ?? "unverified";
  const reason = info?.reason ? reasons[info.reason] : "";
  const label = reason && (state === "stale" || state === "invalid")
    ? reason + "，" + compatibilityLabels[state]
    : state === "unknown" && reason ? reason : compatibilityLabels[state];
  const checked = info?.verifiedGameVersion !== undefined ? "验证时构建 " + (info.verifiedGameVersion || "无版本号") : "";
  const when = info?.verifiedAt !== undefined ? "验证于 " + day(info.verifiedAt) : "";
  return [label, checked, when].filter(Boolean).join(" · ");
}

function day(ms: number) {
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate());
}

/** Non-personal releases newer than the chosen default, kept as candidates. */
export function candidateVersions(item: Item, game?: Entry) {
  const current = defaultVersion(item, game) ?? item.versions.at(-1);
  const start = current ? item.versions.indexOf(current) + 1 : 0;
  return item.versions.slice(start).filter(version => !version.data.personal);
}

/** What a candidate changes relative to the default, in words the player can compare. */
export function compareVersions(candidate: Version, current: Version) {
  const changes: string[] = [];
  const version = (value: string) => value.trim() || "未标";
  if (version(candidate.data.release) !== version(current.data.release))
    changes.push("发布号 " + version(current.data.release) + " → " + version(candidate.data.release));
  if (version(candidate.data.game_version) !== version(current.data.game_version))
    changes.push("适用版本 " + version(current.data.game_version) + " → " + version(candidate.data.game_version));
  const count = (v: Version) => v.data.features.length + v.data.entries.length;
  if (count(candidate) !== count(current)) changes.push("功能数 " + count(current) + " → " + count(candidate));
  return changes;
}

function matches(item: Item, filter: string, game?: Entry) {
  const current = defaultVersion(item, game) ?? item.versions.at(-1);
  switch (filter) {
    case "未关联": return !item.entry_id;
    case "待整理": return !item.entry_id || !!item.conflicts?.length || !item.metadata.author.trim() || !item.metadata.source_url.trim();
    case "待下载": return !current || !downloaded(current) || !!syncState(item, current);
    case "待验证": return current && downloaded(current) && !syncState(item, current) && compatibilityOf(item, current) === "unverified";
    case "可能失效": return current && ["invalid", "stale"].includes(compatibilityOf(item, current));
    default: return filter === "全部";
  }
}

function searchable(value: unknown): string {
  if (typeof value === "string") return value;
  if (!value || typeof value !== "object") return "";
  return Object.values(value).map(searchable).join(" ");
}

export function libraryView({ games, resources, authors }: Catalog, filter = "全部", query = "") {
  const terms = query.trim().toLowerCase().split(/\s+/);
  const includes = (text: string) => terms.every(term => text.includes(term));
  const byEntry = new Map<string | null, Item[]>();
  for (const item of resources) {
    const items = byEntry.get(item.entry_id) ?? [];
    items.push(item);
    byEntry.set(item.entry_id, items);
  }
  const ordered = (items: Item[]) => authors?.length
    ? items.slice().sort((a, b) => authorRank(authors, a.metadata) - authorRank(authors, b.metadata))
    : items;
  const groups: { game?: Entry; items: Item[] }[] = [];
  let covered = 0;
  for (const game of [...games, undefined]) {
    const items = ordered(byEntry.get(game?.entry_id ?? null) ?? []);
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

export interface MigratedResource { id: string; name: string; status: "new" | "merged" | "duplicate" | "deleted"; added_versions: number }
export interface MigratedGame { entry_id: string; title: string; game_id: number; created: boolean; same_title: number[] }
export interface Migrated {
  scope: "resource" | "game" | "library";
  resources: MigratedResource[];
  games: MigratedGame[];
  defaults: number;
  kept_defaults: number;
  authors: number;
  files: number;
}

const migrationScopes = { resource: "单个资源", game: "按游戏", library: "全库" };

/** What a migration import did, or would do, in one line per kind of change. */
export function migrationSummary(m: Migrated, done: boolean) {
  const count = (status: MigratedResource["status"]) => m.resources.filter(r => r.status === status).length;
  const verb = done ? "" : "将";
  const lines = [
    `${migrationScopes[m.scope]}迁移包：${verb}新增 ${count("new")} 份资源，${verb}为 ${count("merged")} 份已有资源补充 `
      + `${m.resources.filter(r => r.status === "merged").reduce((n, r) => n + r.added_versions, 0)} 个版本，`
      + `${count("duplicate")} 份已存在无变化。已校验 ${m.files} 个原件指纹。`,
  ];
  const created = m.games.filter(g => g.created);
  if (created.length) lines.push(`${verb}新建 ${created.length} 个游戏条目（本机尚无安装）：${created.map(g => g.title).join("、")}。`);
  const twins = created.filter(g => g.same_title.length);
  if (twins.length) lines.push(`已有同名游戏，未按名称自动匹配，请核对后合并：${twins.map(g => g.title).join("、")}。`);
  if (count("deleted")) lines.push(`${count("deleted")} 份资源已在本库删除，不会恢复：${m.resources.filter(r => r.status === "deleted").map(r => r.name).join("、")}。`);
  if (m.defaults || m.kept_defaults) lines.push(`共享默认：${verb}设置 ${m.defaults} 项，保留本库已有 ${m.kept_defaults} 项。`);
  if (m.authors) lines.push(`${verb}添加 ${m.authors} 位收藏作者。`);
  lines.push("本机信任不随迁移，使用前请重新确认。");
  return lines.join("\n");
}

/** A version's release label, or its ID when it has none. */
export const release = (version: Version) =>
  version.data.release || "未标版本 " + version.id.slice(0, 8);
