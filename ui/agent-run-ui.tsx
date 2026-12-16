import { useCallback, useEffect, useRef, useState } from "react";
import {
  canCancel, canOpen, canPrepare, canRun, duration, hasBody, phaseLabel, statusLabels, summaryText,
  viewForGame, type RunView,
} from "./agent-run";

const invoke = <T,>(command: string, args?: object) => window.__TAURI__.core.invoke<T>(command, args);

/** How often the page reads the run while it runs: enough to follow the log, light on the UI. */
const POLL_MS = 700;

interface Suggestion { agent: string; path: string; command: string }
interface Template { command: string; example: boolean }

async function copy(text: string, done: (message: string) => void) {
  try {
    await navigator.clipboard.writeText(text);
    done("已复制摘要，未导入、未执行任何内容");
  } catch (error) {
    done("复制失败：" + String(error));
  }
}

/**
 * The command template this device runs, an editable field, a 「检测安装位置」 button that only
 * fills a suggestion, and 「保存」. Nothing is detected, chosen or run without the player.
 */
export function AgentSettings() {
  const [template, setTemplate] = useState<Template>();
  const [command, setCommand] = useState("");
  const [found, setFound] = useState<Suggestion[] | null>(null);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  const load = (next: Template) => {
    setTemplate(next);
    setCommand(next.command);
  };
  useEffect(() => {
    invoke<Template>("agent_settings").then(load, reason => setStatus("无法读取设置 · " + String(reason)));
  }, []);

  const saved = template && template.command === command && !template.example;
  return <details className="cheat-resource">
    <summary>Agent 命令模板（本机）{template && " · " + (template.example ? "示例，未验证" : "已保存")}</summary>
    <p>启动器按这个模板拉起外部 Agent，不内置模型、不保存密钥。<code>{"{prompt}"}</code> 会替换成提示词文件的绝对路径；
      没有占位符时提示词经标准输入传入。命令不经过 shell，<code>&amp;</code>、<code>|</code>、<code>&gt;</code> 都按普通字符处理。</p>
    <div className="cheat-row">
      <input aria-label="命令模板" spellCheck={false} value={command}
        placeholder="codex exec --skip-git-repo-check -" onChange={e => setCommand(e.target.value)} />
    </div>
    {template?.example && <p role="note">当前是随附的示例，未经验证。填入你自己的命令后点「保存」。</p>}
    {saved && <p role="status">已保存为本机模板。</p>}
    <div className="cheat-row">
      <button className="action" disabled={busy || !command.trim() || command === template?.command}
        onClick={async () => {
          setBusy(true);
          setStatus("");
          try {
            load(await invoke<Template>("save_agent_settings", { command }));
            setStatus("已保存，仅本机生效");
          } catch (reason) {
            setStatus("保存失败 · " + String(reason));
          } finally {
            setBusy(false);
          }
        }}>保存</button>
      <button className="action" disabled={busy} onClick={async () => {
        setBusy(true);
        setStatus("");
        try {
          setFound(await invoke<Suggestion[]>("detect_agents"));
        } catch (reason) {
          setStatus("检测失败 · " + String(reason));
        } finally {
          setBusy(false);
        }
      }}>检测安装位置</button>
    </div>
    {found && !found.length && <p role="status">没有在常见位置找到 codex 或 claude 的安装。可以手动填写完整命令。</p>}
    {!!found?.length && <section>
      <p>找到 {found.length} 个可用的 Agent。检测只读取文件位置，以下命令未经验证：</p>
      {found.map(item => <div className="cheat-row" key={item.path}>
        <small>{item.agent} · {item.path}</small>
        <button className="action" onClick={() => { setCommand(item.command); setStatus("已填入建议，还要点「保存」才会生效"); }}>
          填入这个
        </button>
      </div>)}
    </section>}
    {status && <p role="status">{status}</p>}
  </details>;
}

/**
 * Reads the run on screen and follows it while it runs. The page owns this, so the import entry
 * of the running game can be greyed out even with the panel closed.
 */
export function useRun(): { view: RunView | null; read: () => void; error: string } {
  const [view, setView] = useState<RunView | null>(null);
  const [error, setError] = useState("");
  const polling = useRef(false);
  const read = useCallback(async () => {
    if (polling.current) return;
    polling.current = true;
    try {
      setView(await invoke<RunView>("agent_view"));
      setError("");
    } catch (reason) {
      setError("无法读取运行状态 · " + String(reason));
    } finally {
      polling.current = false;
    }
  }, []);
  useEffect(() => { void read(); }, [read]);
  useEffect(() => {
    if (view?.phase !== "running") return;
    const timer = setInterval(() => { void read(); }, POLL_MS);
    return () => clearInterval(timer);
  }, [view?.phase, read]);
  return { view, read, error };
}

/**
 * One launcher-run Agent for a single game: what will run, how it went, the log tail, the log
 * path and the package's validation. Importing stays the player's click in the import panel.
 */
export function RunPanel({ game, view, read, close, onImport }: {
  game?: { id: number; title: string };
  view: RunView | null;
  read: () => void;
  close: () => void;
  onImport: (manifest: string) => void;
}) {
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  // Opening the panel for a game with no run at all fills its prompt straight away, so the whole
  // command line is on screen before 「运行」 is pressed. A summary already there is left alone.
  const opened = useRef<string | null>(null);

  async function act(command: string, args?: Record<string, unknown>) {
    setBusy(true);
    setStatus("");
    try {
      await invoke<RunView>(command, args);
      read();
    } catch (reason) {
      setStatus("操作失败 · " + String(reason));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    if (!game || !view || opened.current === String(game.id)) return;
    if (view.phase !== "idle") {
      opened.current = String(game.id);
      return;
    }
    opened.current = String(game.id);
    void act("agent_prepare", { game: game.id });
  }, [game?.id, view?.phase]);

  if (!game) {
    return <section className="cheat-editor" role="group" aria-label="代跑">
      <p>代跑针对单款游戏。请先在游戏库里选择一款游戏，再从它的金手指页运行。</p>
    </section>;
  }

  // A run for another game belongs to that game's panel, so this one shows its own empty state.
  const shown = viewForGame(view, game.id);
  const text = shown ? summaryText(shown) : "";
  return <section className="cheat-editor" role="group" aria-label="代跑">
    <div className="cheat-row">
      <h3>代跑 · {game.title}{shown && shown.phase !== "idle" ? " · " + phaseLabel(shown) : ""}</h3>
      <button className="action" onClick={close}>关闭</button>
    </div>
    <p>启动器用设置里的命令模板拉起外部 Agent，找金手指导出资源包。运行期间这里显示状态和日志尾部；
      导入仍要你在导入面板里确认。复制提示词的做法一直可用。</p>
    <div className="cheat-row">
      <button className="action" disabled={busy || !shown || !canPrepare(shown)}
        onClick={() => act("agent_prepare", { game: game.id })}>准备运行</button>
      <button className="action" disabled={busy || !shown || !canRun(shown)} onClick={() => act("agent_start")}>运行</button>
      <button className="action" disabled={busy || !shown || !canCancel(shown)} onClick={() => act("agent_cancel")}>取消</button>
      <button className="action" disabled={!shown || !canOpen(shown)}
        onClick={() => shown?.runDir && void invoke("agent_open", { directory: shown.runDir })
          .catch(reason => setStatus("无法打开运行目录 · " + String(reason)))}>打开目录</button>
      <button className="action" disabled={!text}
        onClick={() => copy(text, setStatus)}>复制</button>
      <button className="action" disabled={!shown?.canImport}
        onClick={() => shown?.manifestPath && onImport(shown.manifestPath)}>带入导入预览</button>
      {shown?.phase === "finished" && <button className="action" disabled={busy}
        onClick={() => act("agent_discard")}>清除摘要</button>}
    </div>
    {status && <p role="status">{status}</p>}
    {!shown && <p role="status">正在读取运行状态…</p>}
    {shown && !hasBody(shown) && <p role="status">还没有准备运行。点「准备运行」会填好这款游戏的提示词，并显示将执行的完整命令行。</p>}
    {shown && hasBody(shown) && <>
      {shown.error && <p role="alert">{shown.error}</p>}
      {shown.notice && <p role="note">{shown.notice}</p>}
      {shown.command && <section>
        <b>将执行的命令</b>
        <pre>{shown.command}</pre>
        {shown.viaStdin && <small>提示词经标准输入传入。提示词文件：{shown.promptPath}</small>}
      </section>}
      <p role="status">{shown.hint}</p>
      {shown.phase !== "prepared" && <section>
        <b>结果</b>
        <p>
          {shown.status ? statusLabels[shown.status] : phaseLabel(shown)}
          {shown.exitCode !== null && " · 返回码 " + shown.exitCode}
          {shown.durationMs !== null && " · " + duration(shown.durationMs)}
        </p>
        {shown.logPath && <p>日志：<code>{shown.logPath}</code></p>}
        {shown.runDir && <p>运行目录：<code>{shown.runDir}</code></p>}
        {shown.validation && <p>
          校验：{shown.validation.errors.length
            ? "未通过，共 " + shown.validation.errors.length + " 项"
            : "通过，可带入导入预览"}
        </p>}
        {shown.validation?.errors.map((problem, i) => <p role="alert" key={i}>{problem.code} · {problem.message}</p>)}
      </section>}
      {/* The tail is shown as it arrives, so a run that never ends still says what it is doing. */}
      {(shown.logTail.length > 0 || shown.phase === "running") && <section>
        <b>日志末尾{shown.phase === "running" ? "（运行中）" : ""}</b>
        <pre>{shown.logTail.length ? shown.logTail.join("\n") : "（还没有输出）"}</pre>
      </section>}
    </>}
    <p><small>代跑只在运行目录里写文件，不接触游戏库；每次结束都可以随时丢弃。</small></p>
  </section>;
}
