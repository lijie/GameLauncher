import { createRoot } from "react-dom/client";
import { useEffect, useMemo, useRef, useState } from "react";
import { preferredTheme } from "./appearance";
import type { TextEntry } from "./cheat-import";
import {
  collisions, keyOptions, latestOnly, minOpacity, shortcutLabel,
  type Layout, type Sheet, type SheetResource, type Shortcut,
} from "./reference";

interface TauriEvents {
  event: { listen<T>(event: string, handler: (event: { payload: T }) => void): Promise<() => void> };
}
const tauri = window.__TAURI__ as unknown as typeof window.__TAURI__ & TauriEvents;
const invoke = <T,>(command: string, args?: object) => tauri.core.invoke<T>(command, args);

interface State { layout: Layout; hotkey_error: string | null; fullscreen: boolean }
interface GameChoice { id: number; title: string }

const kinds = { ct: "CT", text: "文本秘籍", trainer: "Trainer", link: "仅链接" };
const sourceStates: Partial<Record<SheetResource["source_status"], string>> = {
  login_required: "来源需要登录", unreachable: "来源暂不可达", dead: "来源已失效",
};

document.documentElement.dataset.theme = preferredTheme();

function applyOpacity(opacity: number) {
  document.documentElement.style.setProperty("--reference-opacity", String(opacity));
}

async function copy(text: string, done: (message: string) => void) {
  try {
    await navigator.clipboard.writeText(text);
    done("已复制");
  } catch (error) {
    done("复制失败：" + String(error));
  }
}

function Entry({ entry, notify }: { entry: TextEntry; notify: (message: string) => void }) {
  return <div className="entry">
    <div className="row">
      <b>{entry.name || "未命名"}</b>
      {entry.category && <small>{entry.category}</small>}
      <button type="button" onClick={() => copy(entry.content, notify)} aria-label={"复制秘籍 " + entry.name}>复制</button>
    </div>
    <pre>{entry.content}</pre>
    {entry.usage && <small>使用方式：{entry.usage}</small>}
  </div>;
}

function Resource({ item, shortcut, notify }: { item: SheetResource; shortcut: Shortcut | null; notify: (message: string) => void }) {
  const version = item.version;
  const clashing = new Set(collisions(shortcut, version?.features ?? []));
  const source = sourceStates[item.source_status];
  return <section className="resource" aria-label={item.name}>
    <h2>{item.name}{item.default && <small> · 默认</small>}</h2>
    <p className="meta">
      {kinds[item.kind]}
      {version && " · " + (version.release || "未标版本")}
      {version?.game_version && " · 适用 " + version.game_version}
      {item.author && " · 作者 " + item.author}
      {item.source_url && <> · 出处 {item.source_url}</>}
      {source && " · " + source}
    </p>
    {item.notes && <p className="meta">备注：{item.notes}</p>}
    {!version && <p className="muted">暂无版本，只收藏了链接。</p>}
    {version?.instructions && <p>{version.instructions}</p>}
    {!!version?.features.length && <table>
      <thead><tr><th>功能</th><th>快捷键</th><th>备注与出处</th></tr></thead>
      <tbody>{version.features.map((feature, index) => <tr key={index}>
        <td>{feature.zh || feature.original}{feature.zh && feature.original && feature.zh !== feature.original &&
          <><br /><small>{feature.original}</small></>}</td>
        <td>{feature.hotkey && <kbd className={clashing.has(feature) ? "clash" : undefined}
          title={clashing.has(feature) ? "与速查窗口切换键相同，按下时只会切换窗口" : undefined}>{feature.hotkey}</kbd>}</td>
        <td>{feature.note}{feature.note && feature.source && <br />}{feature.source && <small>出处：{feature.source}</small>}</td>
      </tr>)}</tbody>
    </table>}
    {version?.entries.map((entry, index) => <Entry key={index} entry={entry} notify={notify} />)}
  </section>;
}

function Settings({ layout, saved, close }: { layout: Layout; saved: (layout: Layout) => void; close: () => void }) {
  const [opacity, setOpacity] = useState(layout.opacity);
  const [enabled, setEnabled] = useState(!!layout.shortcut);
  const [shortcut, setShortcut] = useState<Shortcut>(layout.shortcut ?? { key: 112, ctrl: true, alt: true, shift: false });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => applyOpacity(opacity), [opacity]);

  async function save() {
    setBusy(true);
    setError("");
    try {
      saved(await invoke<Layout>("reference_configure", {
        opacity, onTop: layout.on_top, shortcut: enabled ? shortcut : null,
      }));
      close();
    } catch (failure) {
      setError(String(failure));
    } finally {
      setBusy(false);
    }
  }
  const modifier = (key: "ctrl" | "alt" | "shift") =>
    <label><input type="checkbox" checked={shortcut[key]} disabled={!enabled}
      onChange={event => setShortcut({ ...shortcut, [key]: event.target.checked })} />{key[0].toUpperCase() + key.slice(1)}</label>;
  return <div className="settings" role="group" aria-label="速查窗口设置">
    <label>透明度
      <input type="range" min={minOpacity * 100} max={100} value={Math.round(opacity * 100)}
        onChange={event => setOpacity(event.target.valueAsNumber / 100)} aria-valuetext={Math.round(opacity * 100) + "%"} />
      {Math.round(opacity * 100)}%
    </label>
    <div className="row">
      <label><input type="checkbox" checked={enabled} onChange={event => setEnabled(event.target.checked)} />全局切换键</label>
      {modifier("ctrl")}{modifier("alt")}{modifier("shift")}
      <select aria-label="按键" value={shortcut.key} disabled={!enabled}
        onChange={event => setShortcut({ ...shortcut, key: Number(event.target.value) })}>
        {keyOptions.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
      </select>
    </div>
    <small>切换键在全系统生效，游戏收不到这次按键。可选功能键，或 Ctrl/Alt 搭配字母或数字。</small>
    {error && <p role="alert">{error}</p>}
    <div className="row">
      <button type="button" onClick={close}>取消</button>
      <button type="button" disabled={busy} onClick={save}>保存</button>
    </div>
  </div>;
}

function Reference() {
  const [state, setState] = useState<State | null>(null);
  const [games, setGames] = useState<GameChoice[]>([]);
  const [game, setGame] = useState<number | null>(null);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [settings, setSettings] = useState(false);
  // Set once the launcher has named a game, so the slower initial state cannot replace it.
  const announced = useRef(false);
  const loadSheet = useMemo(() => latestOnly<Sheet>(next => { setSheet(next); setError(""); },
    failure => { setSheet(null); setError("无法读取金手指 · " + String(failure)); }), []);

  // Clear the previous game's content at once, then show only the answer for the newest choice.
  function choose(id: number | null) {
    setGame(id);
    setSheet(null);
    setError("");
    if (id !== null) void loadSheet(invoke<Sheet>("reference_sheet", { game: id }));
  }

  /** A game picked here is remembered, so the toggle key and a restart reopen it. */
  function pick(id: number | null) {
    announced.current = true;
    choose(id);
    void invoke("reference_choose", { game: id }).catch(failure => setError(String(failure)));
  }

  useEffect(() => {
    let live = true;
    const stops = [
      tauri.event.listen<number>("reference-game", ({ payload }) => {
        announced.current = true;
        choose(payload);
        void invoke<GameChoice[]>("reference_games").then(setGames, () => {});
      }),
      tauri.event.listen<boolean>("reference-fullscreen", ({ payload }) =>
        setState(current => current && { ...current, fullscreen: payload })),
    ];
    // Listen first, then read the state, so a game named in between is not lost.
    void Promise.all(stops).then(() => invoke<State>("reference_state")).then(next => {
      if (!live) return;
      setState(next);
      if (!announced.current) choose(next.layout.game);
    }, failure => setError(String(failure)));
    void invoke<GameChoice[]>("reference_games").then(setGames, () => {});
    return () => {
      live = false;
      for (const stop of stops) void stop.then(unlisten => unlisten());
    };
  }, []);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(""), 1800);
    return () => clearTimeout(timer);
  }, [notice]);

  const layout = state?.layout;
  // The saved opacity, also after the settings preview is cancelled.
  useEffect(() => { if (layout && !settings) applyOpacity(layout.opacity); }, [layout?.opacity, settings]);
  const clashes = sheet && layout ? collisions(layout.shortcut, sheet.resources.flatMap(r => r.version?.features ?? [])) : [];

  async function pin() {
    if (!layout) return;
    try {
      const next = await invoke<Layout>("reference_configure", { opacity: layout.opacity, onTop: !layout.on_top, shortcut: layout.shortcut });
      setState(current => current && { ...current, layout: next, hotkey_error: null });
    } catch (failure) {
      setError(String(failure));
    }
  }

  const choices = game !== null && !games.some(g => g.id === game) && sheet
    ? [{ id: sheet.game, title: sheet.title }, ...games] : games;
  return <div className="reference">
    <header data-tauri-drag-region>
      <h1 data-tauri-drag-region title="拖动以移动窗口">速查</h1>
      <select aria-label="切换游戏" value={game ?? ""} onChange={event => pick(event.target.value ? Number(event.target.value) : null)}>
        <option value="">选择游戏</option>
        {choices.map(choice => <option key={choice.id} value={choice.id}>{choice.title}</option>)}
      </select>
      <button type="button" aria-pressed={!!layout?.on_top} disabled={!layout} onClick={pin} title="保持在其他窗口上方">置顶</button>
      <button type="button" aria-expanded={settings} disabled={!layout} onClick={() => setSettings(!settings)}>设置</button>
      <button type="button" aria-label="隐藏速查窗口" onClick={() => void invoke("reference_hide")}>×</button>
    </header>
    <main aria-live="polite">
      {state?.fullscreen && <p className="notice" role="alert">
        当前游戏以独占全屏运行，速查窗口无法显示在游戏画面上方。请在游戏设置中改用窗口化或无边框窗口模式，或按 Alt+Tab 切换查看。</p>}
      {state?.hotkey_error && <p className="notice" role="alert">切换键未生效：{state.hotkey_error}。请在「设置」中换一个。</p>}
      {clashes.length > 0 && <p className="notice">
        切换键 {shortcutLabel(layout!.shortcut)} 与 {clashes.length} 项金手指快捷键相同，按下时只会切换速查窗口，游戏收不到这次按键。</p>}
      {notice && <p className="muted" role="status">{notice}</p>}
      {error && <p role="alert">{error}</p>}
      {game === null && !error && <p className="muted">选择一款游戏查看它的金手指。</p>}
      {game !== null && !sheet && !error && <p className="muted">读取中…</p>}
      {sheet && !sheet.resources.length && <p className="muted">这款游戏还没有关联金手指。可在启动器的「金手指」页添加。</p>}
      {sheet?.resources.map(item => <Resource key={item.id} item={item} shortcut={layout?.shortcut ?? null} notify={setNotice} />)}
    </main>
    {settings && layout && <Settings layout={layout} close={() => setSettings(false)}
      saved={next => setState(current => current && { ...current, layout: next, hotkey_error: null })} />}
    <footer>普通置顶窗口，不注入游戏。切换键 {shortcutLabel(layout?.shortcut ?? null)}</footer>
  </div>;
}

createRoot(document.querySelector("#reference")!).render(<Reference />);
