// Pure helpers for the import preview and text cheat editor. Text is data only.
export interface TextEntry { category: string; name: string; content: string; usage: string }
interface Game { id: number; title: string }

const heading = /^##(?:\s(.*))?$/;
const category = /^\[(.*)\]$/;
const usage = /^用法[：:]\s?(.*)$/;
const marker = (line: string) => line.startsWith("\\") || line.startsWith("##")
  || category.test(line.trimEnd()) || usage.test(line);

function trimBlank(lines: string[]) {
  let start = 0, end = lines.length;
  while (start < end && !lines[start].trim()) start++;
  while (end > start && !lines[end - 1].trim()) end--;
  return lines.slice(start, end).join("\n");
}

/**
 * `[分类]` sets the category, `## 名称` starts an entry, `用法：` starts its usage and a
 * leading backslash escapes a literal line. Paragraphs outside `##` become one entry each.
 */
export function parseCheatText(text: string): TextEntry[] {
  const entries: TextEntry[] = [];
  let current = "";
  let open: { name: string; content: string[]; usage: string[] | null } | null = null;
  let paragraph: string[] = [];
  const flush = () => {
    if (open) {
      entries.push({ category: current, name: open.name, content: trimBlank(open.content),
        usage: open.usage ? trimBlank(open.usage) : "" });
      open = null;
    }
    const content = paragraph.join("\n").trim();
    if (content) entries.push({ category: current, name: "", content, usage: "" });
    paragraph = [];
  };
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trimEnd();
    if (raw.startsWith("\\")) {
      const literal = raw.slice(1);
      if (open) (open.usage ?? open.content).push(literal); else paragraph.push(literal);
      continue;
    }
    const title = heading.exec(line);
    const group = category.exec(line);
    if (title || group) {
      flush();
      if (group) current = group[1].trim();
      else open = { name: (title![1] ?? "").trim(), content: [], usage: null };
      continue;
    }
    const how = open && !open.usage ? usage.exec(line) : null;
    if (open && how) open.usage = [how[1]];
    else if (open) (open.usage ?? open.content).push(raw);
    else if (line.trim()) paragraph.push(raw);
    else if (paragraph.length) flush();
  }
  flush();
  return entries;
}

export function formatCheatText(entries: TextEntry[]) {
  const escape = (text: string) => text.split(/\r?\n/).map(l => marker(l) ? "\\" + l : l).join("\n");
  const out: string[] = [];
  let current = "";
  for (const e of entries) {
    if (e.category !== current) out.push("[" + e.category + "]");
    current = e.category;
    out.push("## " + e.name, escape(e.content));
    if (e.usage) out.push("用法：" + escape(e.usage));
    out.push("");
  }
  return out.join("\n");
}

const same = (a: TextEntry, b: TextEntry) =>
  a.category === b.category && a.name === b.name && a.content === b.content && a.usage === b.usage;

/** Keeps each untouched original exactly, so viewing or batch editing never rewrites line endings. */
export function applyBatch(original: TextEntry[], parsed: TextEntry[]) {
  return parsed.map((entry, i) => {
    const before = original[i];
    return before && same(parseCheatText(formatCheatText([before]))[0] ?? before, entry) ? before : entry;
  });
}

export function copyable(entry: TextEntry, withUsage: boolean) {
  if (!withUsage) return entry.content;
  return [entry.name, entry.content, entry.usage && "用法：" + entry.usage].filter(Boolean).join("\n");
}

const normalize = (text: string) => text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** Suggestions only. Same names on different channels still need the player's choice. */
export function suggestGames<T extends Game>(games: T[], hints: string[]) {
  const keys = hints.map(normalize).filter(k => k.length >= 2);
  const score = (game: T) => {
    const title = normalize(game.title);
    if (title.length < 2) return 0;
    if (keys.includes(title)) return 3;
    if (keys.some(k => k.includes(title))) return 2;
    return keys.some(k => title.includes(k)) ? 1 : 0;
  };
  return games.map(game => ({ game, rank: score(game) })).filter(s => s.rank > 0)
    .sort((a, b) => b.rank - a.rank).map(s => s.game);
}

/** A dropped `file:` URL as a path the library reads (`file:///C:/Games/a.ct` -> `C:\Games\a.ct`). */
export function fileUriToPath(uri: string): string {
  if (!/^file:/i.test(uri)) return uri;
  let text = uri.replace(/^file:(\/\/)?/i, "");
  try {
    text = decodeURIComponent(text);
  } catch {
    // Keep the text as it was if an escape is malformed.
  }
  if (/^\/[A-Za-z]:/.test(text)) text = text.slice(1);
  return text.replace(/\//g, "\\");
}
