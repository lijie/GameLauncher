import { useEffect, useRef, useState, type ReactNode } from "react";
import { applyBatch, copyable, formatCheatText, parseCheatText, suggestGames, type TextEntry } from "./cheat-import";
import { kinds, label, type Catalog, type Entry } from "./cheat-library";

const invoke = <T,>(command: string, args?: object) => window.__TAURI__.core.invoke<T>(command, args);
const blank = (): TextEntry => ({ category: "", name: "", content: "", usage: "" });

interface Source { path: string | null; url: string | null; entry: string | null }
interface Revision {
  name: string; author: string; author_url: string; source_url: string; notes: string; tags: string[];
  release: string; game_name: string; game_version: string; channel: string; instructions: string;
  entries: TextEntry[];
}
interface Duplicate {
  resource_id: string; entry_id: string | null; name: string; version_id: string | null;
  identical: boolean; shared_files: number; same_source: boolean;
}
type Preview =
  | { status: "choose_entry"; candidates: string[]; files: string[] }
  | { status: "ready"; fingerprint: string; kind: keyof typeof kinds; entry: string | null;
      files: [string, number][]; readme: string | null; features: number; revision: Revision;
      game: number | null; resource: string | null; duplicates: Duplicate[] };

interface DragDropEvent { payload: { type: "enter" | "over" | "drop" | "leave"; paths?: string[] } }
interface Webview { onDragDropEvent(handler: (event: DragDropEvent) => void): Promise<() => void> }
const webview = () => (window.__TAURI__ as unknown as { webview: { getCurrentWebview(): Webview } })
  .webview.getCurrentWebview();

const name = (source: Source) => source.url ?? source.path?.split(/[\\/]/).pop() ?? "";
const size = (bytes: number) => bytes < 1024 ? bytes + " B"
  : bytes < 1048576 ? (bytes / 1024).toFixed(1) + " KiB" : (bytes / 1048576).toFixed(1) + " MiB";

async function copy(text: string, done: (message: string) => void) {
  try {
    await navigator.clipboard.writeText(text);
    done("已复制，未执行任何内容");
  } catch (error) {
    done("复制失败：" + String(error));
  }
}

function Field({ label: text, children }: { label: string; children: ReactNode }) {
  return <label className="cheat-field"><small>{text}</small>{children}</label>;
}

/** Text cheats are only shown and copied. Unedited entries keep their exact original text. */
export function TextEditor({ entries, onChange }: { entries: TextEntry[]; onChange: (entries: TextEntry[]) => void }) {
  const [batch, setBatch] = useState<string | null>(null);
  const [category, setCategory] = useState<string | null>(null);
  // Indexes into `entries`; cleared on every structural change or filter change.
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const replace = (next: TextEntry[]) => { setSelected(new Set()); onChange(next); };
  const split = entries.length === 1 ? parseCheatText(entries[0].content) : [];
  const [target, setTarget] = useState("");
  const [notice, setNotice] = useState("");
  const categories = [...new Set(entries.map(e => e.category))];
  const update = (i: number, change: Partial<TextEntry>) =>
    onChange(entries.map((e, j) => j === i ? { ...e, ...change } : e));
  if (batch !== null) {
    return <div className="cheat-editor">
      <small>每行 <code>[分类]</code> 设定分类，<code>## 名称</code> 开始一条秘籍，<code>用法：</code> 之后为使用方式；
        以 <code>\</code> 开头的行按原文保留。没有标记时每段文字成为一条。</small>
      <textarea aria-label="批量编辑秘籍" rows={14} value={batch} onChange={e => setBatch(e.target.value)} />
      <div className="cheat-row">
        <button type="button" className="action" onClick={() => {
          replace(applyBatch(entries, parseCheatText(batch)));
          setBatch(null);
        }}>应用批量编辑（{parseCheatText(batch).length} 条）</button>
        <button type="button" className="action" onClick={() => setBatch(null)}>放弃批量编辑</button>
      </div>
    </div>;
  }
  return <div className="cheat-editor">
    <div className="cheat-row">
      <select aria-label="按分类查看" value={category ?? "\u0000all"} onChange={e => {
        setSelected(new Set());
        setCategory(e.target.value === "\u0000all" ? null : e.target.value);
      }}>
        <option value={"\u0000all"}>全部分类</option>
        {categories.map(c => <option key={c} value={c}>{c || "未分类"}</option>)}
      </select>
      <button type="button" className="action" onClick={() => setBatch(formatCheatText(entries))}>批量编辑或粘贴</button>
      <button type="button" className="action" onClick={() => replace([...entries, { ...blank(), category: category ?? "" }])}>添加一条</button>
      {split.length > 1 && <button type="button" className="action" onClick={() =>
        replace(split.map(e => ({ ...e, category: e.category || entries[0].category, usage: e.usage || entries[0].usage })))}>
        按分类标记或段落拆分为 {split.length} 条</button>}
    </div>
    {selected.size > 0 && <div className="cheat-row">
      <input aria-label="批量设置分类" placeholder="新分类" value={target} onChange={e => setTarget(e.target.value)} />
      <button type="button" className="action" onClick={() => {
        replace(entries.map((e, i) => selected.has(i) ? { ...e, category: target.trim() } : e));
      }}>将选中的 {selected.size} 条移到此分类</button>
      <button type="button" className="action" onClick={() => {
        replace(entries.filter((_, i) => !selected.has(i)));
      }}>删除选中</button>
    </div>}
    {notice && <p role="status">{notice}</p>}
    {!entries.length && <p>还没有秘籍，可添加一条或批量粘贴。</p>}
    {entries.map((entry, i) => (category === null || entry.category === category) && <fieldset key={i} className="cheat-entry">
      <div className="cheat-row">
        <input type="checkbox" aria-label={"选择第 " + (i + 1) + " 条"} checked={selected.has(i)} onChange={e => {
          const next = new Set(selected);
          if (e.target.checked) next.add(i); else next.delete(i);
          setSelected(next);
        }} />
        <input aria-label="分类" placeholder="分类" value={entry.category} onChange={e => update(i, { category: e.target.value })} />
        <input aria-label="名称" placeholder="名称" value={entry.name} onChange={e => update(i, { name: e.target.value })} />
      </div>
      <textarea aria-label="秘籍内容" placeholder="秘籍或控制台命令（只复制，不执行）" rows={Math.min(8, entry.content.split("\n").length + 1)}
        value={entry.content} onChange={e => update(i, { content: e.target.value })} />
      <textarea aria-label="使用方式" placeholder="使用方式" rows={2} value={entry.usage} onChange={e => update(i, { usage: e.target.value })} />
      <div className="cheat-row">
        <button type="button" className="action" disabled={!entry.content} onClick={() => copy(copyable(entry, false), setNotice)}>复制秘籍</button>
        <button type="button" className="action" disabled={!entry.content} onClick={() => copy(copyable(entry, true), setNotice)}>复制含使用方式</button>
        <button type="button" className="action" onClick={() => replace(entries.filter((_, j) => j !== i))}>删除</button>
      </div>
    </fieldset>)}
  </div>;
}

/** Read-only text view with copy buttons, used in resource history. */
export function TextEntries({ entries }: { entries: TextEntry[] }) {
  const [notice, setNotice] = useState("");
  return <div className="cheat-editor">
    {notice && <p role="status">{notice}</p>}
    {entries.map((entry, i) => <div key={i} className="cheat-entry">
      <b>{[entry.category, entry.name].filter(Boolean).join(" · ") || "第 " + (i + 1) + " 条"}</b>
      <pre>{entry.content}</pre>
      {entry.usage && <p>用法：{entry.usage}</p>}
      <div className="cheat-row">
        <button type="button" className="action" onClick={() => copy(copyable(entry, false), setNotice)}>复制秘籍</button>
        <button type="button" className="action" onClick={() => copy(copyable(entry, true), setNotice)}>复制含使用方式</button>
      </div>
    </div>)}
  </div>;
}

function RevisionForm({ revision, kind, onChange }: { revision: Revision; kind: string; onChange: (r: Revision) => void }) {
  const text = (key: Exclude<keyof Revision, "tags" | "entries">, title: string, type = "text") =>
    <Field label={title}><input type={type} value={revision[key]} onChange={e => onChange({ ...revision, [key]: e.target.value })} /></Field>;
  return <div className="cheat-fields">
    {text("name", "名称")}
    {text("author", "作者")}
    {text("author_url", "作者主页", "url")}
    {text("source_url", "来源链接", "url")}
    {text("release", "资源版本")}
    {text("game_name", "适用游戏名称")}
    {text("channel", "渠道")}
    {text("game_version", "适用游戏版本")}
    <Field label="标签（逗号分隔）"><input value={revision.tags.join(", ")}
      onChange={e => onChange({ ...revision, tags: e.target.value.split(/[,，]/).map(t => t.trim()).filter(Boolean) })} /></Field>
    <Field label="说明"><textarea rows={2} value={revision.instructions} onChange={e => onChange({ ...revision, instructions: e.target.value })} /></Field>
    <Field label="个人备注"><textarea rows={2} value={revision.notes} onChange={e => onChange({ ...revision, notes: e.target.value })} /></Field>
    {kind === "text" && <TextEditor entries={revision.entries} onChange={entries => onChange({ ...revision, entries })} />}
  </div>;
}

function Ready({ preview, source, catalog, game, done, cancel, changeEntry }: {
  preview: Extract<Preview, { status: "ready" }>; source: Source; catalog: Catalog; game?: Entry;
  done: (message: string) => Promise<void>; cancel: () => void; changeEntry: () => void;
}) {
  const [revision, setRevision] = useState(preview.revision);
  const [target, setTarget] = useState<string>(String(preview.game ?? game?.id ?? ""));
  const [resource, setResource] = useState(preview.resource ?? "");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const suggestions = suggestGames(catalog.games, [revision.game_name, revision.name, name(source)])
    .filter(g => String(g.id) !== target).slice(0, 3);
  const chosen = catalog.games.find(g => String(g.id) === target);
  const appendable = catalog.resources.filter(r => r.metadata.kind === preview.kind || r.metadata.kind === "link");
  const appendTo = appendable.find(r => r.id === resource);
  const conflict = appendTo && chosen && appendTo.entry_id !== null && appendTo.entry_id !== chosen.entry_id;
  async function submit() {
    setBusy(true);
    setError("");
    try {
      await invoke<string>("import_cheat", { request: {
        source, fingerprint: preview.fingerprint, revision,
        game: target ? Number(target) : null, resource: resource || null,
      } });
      await done("已导入「" + revision.name + "」，未运行任何文件");
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }
  return <section className="cheat-resource" aria-label="导入预览">
    <div className="cheat-row">
      <h3>预览 · {kinds[preview.kind]} · {name(source)}</h3>
      <small title={preview.fingerprint}>内容指纹 {preview.fingerprint.slice(-12)}</small>
    </div>
    {preview.entry && <div className="cheat-row">
      <p>启动入口：<b>{preview.entry}</b>（仅记录，导入时不会运行）</p>
      {source.entry && <button type="button" className="action" onClick={changeEntry}>更换入口</button>}
    </div>}
    {preview.files.length > 0 && <details open={preview.files.length <= 12}>
      <summary>文件树（{preview.files.length} 个文件）</summary>
      <ul className="cheat-tree">{preview.files.map(([path, bytes]) =>
        <li key={path}>{path === preview.entry ? "▶ " : ""}{path} <small>{size(bytes)}</small></li>)}</ul>
    </details>}
    {preview.readme && <details><summary>README</summary><pre>{preview.readme}</pre></details>}
    {preview.features > 0 && <p>清单含 {preview.features} 项功能说明，兼容性标为待验证。</p>}
    {preview.duplicates.length > 0 && <div role="note" className="cheat-duplicates">
      <b>发现可能重复的资源</b>
      {preview.duplicates.map(d => <p key={d.resource_id}>
        「{d.name}」：{d.identical ? "内容完全相同" : d.shared_files ? "共享 " + d.shared_files + " 个相同文件" : ""}
        {d.same_source ? (d.identical || d.shared_files ? "，" : "") + "来源链接相同" : ""}。
        相同文件只存储一份，作者和说明各自保留。
        {appendable.some(r => r.id === d.resource_id) && <button type="button" className="action"
          onClick={() => setResource(d.resource_id)}>追加为此资源的新版本</button>}
      </p>)}
    </div>}
    <div className="cheat-row">
      <select aria-label="关联游戏" value={target} onChange={e => setTarget(e.target.value)}>
        <option value="">暂不关联游戏</option>
        {catalog.games.map(g => <option key={g.id} value={g.id}>{label(g)}</option>)}
      </select>
      {suggestions.map(g => <button type="button" key={g.id} className="action" onClick={() => setTarget(String(g.id))}>
        可能匹配：{label(g)}</button>)}
    </div>
    <small>名称相近只作为建议，同名不同渠道请手动确认。</small>
    <div className="cheat-row">
      <select aria-label="导入方式" value={resource} onChange={e => setResource(e.target.value)}>
        <option value="">作为新资源导入</option>
        {appendable.map(r => <option key={r.id} value={r.id}>追加到「{r.metadata.name}」· {r.id.slice(0, 8)}</option>)}
      </select>
    </div>
    {conflict && <p role="alert">该资源已关联其他游戏，请改选游戏或作为新资源导入。</p>}
    <RevisionForm revision={revision} kind={preview.kind} onChange={setRevision} />
    {error && <p role="alert">{error}</p>}
    <div className="cheat-row">
      <button type="button" className="action" disabled={busy || !!conflict || !revision.name.trim()} onClick={submit}>
        {busy ? "导入中…" : "确认导入"}</button>
      <button type="button" className="action" disabled={busy} onClick={cancel}>取消（不改动资源库）</button>
    </div>
  </section>;
}

/** Drop or choose CT, EXE, ZIP, folders, TXT, manifest.json or .url shortcuts; paste links. */
export function Importer({ catalog, game, refresh, close, initial }: {
  catalog: Catalog; game?: Entry; refresh: () => Promise<void>; close: () => void;
  /** Sources to preview at once, such as the package a launcher-run Agent just left. */
  initial?: string[];
}) {
  const [queue, setQueue] = useState<Source[]>(
    () => (initial ?? []).map(path => ({ path, url: null, entry: null })));
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [hover, setHover] = useState(false);
  const [url, setUrl] = useState("");
  const [entry, setEntry] = useState("");
  const current = queue[0];
  const loading = useRef(0);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    webview().onDragDropEvent(({ payload }) => {
      if (payload.type === "drop") {
        setHover(false);
        const paths = payload.paths ?? [];
        if (paths.length) setQueue(q => [...q, ...paths.map(path => ({ path, url: null, entry: null }))]);
      } else setHover(payload.type !== "leave");
    }).then(stop => disposed ? stop() : unlisten = stop, reason => setError("无法接收拖放：" + String(reason)));
    return () => { disposed = true; unlisten?.(); };
  }, []);

  useEffect(() => {
    setPreview(null);
    setError("");
    setEntry("");
    if (!current) return;
    const token = ++loading.current;
    invoke<Preview>("preview_cheat", { source: current }).then(
      result => { if (token === loading.current) setPreview(result); },
      reason => { if (token === loading.current) setError(String(reason)); });
  }, [current]);

  const next = () => setQueue(q => q.slice(1));
  const replace = (source: Source) => setQueue(q => [source, ...q.slice(1)]);
  async function choose(kind: "cheat_file" | "cheat_folder") {
    try {
      const path = await invoke<string | null>("choose_path", { kind });
      if (path) setQueue(q => [...q, { path, url: null, entry: null }]);
    } catch (reason) {
      setError(String(reason));
    }
  }
  return <section className="cheat-import" aria-label="导入金手指">
    <div className="cheat-row">
      <h3>导入金手指{game ? " · " + label(game) : ""}</h3>
      <button type="button" className="action" onClick={close}>关闭导入</button>
    </div>
    <div className={"cheat-drop" + (hover ? " hover" : "")}>
      <p>将 CT、EXE、ZIP、目录、TXT、manifest.json 或网址快捷方式（.url）拖到此窗口，可一次拖入多项。
        预览只读取内容，不会运行或打开任何文件。</p>
      <div className="cheat-row">
        <button type="button" className="action" onClick={() => choose("cheat_file")}>选择文件…</button>
        <button type="button" className="action" onClick={() => choose("cheat_folder")}>选择目录…</button>
        <input type="url" aria-label="粘贴来源链接" placeholder="或粘贴链接 https://…" value={url} onChange={e => setUrl(e.target.value)} />
        <button type="button" className="action" disabled={!url.trim()} onClick={() => {
          setQueue(q => [...q, { path: null, url: url.trim(), entry: null }]);
          setUrl("");
        }}>预览链接</button>
      </div>
      <small>浏览器中的链接无法直接拖入，请先拖到桌面生成 .url 文件或复制粘贴。</small>
    </div>
    {status && <p role="status">{status}</p>}
    {queue.length > 1 && <p>待预览 {queue.length - 1} 项：{queue.slice(1).map(name).join("、")}</p>}
    {current && !preview && !error && <p role="status">正在读取 {name(current)}…</p>}
    {current && error && <div className="cheat-resource">
      <p role="alert">无法导入 {name(current)}：{error}</p>
      <div className="cheat-row"><button type="button" className="action" onClick={next}>跳过</button></div>
    </div>}
    {current && preview?.status === "choose_entry" && <section className="cheat-resource" aria-label="选择入口">
      <h3>{name(current)} 有 {preview.candidates.length} 个可能的入口，请选择一个</h3>
      {preview.candidates.map(c => <label key={c} className="cheat-row">
        <input type="radio" name="entry" value={c} checked={entry === c} onChange={() => setEntry(c)} />{c}</label>)}
      <details><summary>全部文件（{preview.files.length}）</summary>
        <ul className="cheat-tree">{preview.files.map(f => <li key={f}>{f}</li>)}</ul></details>
      <div className="cheat-row">
        <button type="button" className="action" disabled={!entry} onClick={() => replace({ ...current, entry })}>使用此入口预览</button>
        <button type="button" className="action" onClick={next}>取消（不改动资源库）</button>
      </div>
    </section>}
    {current && preview?.status === "ready" && <Ready key={preview.fingerprint + current.entry} preview={preview}
      source={current} catalog={catalog} game={game} changeEntry={() => replace({ ...current, entry: null })} cancel={() => { setStatus("已取消 " + name(current)); next(); }}
      done={async message => { setStatus(message); await refresh(); next(); }} />}
  </section>;
}

/** Creates a new text resource, or saves edits to a text version as a personal version. */
export function TextCheatForm({ initial, title, save, cancel, renameable = true }: {
  initial: { name: string; entries: TextEntry[] }; title: string; cancel: () => void; renameable?: boolean;
  save: (name: string, entries: TextEntry[]) => Promise<boolean>;
}) {
  const [name, setName] = useState(initial.name);
  const [entries, setEntries] = useState(initial.entries.length ? initial.entries : [blank()]);
  const [busy, setBusy] = useState(false);
  return <section className="cheat-resource" aria-label={title}>
    <h3>{title}</h3>
    <input aria-label="资源名称" placeholder="资源名称" value={name} disabled={!renameable} onChange={e => setName(e.target.value)} />
    {!renameable && <small>保存后另存为个人版本，原版本保持不变。</small>}
    <TextEditor entries={entries} onChange={setEntries} />
    <div className="cheat-row">
      <button type="button" className="action" disabled={busy || !name.trim() || !entries.some(e => e.content.trim())}
        onClick={async () => { setBusy(true); if (!await save(name, entries)) setBusy(false); }}>保存</button>
      <button type="button" className="action" disabled={busy} onClick={cancel}>取消</button>
    </div>
  </section>;
}
