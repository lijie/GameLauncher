import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Catalog, Entry } from "./cheat-library";
import { blankFields, copyable, fieldLabels, statusLabels, templates, type Fields, type PromptItem } from "./cheat-prompts";

const invoke = <T,>(command: string, args?: object) => window.__TAURI__.core.invoke<T>(command, args);

interface Answer { fields: Fields; report: { items: PromptItem[]; errors: { message: string }[] } }

function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="cheat-field"><small>{label}</small>{children}</label>;
}

async function copy(text: string, done: (message: string) => void) {
  try {
    await navigator.clipboard.writeText(text);
    done("已复制，未执行、未导入任何内容");
  } catch (error) {
    done("复制失败：" + String(error));
  }
}

/**
 * Builds every prompt from the current game or the whole library, shows what was filled, and
 * copies one. Nothing is executed, imported or granted here; an Agent reads the copied text.
 *
 * The form starts from what the library filled, and only the fields the player actually edits are
 * sent back, so clearing one is respected instead of being refilled from the library.
 */
export function Prompts({ game, close, onRun }: {
  catalog: Catalog; game?: Entry; close: () => void; onRun?: () => void;
}) {
  const [fields, setFields] = useState<Fields>(blankFields);
  const [edited, setEdited] = useState<Fields>(blankFields);
  const [items, setItems] = useState<PromptItem[]>([]);
  const [errors, setErrors] = useState<string[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [chosen, setChosen] = useState<string[]>(templates);
  const seeded = useRef(false);

  // Only the fields the player changed travel back; the library fills the rest.
  const overrides = fieldLabels
    .filter(([key]) => edited[key] !== "")
    .map(([key]) => [key, edited[key]] as [string, string]);

  // Typing must not fire a fill per keystroke, so the fill waits for a pause.
  const key = JSON.stringify(overrides);
  useEffect(() => {
    if (!chosen.length) { setItems([]); setErrors([]); return; }
    let live = true;
    const timer = setTimeout(() => {
      setBusy(true);
      invoke<Answer>("cheat_prompts", { templates: chosen, game: game?.id ?? null, fields: overrides })
        .then(({ fields: filled, report }) => {
          if (!live) return;
          // Seed the form once from the library, so the player edits real values, not blanks.
          setFields(current => seeded.current ? current : filled);
          seeded.current = true;
          setItems(report.items);
          setErrors(report.errors.map(e => e.message));
        })
        .catch(reason => { if (live) { setItems([]); setErrors([String(reason)]); } })
        .finally(() => { if (live) setBusy(false); });
    }, 350);
    return () => { live = false; clearTimeout(timer); };
  }, [game?.id, chosen, key]);

  const shown = open ? items.find(item => item.template === open) : undefined;
  const toggle = (template: string) => {
    setOpen(null);
    setNotice("");
    setChosen(list => list.includes(template) ? list.filter(t => t !== template) : [...list, template]);
  };
  const show = (item: PromptItem) => setOpen(open === item.template ? null : item.template);

  return <section className="cheat-editor" role="group" aria-label="批量提示词">
    <div className="cheat-row">
      <h3>Agent 提示词{game ? " · " + game.title : " · 整个库"}</h3>
      <button className="action" onClick={close}>关闭</button>
    </div>
    <p>选择模板并补充字段，然后复制交给外部 Agent。启动器不内置模型，也不会上传这些内容。</p>
    {game && onRun && <div className="cheat-row">
      <button className="action" onClick={onRun}>运行…</button>
      <small>启动器用设置里的命令模板代为运行这一款游戏的 {templates[0]}，运行前会显示将执行的完整命令行。</small>
    </div>}
    <div className="cheat-row">
      {templates.map(template => <button key={template} className="action" aria-pressed={chosen.includes(template)}
        onClick={() => toggle(template)}>
        {chosen.includes(template) ? "✓ " : ""}{template}
      </button>)}
    </div>
    <div className="cheat-fields">
      {fieldLabels.map(([key, text]) => <Field key={key} label={text}>
        <textarea rows={2} aria-label={text} value={fields[key]}
          onChange={e => {
            const value = e.target.value;
            setFields({ ...fields, [key]: value });
            setEdited({ ...edited, [key]: value });
          }} />
      </Field>)}
    </div>
    {errors.length > 0 && <p role="alert">{errors.join("；")}</p>}
    {busy && <p role="status">生成中…</p>}
    {!chosen.length && <p role="status">没有选择模板，请至少选择一个。</p>}
    {items.map(item => <article key={item.template} className="cheat-resource">
      <div className="cheat-row">
        <b>{item.title}</b>
        <small>{item.file} · {statusLabels[item.status]}</small>
        <button className="action" aria-pressed={open === item.template} aria-expanded={open === item.template}
          onClick={() => show(item)}>
          {open === item.template ? "收起" : "预览"}
        </button>
        <button className="action" disabled={!copyable(item)}
          onClick={() => item.text && copy(item.text, setNotice)}>复制</button>
      </div>
      {shown?.template === item.template && item.text && <pre>{item.text}</pre>}
      {item.status === "needs_game" && <small>从「单款游戏」打开金手指页，或在上方填写游戏名后再复制。</small>}
    </article>)}
    {notice && <p role="status">{notice}</p>}
    <p>模板同样随发行包提供，可用 <code>game-launcher cheats prompts --out DIR</code> 导出。</p>
  </section>;
}
