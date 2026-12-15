import { useEffect, useState } from "react";
import type { Item, Timing, Version } from "./cheat-library";

const invoke = <T,>(command: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(command, args);

interface CheatEngine {
  state: "not_found" | "detected" | "chosen" | "stale";
  engine: string | null;
  engine_version: string | null;
  entry: string | null;
  entry_version: string | null;
  configured: string | null;
}

const states = {
  not_found: "未找到，可安装后重新检测或手动选择",
  detected: "已自动发现",
  chosen: "使用本机手动选择的路径",
  stale: "手动选择的路径已失效，请重新选择或改用自动发现",
};

export function timingLabel(timing: Timing) {
  switch (timing.mode) {
    case "before_game": return "游戏启动前打开";
    case "after_game": return "游戏启动后打开";
    case "delay": return `游戏启动 ${timing.seconds} 秒后打开`;
    case "manual": return "仅手动打开";
  }
}

/** Global CE settings. The path is stored on this device only. */
export function CeSettings() {
  const [ce, setCe] = useState<CheatEngine>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function run(task: () => Promise<CheatEngine | void>) {
    setBusy(true);
    setError("");
    try {
      const result = await task();
      if (result) setCe(result);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }
  const detect = () => run(() => invoke<CheatEngine>("cheat_engine_status"));
  useEffect(() => { void detect(); }, []);
  async function choose() {
    const path = await invoke<string | null>("choose_path", { kind: "cheat_engine" });
    if (path) return invoke<CheatEngine>("choose_cheat_engine", { path });
  }
  return <details className="cheat-resource">
    <summary>Cheat Engine 设置（本机）{ce && " · " + states[ce.state].split("，")[0]}</summary>
    {ce && <>
      <p role="status">{states[ce.state]}</p>
      {ce.configured && <p>本机选择：{ce.configured}</p>}
      {ce.engine && <p>打开表格的程序：{ce.engine} · 版本 {ce.engine_version ?? "未知"}</p>}
      {ce.entry && ce.entry !== ce.engine && <p>关联入口：{ce.entry} · 版本 {ce.entry_version ?? "未知"}（入口会转交给引擎后退出，版本可能与引擎不同）</p>}
    </>}
    {error && <p role="alert">{error}</p>}
    <div className="cheat-row">
      <button className="action" disabled={busy} onClick={detect}>重新检测</button>
      <button className="action" disabled={busy} onClick={() => run(choose)}>手动选择…</button>
      {ce?.configured && <button className="action" disabled={busy}
        onClick={() => run(() => invoke<CheatEngine>("choose_cheat_engine", { path: null }))}>改用自动发现</button>}
      <button className="action" disabled={busy} onClick={() => run(() => invoke("open_cheat_engine_site"))}>打开官网</button>
    </div>
    <small>启动器不捆绑 CE，不会提权或更改安全设置。发现 CE 不代表信任任何表格，CE 的脚本提示和 Windows 授权提示都会保留。</small>
  </details>;
}

interface TrustReview {
  author: string;
  author_url: string;
  source_url: string;
  fingerprint: string;
  entry: string;
  files: string[];
  trusted: boolean;
}

interface ToolCheck { program: string; args: string[]; timing: Timing }

function TimingForm({ item, save }: { item: Item; save: (timing: Timing) => Promise<boolean> }) {
  const timing = item.timing ?? { mode: "after_game" };
  const [mode, setMode] = useState<Timing["mode"]>(timing.mode);
  const [seconds, setSeconds] = useState(timing.mode === "delay" ? timing.seconds : 10);
  const next: Timing = mode === "delay" ? { mode, seconds } : { mode };
  const changed = JSON.stringify(next) !== JSON.stringify(timing);
  return <div className="cheat-row">
    <select aria-label="Trainer 启动顺序" value={mode} onChange={e => setMode(e.target.value as Timing["mode"])}>
      {(["after_game", "before_game", "delay", "manual"] as const).map(m =>
        <option key={m} value={m}>{m === "delay" ? "游戏启动后延迟" : timingLabel({ mode: m, seconds: 0 } as Timing)}{m === "after_game" && "（默认）"}</option>)}
    </select>
    {mode === "delay" && <input type="number" aria-label="延迟秒数" min={1} max={600} value={seconds}
      onChange={e => setSeconds(Number(e.target.value))} />}
    <button className="action" disabled={!changed} onClick={() => save(next)}>保存启动顺序</button>
  </div>;
}

/** Local trust, trainer timing and a dry run. Nothing here starts a tool. */
export function ToolPanel({ item, version, saveTiming }: {
  item: Item; version: Version; saveTiming: (timing: Timing) => Promise<boolean>;
}) {
  const [review, setReview] = useState<TrustReview>();
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const ids = { resource: item.id, version: version.id };
  async function run(task: () => Promise<string>) {
    setBusy(true);
    try {
      setStatus(await task());
    } catch (reason) {
      setStatus("✕ " + String(reason));
    } finally {
      setBusy(false);
    }
  }
  const load = async () => {
    const result = await invoke<TrustReview>("review_cheat_trust", ids);
    setReview(result);
    return result.trusted ? "本机已信任此内容" : "本机尚未信任此内容，请核对后确认";
  };
  return <details>
    <summary>本机信任与运行设置</summary>
    {item.timing && <TimingForm key={JSON.stringify(item.timing)} item={item} save={saveTiming} />}
    {item.metadata.kind === "ct" && <small>CT 在游戏启动后交给 CE 打开，CE 路径见全局页的 Cheat Engine 设置。</small>}
    {review && <section className="cheat-version">
      <p>作者：{review.author || "未知"}{review.author_url && " · " + review.author_url}</p>
      <p>来源：{review.source_url || "未记录"}</p>
      <p>入口：{review.entry} · 共 {review.files.length} 个文件</p>
      {review.files.length > 1 && <p>{review.files.join("\n")}</p>}
      <p>内容指纹：<code>{review.fingerprint}</code></p>
      <small>信任只保存在本机，不会同步或导出。入口、依赖或任何可执行内容变化后需要重新确认。确认不代表兼容，也不会跳过 CE 脚本提示或 Windows 授权。</small>
      <div className="cheat-row">
        {review.trusted
          ? <button className="action" disabled={busy} onClick={() => run(async () => {
            await invoke("revoke_cheat_trust", { fingerprint: review.fingerprint });
            return "已撤销本机信任 · " + await load();
          })}>撤销本机信任</button>
          : <button className="action" disabled={busy} onClick={() => run(async () => {
            await invoke("confirm_cheat_trust", { ...ids, fingerprint: review.fingerprint });
            return "已确认 · " + await load();
          })}>确认在本机信任此指纹</button>}
      </div>
    </section>}
    <div className="cheat-row">
      <button className="action" disabled={busy} onClick={() => run(load)}>{review ? "重新核对" : "查看作者、来源与指纹"}</button>
      <button className="action" disabled={busy} onClick={() => run(async () => {
        const check = await invoke<ToolCheck>("check_cheat_tool", ids);
        return `✓ 可以运行：${check.program}${check.args.length ? " 打开 " + check.args.join(" ") : ""} · ${timingLabel(check.timing)}`;
      })}>运行前检查</button>
    </div>
    {status && <p role="status">{status}</p>}
    <small>运行前检查只复核当前副本、本机信任和 CE，不会启动任何程序。随游戏启动将在存档保护完成后开放。</small>
  </details>;
}
