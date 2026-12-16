import { createRoot } from "react-dom/client";
import { useState, type FormEvent } from "react";
import { candidateVersions, compareVersions, compatibilityOf, compatibilityText, defaultVersion, describeConflict, downloaded, favouriteAuthor, filters, kinds, label, latestEdit, libraryView, migrationSummary, sourceLabels, syncLabel, syncState, trashSummary, type Catalog, type Conflict, type Entry, type FavoriteAuthor, type Item, type Migrated, type Timing, type Version } from "./cheat-library";
import { CeSettings, ToolPanel } from "./cheat-tools";
import type { TextEntry } from "./cheat-import";
import { Importer, TextCheatForm, TextEntries } from "./cheat-import-ui";
import { Prompts } from "./cheat-prompts-ui";
import { AgentSettings, RunPanel, useRun } from "./agent-run-ui";
import { busyGame, type RunView } from "./agent-run";

const release = (version: Version) => version.data.release || "未标版本 " + version.id.slice(0, 8);

type Change =
  | { kind: "default"; game: number; scope: "local" | "shared"; version: string | null }
  | { kind: "associate"; resource: string; game: number | null }
  | { kind: "source"; resource: string; url: string }
  | { kind: "add"; game: number | null; name: string; url: string }
  | { kind: "new_text"; game: number | null; name: string; entries: TextEntry[] }
  | { kind: "edit_text"; resource: string; parent: string; entries: TextEntry[] }
  | { kind: "timing"; resource: string; timing: Timing }
  | { kind: "notes"; version: string; instructions: string; features: Version["data"]["features"] }
  | { kind: "delete"; resource: string }
  | { kind: "restore"; resource: string }
  | { kind: "purge"; resource: string }
  | { kind: "trash_days"; days: number }
  | { kind: "compatibility"; game: number; version: string; state: "verified" | "invalid" | null }
  | { kind: "resolve"; record: string; path: string; choice: number }
  | { kind: "favorite_author"; name: string; homepage: string }
  | { kind: "edit_author"; id: string; website: string; rating: number; notes: string }
  | { kind: "remove_author"; id: string }
  | { kind: "move_author"; id: string; direction: number };
type Save = (change: Change) => Promise<boolean>;
type ExportScope = { kind: "resource"; resource: string } | { kind: "game"; game: number } | { kind: "library" };
/** Writes a migration export of `scope` to a folder the player picks. */
type Transfer = (scope: ExportScope) => Promise<void>;
const invoke = <T,>(command: string, args?: object) => window.__TAURI__.core.invoke<T>(command, args);

function LinkForm({ item, game, save }: { item?: Item; game?: Entry; save: Save }) {
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = new FormData(form);
    const url = String(values.get("url"));
    const saved = await save(item ? { kind: "source", resource: item.id, url }
      : { kind: "add", game: game?.id ?? null, name: String(values.get("name")), url });
    if (saved && !item) form.reset();
  }
  return <form className="cheat-row" onSubmit={submit}>
    {!item && <input name="name" aria-label="资源名称" placeholder="资源名称" required />}
    <input key={item?.metadata.source_url} type="url" name="url" aria-label="来源链接"
      placeholder="https://…" defaultValue={item?.metadata.source_url} required />
    <button className="action">{item ? "保存来源" : game ? "为此游戏添加链接" : "收藏未关联链接"}</button>
  </form>;
}

/** Fields two devices changed differently: both values are kept until the player picks one. */
function Pending({ conflicts, catalog, save }: { conflicts: Conflict[]; catalog: Catalog; save: Save }) {
  if (!conflicts.length) return null;
  return <section className="cheat-version" role="group" aria-label="待裁决">
    <b>待裁决 · 两台设备修改了同一项，选择要保留的内容</b>
    {conflicts.map(conflict => {
      const { field, options } = describeConflict(conflict, catalog);
      return <div className="cheat-row" key={conflict.record + conflict.path}>
        <span>{field}</span>
        {options.map((option, choice) => <button key={choice} className="action"
          onClick={() => save({ kind: "resolve", record: conflict.record, path: conflict.path, choice })}>
          保留：{option}</button>)}
      </div>;
    })}
  </section>;
}

function NotesForm({ version, save }: { version: Version; save: Save }) {
  const [instructions, setInstructions] = useState(version.data.instructions);
  const [hotkeys, setHotkeys] = useState(version.data.features.map(f => f.hotkey));
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const features = version.data.features.map((feature, i) => ({ ...feature, hotkey: hotkeys[i] }));
    await save({ kind: "notes", version: version.id, instructions, features });
  }
  return <form onSubmit={submit}>
    <textarea aria-label="说明" placeholder="说明" value={instructions} onChange={e => setInstructions(e.target.value)} />
    {version.data.features.map((feature, i) => <label key={i} className="cheat-row">
      {feature.zh || feature.original}
      <input aria-label={(feature.zh || feature.original) + " 快捷键"} value={hotkeys[i]}
        onChange={e => setHotkeys(hotkeys.map((h, j) => j === i ? e.target.value : h))} />
    </label>)}
    <button className="action">保存说明与快捷键</button>
    <small>只改说明与快捷键，不改原件，也不影响本机信任。</small>
  </form>;
}

function History({ item, game, save }: { item: Item; game?: Entry; save: Save }) {
  const current = defaultVersion(item, game) ?? item.versions.at(-1);
  return <details>
    <summary>版本历史与默认选择（{item.versions.length}）</summary>
    {item.versions.slice().reverse().map(v => {
      const d = v.data;
      const parent = item.versions.find(p => p.id === d.parent_id);
      return <section key={v.id} className="cheat-version">
        <b>{release(v)} {d.release && "· " + v.id.slice(0, 8)} {d.personal && "个人修改"} {parent && "源自 " + release(parent)} {syncLabel(item, v)}</b>
        <p>{[d.game_name, d.channel, d.game_version, d.imported_metadata?.author,
          d.imported_metadata?.source_url, d.instructions].filter(Boolean).join(" · ")}</p>
        {d.features.map((feature, i) => <p key={i}>{Object.values(feature).filter(Boolean).join(" · ")}</p>)}
        {d.entries.length > 0 && <TextEntries entries={d.entries} />}
        {(d.instructions || d.features.length > 0) && <details>
          <summary>编辑说明与快捷键</summary>
          <NotesForm key={JSON.stringify([d.instructions, d.features])} version={v} save={save} />
        </details>}
        {game && <div className="cheat-row">
          {(["shared", "local"] as const).map(scope => {
            const selected = game.defaults[scope] === v.id;
            return <button key={scope} className="action" aria-pressed={selected}
              onClick={() => save({ kind: "default", game: game.id, scope, version: selected ? null : v.id })}>
              {selected ? "取消" : "设为"}{scope === "local" ? "本机覆盖" : "共享默认"}
            </button>;
          })}
          {defaultVersion(item, game) === v && <strong>★ 当前默认</strong>}
        </div>}
        {game && v.id !== current?.id && <CompatibilityActions item={item} game={game} version={v} save={save} />}
      </section>;
    })}
  </details>;
}

function CompatibilityActions({ item, game, version, save }: { item: Item; game: Entry; version: Version; save: Save }) {
  const state = compatibilityOf(item, version);
  const mark = (state: "verified" | "invalid" | null) =>
    save({ kind: "compatibility", game: game.id, version: version.id, state });
  return <div className="cheat-row" role="group" aria-label="兼容性验证">
    {state !== "verified" && <button className="action" onClick={() => mark("verified")}>标记已验证</button>}
    {state !== "invalid" && <button className="action" onClick={() => mark("invalid")}>标记已失效</button>}
    {state !== "unverified" && <button className="action" onClick={() => mark(null)}>撤销兼容性标记</button>}
    <small>兼容性只记在本机，不改变本机信任，也不证明来源有效。</small>
  </div>;
}

function Availability({ item, game, version, save }: { item: Item; game?: Entry; version?: Version; save: Save }) {
  const [status, setStatus] = useState("原件未校验 · 本机信任未知");
  const [checking, setChecking] = useState(false);
  const source = item.metadata.source_url ? sourceLabels[item.metadata.source_status ?? "unknown"] : "来源缺失";
  const compatibility = compatibilityText(item, version);
  const build = item.build;
  const buildSummary = build && "游戏构建：" + (build.unreadable
    ? "无法读取 · " + build.unreadable
    : build.version || "无版本号");
  const markButtons = game && version && <CompatibilityActions item={item} game={game} version={version} save={save} />;
  if (!version || !downloaded(version)) return <>
    <p>待下载 · 兼容性：{compatibility} · 来源：{source} · 本机信任不适用</p>
    {markButtons}
  </>;
  const sync = syncState(item, version);
  if (sync === "syncing") return <>
    <p>同步中 · 原件尚未全部到达，暂不可打开 · 兼容性：{compatibility} · 来源：{source}</p>
    {markButtons}
  </>;
  if (sync === "damaged") return <>
    <p>损坏 · 原件未通过校验，等待重新同步，暂不可打开 · 兼容性：{compatibility} · 来源：{source}</p>
    {markButtons}
  </>;
  if (item.metadata.kind === "text") return <>
    <p>文本完整 · 兼容性：{compatibility} · 来源：{source} · 本机信任不适用</p>
    {buildSummary && <small>{buildSummary}</small>}
    {markButtons}
  </>;
  async function inspect() {
    setChecking(true);
    try {
      const trusted = await window.__TAURI__.core.invoke<boolean>("inspect_cheat", {
        resource: item.id, version: version!.id,
      });
      setStatus("原件完整 · 本机" + (trusted ? "已信任" : "未信任"));
    } catch (error) {
      setStatus("校验失败 · " + String(error) + " · 本机信任未知");
    } finally {
      setChecking(false);
    }
  }
  return <>
    <div className="cheat-row">
      <p role="status">{status} · 兼容性：{compatibility} · 来源：{source} · 来源有效性和本机信任都不证明兼容</p>
      <button className="action" disabled={checking} onClick={inspect}>{checking ? "校验中…" : "校验原件与本机信任"}</button>
    </div>
    {buildSummary && <small>{buildSummary}</small>}
    {markButtons}
    {version.data.files.length > 0 && <ToolPanel item={item} version={version}
      saveTiming={timing => save({ kind: "timing", resource: item.id, timing })} />}
  </>;
}

/** Releases after the default that arrived as candidates: the default and history stay put. */
function Candidates({ item, game }: { item: Item; game?: Entry }) {
  const list = candidateVersions(item, game);
  const current = defaultVersion(item, game) ?? item.versions.at(-1);
  if (!list.length || !current) return null;
  return <section className="cheat-version" role="group" aria-label="候选更新">
    <b>候选更新（{list.length}）· 默认版本与历史不变</b>
    {list.map(version => {
      const changes = compareVersions(version, current);
      return <div key={version.id}>
        <p>{release(version)} · 兼容性：{compatibilityText(item, version)} · 可获取性：{syncLabel(item, version) ?? "完整"} · 当前默认：{release(current)}</p>
        <small>{[version.data.game_version && "适用 " + version.data.game_version, version.data.channel,
          version.data.evidence, (version.data.features.length + version.data.entries.length) + " 项功能"].filter(Boolean).join(" · ")}</small>
        {changes.length > 0 && <small>相对默认：{changes.join("；")}</small>}
      </div>;
    })}
    <small>在下方版本历史中可把候选设为默认；新版本不会自动成为默认，也不沿用旧信任或旧验证。</small>
  </section>;
}

/** Favourite authors: an ordering and prompt preference. Nothing here grants trust. */
function AuthorRow({ author, first, last, save }: {
  author: FavoriteAuthor; first: boolean; last: boolean; save: Save;
}) {
  const [website, setWebsite] = useState(author.website);
  const [rating, setRating] = useState(author.rating);
  const [notes, setNotes] = useState(author.notes);
  return <section className="cheat-version">
    <div className="cheat-row">
      <b>{author.name}</b>
      <small>{author.count} 份资源 · 评价 {author.rating}/5{author.homepage && " · " + author.homepage}</small>
      <button className="action" disabled={first} aria-label={"上移作者 · " + author.name}
        onClick={() => save({ kind: "move_author", id: author.id, direction: -1 })}>↑</button>
      <button className="action" disabled={last} aria-label={"下移作者 · " + author.name}
        onClick={() => save({ kind: "move_author", id: author.id, direction: 1 })}>↓</button>
      <button className="action" onClick={() => save({ kind: "remove_author", id: author.id })}>取消收藏</button>
    </div>
    <div className="cheat-row">
      <input aria-label={"作者网站 · " + author.name} placeholder="作者网站 https://…" value={website}
        onChange={event => setWebsite(event.target.value)} />
      <select aria-label={"作者评价 · " + author.name} value={rating} onChange={event => setRating(Number(event.target.value))}>
        {[0, 1, 2, 3, 4, 5].map(stars => <option key={stars} value={stars}>{stars} 星</option>)}
      </select>
      <input aria-label={"作者备注 · " + author.name} placeholder="备注" value={notes}
        onChange={event => setNotes(event.target.value)} />
      <button className="action"
        onClick={() => save({ kind: "edit_author", id: author.id, website, rating, notes })}>保存</button>
    </div>
  </section>;
}

function Authors({ catalog, save }: { catalog: Catalog; save: Save }) {
  const authors = catalog.authors ?? [];
  const [name, setName] = useState("");
  const [homepage, setHomepage] = useState("");
  async function add(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (await save({ kind: "favorite_author", name, homepage })) {
      setName("");
      setHomepage("");
    }
  }
  return <section className="cheat-editor" role="group" aria-label="收藏作者">
    <div className="cheat-row"><h3>收藏作者（{authors.length}）</h3></div>
    <p>只影响资源排序和提示词的搜索偏好，并按此顺序列出优先作者。不授信、不改变默认版本，也不证明兼容。同名不同主页是不同作者。</p>
    {!authors.length && <p role="status">还没有收藏作者。可从资源旁点「收藏作者」，或在下方手动添加。</p>}
    {authors.map((author, index) => <AuthorRow key={JSON.stringify([author.id, author.website, author.rating, author.notes])}
      author={author} first={index === 0} last={index === authors.length - 1} save={save} />)}
    <form className="cheat-row" onSubmit={add}>
      <input name="name" aria-label="作者名称" placeholder="作者名称" value={name}
        onChange={event => setName(event.target.value)} required />
      <input name="homepage" aria-label="作者主页" placeholder="作者主页 https://…" value={homepage}
        onChange={event => setHomepage(event.target.value)} />
      <button className="action">收藏作者</button>
    </form>
  </section>;
}

/** Deleted resources wait here for the shared retention period, then go for good. */
function Trash({ catalog, save }: { catalog: Catalog; save: Save }) {
  const trash = catalog.trash ?? [];
  const [days, setDays] = useState(String(catalog.trash_days ?? 30));
  return <section className="cheat-editor" role="group" aria-label="回收站">
    <div className="cheat-row"><h3>回收站（{trash.length}）</h3></div>
    <p>删除的资源在这里保留，到期后在所有设备上永久删除。恢复后关联的游戏和默认选择照常可用。永久删除只回收没有其他资源、金手指历史或待裁决项仍在使用的原件。</p>
    <form className="cheat-row" onSubmit={event => {
      event.preventDefault();
      void save({ kind: "trash_days", days: Number(days) });
    }}>
      <label>保留 <input type="number" min={1} max={3650} required aria-label="回收站保留天数" value={days}
        onChange={event => setDays(event.target.value)} /> 天</label>
      <button className="action">保存</button>
      <small>所有设备共用</small>
    </form>
    {!trash.length && <p role="status">回收站是空的。</p>}
    {trash.map(item => <div className="cheat-row" key={item.id}>
      <b>{item.metadata.name}</b>
      <small>{trashSummary(item, catalog.games)} · 删除于 {new Date(item.deleted_unix_ms).toLocaleString()}</small>
      <button className="action" onClick={() => save({ kind: "restore", resource: item.id })}>恢复</button>
      <button className="action" onClick={() => {
        if (confirm("永久删除「" + item.metadata.name + "」？所有设备同步后都无法恢复。金手指历史中用过的版本仍会保留。"))
          void save({ kind: "purge", resource: item.id });
      }}>永久删除</button>
    </div>)}
  </section>;
}

function Resource({ item, game, catalog, save, transfer, busy }: {
  item: Item; game?: Entry; catalog: Catalog; save: Save; transfer: Transfer; busy: boolean;
}) {
  const games = catalog.games;
  const { metadata: m, versions } = item;
  const chosen = defaultVersion(item, game);
  const current = chosen ?? versions.at(-1);
  const [target, setTarget] = useState("");
  const [editing, setEditing] = useState(false);
  const [editingText, setEditingText] = useState(false);
  const shown = m.kind === "text" && current ? latestEdit(item, current) : undefined;
  const text = shown && shown.data.entries.length > 0 ? shown : undefined;
  const favorite = favouriteAuthor(catalog.authors, m);
  return <article className="cheat-resource">
    <div className="cheat-row">
      <h3>{chosen && <strong>★ 默认 · </strong>}{m.name}</h3>
      <small>{kinds[m.kind]} · {m.author || "作者未知"} · {current
        ? release(current) + " · " + (current.data.features.length + current.data.entries.length) + " 项功能"
        : "暂无版本"}</small>
      {m.author.trim() && <button className="action" aria-pressed={!!favorite}
        onClick={() => save(favorite
          ? { kind: "remove_author", id: favorite.id }
          : { kind: "favorite_author", name: m.author, homepage: m.author_url ?? "" })}>
        {favorite ? "★ 已收藏作者（点击取消）" : "收藏作者"}</button>}
    </div>
    <Pending conflicts={item.conflicts ?? []} catalog={catalog} save={save} />
    <Candidates item={item} game={game} />
    <Availability key={current?.id} item={item} game={game} version={current} save={save} />
    {m.notes && <p>{m.notes}</p>}
    {text && !editingText && <details>
      <summary>查看或复制秘籍（{text.data.entries.length} 条 · {release(text)}{text !== current && " · 基于默认版本的个人修改"}）</summary>
      <TextEntries entries={text.data.entries} />
      <button className="action" onClick={() => setEditingText(true)}>编辑秘籍</button>
    </details>}
    {text && editingText && <TextCheatForm title={"编辑秘籍 · " + m.name} renameable={false}
      initial={{ name: m.name, entries: text.data.entries }} cancel={() => setEditingText(false)}
      save={async (_, entries) => {
        const saved = await save({ kind: "edit_text", resource: item.id, parent: text.id, entries });
        if (saved) setEditingText(false);
        return saved;
      }} />}
    {versions.length > 0 && <History item={item} game={game} save={save} />}
    <details onToggle={event => setEditing(event.currentTarget.open)}>
      <summary>编辑来源与关联</summary>
      {editing && <>
      <LinkForm item={item} save={save} />
      <div className="cheat-row">
        <select aria-label="关联游戏" value={target} onChange={e => setTarget(e.target.value)}>
          <option value="">选择游戏条目</option>
          {games.filter(g => g !== game).map(g => <option key={g.id} value={g.id}>{label(g)}</option>)}
        </select>
        <button className="action" disabled={!target} onClick={() => save({ kind: "associate", game: Number(target), resource: item.id })}>关联</button>
        {game && <button className="action" onClick={() => save({ kind: "associate", game: null, resource: item.id })}>解除关联</button>}
      </div>
      {game && <small>更换或解除关联会清除此资源在原游戏中的默认选择。</small>}
      <div className="cheat-row">
        <button className="action" disabled={busy} onClick={() => void transfer({ kind: "resource", resource: item.id })}>
          导出（含全部版本）</button>
        <button className="action" onClick={() => {
          if (confirm("把「" + m.name + "」移到回收站？所有设备同步后都会移入，" + (catalog.trash_days ?? 30) + " 天内可恢复。若另一台设备同时修改了它，会保留修改并请你再选一次。"))
            void save({ kind: "delete", resource: item.id });
        }}>删除资源</button>
      </div>
      </>}
    </details>
  </article>;
}

function Page({ catalog, initial, close, refresh }: {
  catalog: Catalog; initial?: number; close: () => void; refresh: () => Promise<void>;
}) {
  const [focus, setFocus] = useState(initial);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("全部");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [panel, setPanel] = useState<"import" | "text" | "prompts" | "authors" | "trash" | "run" | null>(null);
  // The package a finished run brought into the import preview, if any.
  const [seeded, setSeeded] = useState<string[] | null>(null);
  // The game whose import entry is greyed out while its Agent runs; the rest stays usable.
  const run = useRun();
  // Only while the Agent runs does that game's import entry stop responding.
  const grey = run.view ? busyGame(run.view) : null;
  const game = catalog.games.find(g => g.id === focus);
  const { counts, groups } = libraryView(catalog, filter, query);
  const visible = game ? groups.filter(g => g.game === game) : groups;
  const orphans = catalog.resources.filter(item => !item.entry_id);
  function select(id?: number) {
    setFocus(id);
    setQuery("");
    setFilter("全部");
    setError("");
    setNotice("");
    setPanel(null);
  }
  const save: Save = async change => {
    setBusy(true);
    setError("");
    try {
      await window.__TAURI__.core.invoke("change_cheat", { change });
      await refresh();
      if (change.kind === "add" || change.kind === "new_text") select(focus);
      return true;
    } catch (reason) {
      setError(String(reason));
      return false;
    } finally {
      setBusy(false);
    }
  };
  const transfer: Transfer = async scope => {
    setError("");
    setNotice("");
    try {
      const folder = await invoke<string | null>("choose_path", { kind: "cheat_export" });
      if (!folder) return;
      setBusy(true);
      const done = await invoke<{ output: string; exported: { resources: number; versions: number; files: number } }>(
        "export_cheats", { scope, folder });
      const { resources, versions, files } = done.exported;
      setNotice(`已导出 ${resources} 份资源、${versions} 个版本、${files} 个原件和 README 到 ${done.output}。不含本机信任，可在其他电脑离线导入。`);
    } catch (reason) {
      setError("导出失败 · " + String(reason));
    } finally {
      setBusy(false);
    }
  };
  async function importMigration() {
    setError("");
    setNotice("");
    try {
      const path = await invoke<string | null>("choose_path", { kind: "cheat_migration" });
      if (!path) return;
      setBusy(true);
      const check = await invoke<Migrated>("import_cheat_export", { path, write: false });
      setBusy(false);
      if (!confirm(migrationSummary(check, false) + "\n\n确定导入？")) return;
      setBusy(true);
      const done = await invoke<Migrated>("import_cheat_export", { path, write: true });
      setNotice(migrationSummary(done, true));
    } catch (reason) {
      setError("导入迁移包失败，资源库未改变 · " + String(reason));
      setBusy(false);
      return;
    }
    // The import has committed; a failed refresh only means the list is stale.
    try {
      await refresh();
    } catch (reason) {
      setError("已导入，但刷新列表失败，请重新打开金手指页 · " + String(reason));
    } finally {
      setBusy(false);
    }
  }
  return <>
    <div className="cheat-row">
      {game && <button className="action" onClick={() => select()}>全部游戏</button>}
      <h2 id="cheats-heading">{game ? label(game) + " · 金手指" : "金手指"}</h2>
      <button className="action" onClick={close}>关闭</button>
    </div>
    {!game && <>
      <strong>覆盖 {counts.covered} / {counts.games} 款游戏（{counts.games ? Math.round(100 * counts.covered / counts.games) : 0}%）
        · {counts.resources} 份资源 · {orphans.length} 份未关联</strong>
      <p>含归档游戏和仅链接收藏。待整理指未关联或缺少作者、来源。</p>
      <CeSettings />
      <AgentSettings />
    </>}
    <div className="cheat-row">
      <input type="search" aria-label="搜索金手指" placeholder="搜索游戏、作者、功能、秘籍…" value={query} onChange={e => setQuery(e.target.value)} />
      {!game && <select aria-label="筛选资源" value={filter} onChange={e => setFilter(e.target.value)}>
        {filters.map(f => <option key={f}>{f}</option>)}
      </select>}
    </div>
    {error && <p role="alert">{error}</p>}
    {notice && <p role="status">{notice}</p>}
    <div className="cheat-row">
      {/* Only the running game's import entry is greyed out; the rest of the page stays usable. */}
      <button className="action" disabled={grey !== null && grey === game?.id}
        title={grey !== null && grey === game?.id ? "这款游戏的 Agent 正在运行，结束后即可导入" : undefined}
        aria-pressed={panel === "import"} onClick={() => setPanel(panel === "import" ? null : "import")}>导入</button>
      <button className="action" disabled={busy} onClick={() => void importMigration()}>导入迁移包</button>
      <button className="action" aria-pressed={panel === "text"} onClick={() => setPanel(panel === "text" ? null : "text")}>
        新建文本秘籍</button>
      <button className="action" aria-pressed={panel === "prompts"} onClick={() => setPanel(panel === "prompts" ? null : "prompts")}>
        批量提示词</button>
      {game && <button className="action" aria-pressed={panel === "run"} onClick={() => setPanel(panel === "run" ? null : "run")}>
        代跑</button>}
    </div>
    {panel === "import" && <Importer key={(focus ?? "all") + (seeded ? ":run" : "")} catalog={catalog} game={game}
      refresh={refresh} initial={seeded ?? undefined}
      close={() => { setSeeded(null); setPanel(null); }} />}
    {panel === "prompts" && <Prompts key={focus ?? "all"} catalog={catalog} game={game} close={() => setPanel(null)}
      onRun={game ? () => setPanel("run") : undefined} />}
    {panel === "run" && <RunPanel key={focus ?? "all"} game={game} view={run.view} read={run.read}
      close={() => setPanel(null)}
      onImport={manifest => { setSeeded([manifest]); setPanel("import"); }} />}
    {panel === "authors" && <fieldset disabled={busy}><Authors catalog={catalog} save={save} /></fieldset>}
    {panel === "trash" && <fieldset disabled={busy}><Trash key={catalog.trash_days} catalog={catalog} save={save} /></fieldset>}
    {panel === "text" && <TextCheatForm key={focus ?? "all"} title={"新建文本秘籍" + (game ? " · " + label(game) : "（未关联）")}
      initial={{ name: game ? game.title + " 秘籍" : "", entries: [] }} cancel={() => setPanel(null)}
      save={(name, entries) => save({ kind: "new_text", game: game?.id ?? null, name, entries })} />}
    <fieldset disabled={busy}>
      <LinkForm key={focus ?? "all"} game={game} save={save} />
      {game && orphans.length > 0 && <details>
        <summary>有 {orphans.length} 份未关联资源，可手动关联到此游戏</summary>
        {orphans.map(item => <button key={item.id} className="action"
          onClick={() => save({ kind: "associate", resource: item.id, game: game.id })}>
          关联 {item.metadata.name} · {item.id.slice(0, 8)}
        </button>)}
      </details>}
      <div className="cheat-results" key={filter + ":" + focus}>
        {!visible.length && <p role="status">没有匹配的条目</p>}
        {visible.map(group => <section className="cheat-group" key={group.game?.entry_id ?? "orphans"}>
          <div className="cheat-row">
            <h3>{group.game ? label(group.game) : "未关联"} · {group.items.length ? group.items.length + " 份资源" : "未收录"}</h3>
            {!game && group.game && <button className="action" onClick={() => select(group.game?.id)}>管理</button>}
          </div>
          {group.game && <Pending conflicts={group.game.conflicts ?? []} catalog={catalog} save={save} />}
          {group.items.map(item => <Resource key={item.id} item={item} game={group.game} catalog={catalog} save={save} transfer={transfer} busy={busy} />)}
        </section>)}
      </div>
    </fieldset>
    <div className="cheat-row">
      {game && <button className="action" onClick={() => {
        void window.__TAURI__.core.invoke("reference_open", { game: game.id }).catch(failure => setError("无法打开金手指速查 · " + String(failure)));
      }}>速查</button>}
      {game && <button className="action" aria-pressed={panel === "prompts"}
        onClick={() => setPanel(panel === "prompts" ? null : "prompts")}>查找</button>}
      {!game && <button className="action" onClick={async () => {
        try {
          await refresh();
          setNotice("已重新读取游戏文件、兼容性标记与候选更新");
        } catch (reason) {
          setError(String(reason));
        }
      }}>检查更新</button>}
      <button className="action" disabled={busy}
        onClick={() => void transfer(game ? { kind: "game", game: game.id } : { kind: "library" })}>
        {game ? "导出此游戏的金手指" : "导出全库"}</button>
      {!game && <button className="action" aria-pressed={panel === "authors"}
        onClick={() => setPanel(panel === "authors" ? null : "authors")}>
        收藏作者（{catalog.authors?.length ?? 0}）</button>}
      {!game && <button className="action" aria-pressed={panel === "trash"}
        onClick={() => setPanel(panel === "trash" ? null : "trash")}>
        回收站（{catalog.trash?.length ?? 0}）</button>}
    </div>
    <p>在版本历史中设为默认后，可从游戏详情的「...」或右键菜单中的「金手指」子菜单使用金手指启动、在游戏运行中打开，或设置本机始终使用。启动前会先保留使用前恢复点。可在资源的「本机信任与运行设置」中确认信任、设置 Trainer 启动顺序并做运行前检查。文本秘籍只显示和复制，不会执行。兼容性只由本机确认的游戏构建决定：游戏更新后需重新验证，默认版本与历史保持不变。收藏作者只影响排序与提示词，不授信。删除的资源先进入回收站，到期或确认后才永久删除。导出会生成 README、可读清单与原件，可在其他电脑离线「导入迁移包」，不含本机信任。</p>
  </>;
}

export function mountCheats(changed: () => void) {
  const dialog = document.querySelector<HTMLDialogElement>("#cheats")!;
  const root = createRoot(document.querySelector("#cheats-content")!);
  const summaries = new Map<number, string>();
  let initial: number | undefined;
  let request = 0;
  const close = () => dialog.close();
  dialog.onclose = () => root.render(null);

  async function refresh() {
    const token = ++request;
    try {
      const result = await window.__TAURI__.core.invoke<Catalog>("cheat_catalog");
      if (token !== request) return;
      summaries.clear();
      for (const { game, items } of libraryView(result).groups) {
        if (!game || !items.length) continue;
        const lines = items.map(item => {
          const choice = defaultVersion(item, game);
          return (choice ? "★ " + release(choice) + " " : "") + kinds[item.metadata.kind] + " · " + item.metadata.name;
        });
        summaries.set(game.id, items.length + " 份金手指资源\n" + lines.join("\n"));
      }
      if (dialog.open) root.render(<Page catalog={result} initial={initial} close={close} refresh={refresh} />);
    } catch (error) {
      if (token !== request) return;
      summaries.clear();
      if (dialog.open) root.render(<>
        <h2 id="cheats-heading">无法读取金手指</h2><p role="alert">{String(error)}</p>
        <button className="action" onClick={refresh}>重试</button>
        <button className="action" onClick={close}>关闭</button>
      </>);
    }
    changed();
  }
  function open(id?: number) {
    initial = id;
    root.render(<h2 id="cheats-heading">读取金手指…</h2>);
    dialog.showModal();
    void refresh();
  }
  document.querySelector<HTMLButtonElement>("#open-cheats")!.onclick = () => open();

  function summary(id: number) {
    return summaries.get(id) ?? "";
  }
  function decorate(button: HTMLButtonElement, id: number) {
    button.querySelector(".cheat-badge")?.remove();
    button.title = summary(id);
    if (button.title) {
      const badge = document.createElement("span");
      badge.className = "cheat-badge";
      badge.textContent = "✦";
      badge.setAttribute("aria-label", button.title);
      button.append(badge);
    }
  }
  return { open, refresh, summary, decorate };
}
