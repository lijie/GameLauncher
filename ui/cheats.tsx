import { createRoot } from "react-dom/client";
import { useState, type FormEvent } from "react";
import { downloaded, filters, libraryView, type Catalog, type Entry, type Item, type Version } from "./cheat-library";

const kinds = { ct: "CT", text: "文本秘籍", trainer: "Trainer", link: "仅链接" };
const label = (game: Entry) => game.title + " #" + game.id + (game.archived ? " · 已归档" : "");
const release = (version: Version) => version.data.release || version.id.slice(0, 8);
const effective = (game?: Entry) => game?.defaults.local ?? game?.defaults.shared;
type Change =
  | { kind: "default"; game: number; local: boolean; version: string | null }
  | { kind: "associate"; resource: string; game: number | null }
  | { kind: "source"; resource: string; url: string }
  | { kind: "add"; game: number | null; name: string; url: string };
type Save = (change: Change) => Promise<boolean>;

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

function History({ item, game, save }: { item: Item; game?: Entry; save: Save }) {
  return <details>
    <summary>版本历史与默认选择（{item.versions.length}）</summary>
    {item.versions.slice().reverse().map(v => {
      const d = v.data;
      const parent = item.versions.find(p => p.id === d.parent_id);
      return <section key={v.id} className="cheat-version">
        <b>{release(v)} · {v.id.slice(0, 8)} {d.personal && "个人修改"} {parent && "源自 " + release(parent)}</b>
        <p>{[d.game_name, d.channel, d.game_version, d.imported_metadata?.author,
          d.imported_metadata?.source_url, d.instructions].filter(Boolean).join(" · ")}</p>
        {d.features.map((feature, i) => <p key={i}>{Object.values(feature).filter(Boolean).join(" · ")}</p>)}
        {d.entries.map((entry, i) => <p key={i}>{Object.values(entry).filter(Boolean).join(" · ")}</p>)}
        {game && <div className="cheat-row">
          {(["shared", "local"] as const).map(scope => {
            const selected = game.defaults[scope] === v.id;
            return <button key={scope} className="action" aria-pressed={selected}
              onClick={() => save({ kind: "default", game: game.id, local: scope === "local", version: selected ? null : v.id })}>
              {selected ? "取消" : "设为"}{scope === "local" ? "本机覆盖" : "共享默认"}
            </button>;
          })}
          {effective(game) === v.id && <strong>★ 当前默认</strong>}
        </div>}
      </section>;
    })}
  </details>;
}

function Resource({ item, game, games, save }: { item: Item; game?: Entry; games: Entry[]; save: Save }) {
  const { metadata: m, versions } = item;
  const chosen = versions.find(v => v.id === effective(game));
  const current = chosen ?? versions.at(-1);
  const [target, setTarget] = useState("");
  return <article className="cheat-resource">
    <div className="cheat-row">
      <h3>{chosen && <strong>★ 默认 · </strong>}{m.name}</h3>
      <small>{kinds[m.kind]} · {m.author || "作者未知"} · {current
        ? release(current) + " · " + (current.data.features.length + current.data.entries.length) + " 项功能"
        : "暂无版本"}</small>
    </div>
    <p>{current && downloaded(current) ? "已收录内容 · 兼容性待验证" : "待下载 · 兼容性未知"}
      {" · 来源"}{m.source_url ? "未核验" : "缺失"} · 本机信任{["ct", "trainer"].includes(m.kind) ? "待运行副本复核" : "不适用"}</p>
    {m.notes && <p>{m.notes}</p>}
    {versions.length > 0 && <History item={item} game={game} save={save} />}
    <details>
      <summary>编辑来源与关联</summary>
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
  const [busy, setBusy] = useState(false);
  const game = catalog.games.find(g => g.id === focus);
  const { counts, groups } = libraryView(catalog, filter, query);
  const visible = game ? groups.filter(g => g.game === game) : groups;
  const orphans = catalog.resources.filter(item => !item.entry_id);
  function select(id?: number) {
    setFocus(id);
    setQuery("");
    setFilter("全部");
    setError("");
  }
  const save: Save = async change => {
    setBusy(true);
    setError("");
    try {
      await window.__TAURI__.core.invoke("change_cheat", { change });
      await refresh();
      if (change.kind === "add") select(focus);
      return true;
    } catch (reason) {
      setError(String(reason));
      return false;
    } finally {
      setBusy(false);
    }
  };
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
    </>}
    <div className="cheat-row">
      <input type="search" aria-label="搜索金手指" placeholder="搜索游戏、作者、功能、秘籍…" value={query} onChange={e => setQuery(e.target.value)} />
      {!game && <select aria-label="筛选资源" value={filter} onChange={e => setFilter(e.target.value)}>
        {filters.map(f => <option key={f}>{f}</option>)}
      </select>}
    </div>
    {error && <p role="alert">{error}</p>}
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
        {!visible.length && <p role="status">{filter === "可能失效" ? "尚未开放游戏版本变化检测，暂无失效判断。" : "没有匹配的条目"}</p>}
        {visible.map(group => <section className="cheat-group" key={group.game?.entry_id ?? "orphans"}>
          <div className="cheat-row">
            <h3>{group.game ? label(group.game) : "未关联"} · {group.items.length ? group.items.length + " 份资源" : "未收录"}</h3>
            {!game && group.game && <button className="action" onClick={() => select(group.game?.id)}>管理</button>}
          </div>
          {group.items.map(item => <Resource key={item.id} item={item} game={group.game} games={catalog.games} save={save} />)}
        </section>)}
      </div>
    </fieldset>
    <div className="cheat-row">
      {(game ? ["导入", "编辑秘籍", "使用金手指启动", "打开工具", "速查", "查找"]
        : ["导入", "收藏作者", "回收站", "批量提示词", "检查更新"]).map(name =>
          <button key={name} className="action" disabled>{name}</button>)}
    </div>
    <p>导入、编辑和辅助工具尚未开放。启动需先完成存档保护与本机许可检查。{!game && "作者、回收站、提示词和更新检测将在后续版本提供。"}</p>
  </>;
}

export function mountCheats(changed: () => void) {
  const dialog = document.querySelector<HTMLDialogElement>("#cheats")!;
  const root = createRoot(document.querySelector("#cheats-content")!);
  let catalog: Catalog | undefined;
  let initial: number | undefined;
  let request = 0;
  const close = () => dialog.close();
  dialog.onclose = () => root.render(null);

  async function refresh() {
    const token = ++request;
    try {
      const result = await window.__TAURI__.core.invoke<Catalog>("cheat_catalog");
      if (token !== request) return;
      catalog = result;
      if (dialog.open) root.render(<Page catalog={result} initial={initial} close={close} refresh={refresh} />);
    } catch (error) {
      if (token !== request) return;
      catalog = undefined;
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
    const game = catalog?.games.find(g => g.id === id);
    if (!catalog || !game) return "";
    const items = catalog.resources.filter(r => r.entry_id === game.entry_id);
    if (!items.length) return "";
    return items.length + " 份金手指资源\n" + items.map(item => {
      const choice = item.versions.find(v => v.id === effective(game));
      return (choice ? "★ " + release(choice) + " " : "") + kinds[item.metadata.kind] + " · " + item.metadata.name;
    }).join("\n");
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
