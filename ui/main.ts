import { mountCheats } from "./cheats";
import { startUpdates } from "./updates";
import { mountAddGameButton } from "./add-game-button";
import { mountAppearance } from "./appearance";
import { mountLiquidControls } from "./liquid-controls";
import { mountOnlineCovers } from "./online-covers";
import { mountScreenshots } from "./screenshots";

interface Game {
  id: number;
  title: string;
  has_cover: boolean;
  installed: boolean;
}

type GameSave = { status: "saved"; game: Game; cover_warning: boolean }
  | { status: "cover_download_failed"; message: string };

interface GameOverview extends Game {
  added_unix_ms: number | null;
}

interface Installation {
  executable: string;
  args: string[];
  working_directory: string | null;
  save_directory: string | null;
}

type GameDetails = { title: string; has_cover: boolean } & (
  | { installation: Installation }
  | { installation: null }
);

interface SaveStatus {
  directory: string | null;
  local_directory: string | null;
  drive_configured: boolean;
  legacy_folder_id: string | null;
  latest_local: SaveVersion | null;
  pending: number;
  local_error: string | null;
  drive_error: string | null;
}
type SaveSource = "sync" | "backup" | "local";
interface SaveVersion {
  id: string;
  device: string;
  created_unix_ms: number;
}

interface DriveSettings {
  root: string | null;
  confirmed: boolean;
  candidate: string | null;
}
interface DriveSync { warnings: string[] }

type LaunchChoice = { kind: "automatic" | "continue_local" | "start_new" }
  | { kind: "share_local"; seen_heads: string[] }
  | { kind: "share_version"; version: string; seen_heads: string[] }
  | { kind: "restore"; source: SaveSource; version: string };

interface ToolRequest { resource: string; version: string }
interface ToolStatus { name: string; state: "opened" | "failed" | "scheduled" | "manual"; message?: string }
type RestorePoint = { status: "created"; version: SaveVersion; shared: boolean; notice?: string }
  | { status: "unconfigured" | "no_local_save"; notice: string };
interface CheatPlan {
  always: boolean;
  tool: (ToolRequest & { name: string; kind: "ct" | "trainer" }) | null;
  reason: string | null;
}
interface ToolRun {
  name: string;
  release: string | null;
  version_id: string;
  requested_unix_ms: number;
  while_running: boolean;
  outcome: "opened" | "failed" | "cancelled";
  detail: string | null;
  end: "exited_first" | "closed" | "kept_open" | "not_closable" | null;
}
interface CheatSession {
  session_id: number | null;
  started_unix_ms: number;
  duration_ms: number | null;
  running: boolean;
  restore_point: string | null;
  exit_save: string | null;
  runs: ToolRun[];
}

type LaunchOutcome = {
  status: "launched";
  save_notice?: string;
  restore_point?: RestorePoint;
  tools?: ToolStatus[];
} | { status: "tool_blocked"; message: string } | {
  status: "needs_choice";
  message: string;
  local_save: boolean;
  can_share: boolean;
  versions: SaveVersion[];
  heads: string[];
};

interface GameLibrary<T = Game> {
  entries: T[];
  measure_startup: boolean;
}

interface GameFormValues {
  title: string;
  executable: string;
  argumentText: string;
  workingDirectory: string;
  saveDirectory: string;
}

interface PlayStats {
  first_played_unix_ms: number | null;
  last_played_unix_ms: number | null;
  total_played_ms: number;
}

declare global {
  interface Window {
    __TAURI__: {
      core: { invoke<T>(command: string, args?: object): Promise<T> };
      window: { getCurrentWindow(): { close(): Promise<void> } };
    };
  }
}

// Tauri freezes the objects it exposes, so the wrapper goes on a fresh global instead of
// replacing `core.invoke` in place.
const tauri = window.__TAURI__;
const rawInvoke = tauri.core.invoke.bind(tauri.core) as <T>(command: string, args?: object) => Promise<T>;
// Anything the page cannot show itself goes to the same log the desktop writes, so a failed
// button press leaves a trace even when no form is open.
const report = (level: string, message: string): void => {
  void rawInvoke("ui_log", { level, message }).catch(() => {});
};
const invoke = <T,>(command: string, args?: object): Promise<T> =>
  rawInvoke<T>(command, args).catch((error: unknown) => {
    report("error", "命令 " + command + " 失败 · " + String(error));
    throw error;
  });
window.__TAURI__ = { ...tauri, core: { ...tauri.core, invoke } };
window.addEventListener("error", event =>
  report("error", "页面异常 · " + event.message + " @ " + event.filename + ":" + event.lineno));
window.addEventListener("unhandledrejection", event =>
  report("error", "未处理的 Promise 拒绝 · " + String(event.reason)));
mountScreenshots();
const library = document.querySelector<HTMLDivElement>("#library")!;
const search = document.querySelector<HTMLInputElement>("#search")!;
const status = document.querySelector<HTMLParagraphElement>("#status")!;
const toolbarMore = document.querySelector<HTMLButtonElement>("#toolbar-more")!;
const toolbarOptions = document.querySelector<HTMLDivElement>("#toolbar-options")!;
const toolbarActions = toolbarMore.parentElement!;

function setToolbarOptionsOpen(open: boolean): void {
  toolbarOptions.hidden = !open;
  toolbarMore.setAttribute("aria-expanded", String(open));
}

toolbarMore.addEventListener("click", () => {
  const open = toolbarOptions.hidden;
  setToolbarOptionsOpen(open);
});
toolbarOptions.addEventListener("click", event => {
  if (!(event.target instanceof Element) || !event.target.closest("button")) return;
  setToolbarOptionsOpen(false);
  toolbarMore.focus();
});
toolbarActions.addEventListener("keydown", event => {
  if (event.key !== "Escape" || event.isComposing || toolbarOptions.hidden) return;
  event.preventDefault();
  setToolbarOptionsOpen(false);
  toolbarMore.focus();
});
toolbarActions.addEventListener("focusout", event => {
  const next = event.relatedTarget;
  if (next === toolbarMore || (next instanceof Node && toolbarOptions.contains(next))) return;
  setToolbarOptionsOpen(false);
});
document.addEventListener("pointerdown", event => {
  const target = event.target;
  if (target instanceof Node && !toolbarMore.contains(target) && !toolbarOptions.contains(target)) {
    setToolbarOptionsOpen(false);
  }
});

const exitLauncher = document.querySelector<HTMLButtonElement>("#exit-launcher")!;
exitLauncher.addEventListener("click", async () => {
  exitLauncher.disabled = true;
  try {
    await window.__TAURI__.window.getCurrentWindow().close();
  } catch (error) {
    status.textContent = "无法退出游戏启动器 · " + String(error);
  } finally {
    exitLauncher.disabled = false;
  }
});
const selectedDetails = document.querySelector<HTMLElement>("#selected-game")!;
const selectedTitle = document.querySelector<HTMLHeadingElement>("#selected-title")!;
const selectedActions = document.querySelector<HTMLDivElement>("#selected-actions")!;
const playGame = document.querySelector<HTMLButtonElement>("#play-game")!;
const playReason = document.querySelector<HTMLParagraphElement>("#play-reason")!;
const moreActions = document.querySelector<HTMLButtonElement>("#game-more")!;
const gameActions = document.querySelector<HTMLDivElement>("#game-actions")!;
const cheatMenu = document.querySelector<HTMLDivElement>("#game-cheat-menu")!;
const gameAdded = document.querySelector("#game-added")!;
const gameLastPlayed = document.querySelector("#game-last-played")!;
const gameTotalPlayed = document.querySelector("#game-total-played")!;
const refresh = document.querySelector<HTMLButtonElement>("#refresh-library")!;
const syncLibrary = document.querySelector<HTMLButtonElement>("#sync-library")!;
const syncLibraryDialog = document.querySelector<HTMLDialogElement>("#sync-library-dialog")!;
const syncLibraryForm = document.querySelector<HTMLFormElement>("#sync-library-form")!;
const syncLibraryFields = document.querySelector<HTMLFieldSetElement>("#sync-library-fields")!;
const librarySyncFolder = document.querySelector<HTMLInputElement>("#library-sync-folder")!;
const syncLibraryError = document.querySelector<HTMLParagraphElement>("#sync-library-error")!;
const driveSkip = document.querySelector<HTMLButtonElement>("#drive-skip")!;
const driveSkipLabel = document.querySelector("#drive-skip-label")!;
let firstDriveSetup = false;
mountAppearance();
const observeLiquidControls = mountLiquidControls();
const addGameHost = document.querySelector<HTMLElement>("#add-game-host")!;
const { setDisabled: setAddGameDisabled } = mountAddGameButton(addGameHost, () => {
  void openEntryPicker();
});
const archiveToggle = document.querySelector<HTMLButtonElement>("#show-archive")!;
const dialog = document.querySelector<HTMLDialogElement>("#game-dialog")!;
const formHeading = document.querySelector<HTMLHeadingElement>("#game-heading")!;
const saveGameLabel = document.querySelector("#save-game-label")!;
const form = document.querySelector<HTMLFormElement>("#game-form")!;
const fields = document.querySelector<HTMLFieldSetElement>("#game-fields")!;
const titleInput = document.querySelector<HTMLInputElement>("#game-title")!;
const executable = document.querySelector<HTMLInputElement>("#game-executable")!;
const args = document.querySelector<HTMLTextAreaElement>("#game-args")!;
const workingDirectory = document.querySelector<HTMLInputElement>("#game-cwd")!;
const saveDirectory = document.querySelector<HTMLInputElement>("#game-save-dir")!;
const coverPath = document.querySelector<HTMLInputElement>("#game-cover")!;
const browseCover = document.querySelector<HTMLButtonElement>("#browse-cover")!;
const formError = document.querySelector<HTMLParagraphElement>("#game-form-error")!;
const keepOriginalCover = document.querySelector<HTMLButtonElement>("#keep-original-cover")!;
const keepOriginalCoverLabel = document.querySelector("#keep-original-cover-label")!;
const covers = mountOnlineCovers(dialog, titleInput, () => {
  if (keepOriginalCover.hidden) return;
  keepOriginalCover.hidden = true;
  showFormError();
});
const historyDialog = document.querySelector<HTMLDialogElement>("#history-dialog")!;
const historyHeading = document.querySelector<HTMLHeadingElement>("#history-heading")!;
const historyBody = document.querySelector<HTMLDivElement>("#history-body")!;
const saveDialog = document.querySelector<HTMLDialogElement>("#save-dialog")!;
const saveHeading = document.querySelector<HTMLHeadingElement>("#save-heading")!;
const saveLocal = document.querySelector<HTMLParagraphElement>("#save-local")!;
const saveStatus = document.querySelector<HTMLParagraphElement>("#save-status")!;
const saveFeedback = document.querySelector<HTMLParagraphElement>("#save-feedback")!;
const saveError = document.querySelector<HTMLParagraphElement>("#save-error")!;
const saveFields = document.querySelector<HTMLFieldSetElement>("#save-fields")!;
const saveSnapshot = document.querySelector<HTMLButtonElement>("#save-snapshot")!;
const saveLegacy = document.querySelector<HTMLButtonElement>("#save-legacy")!;
const saveRetry = document.querySelector<HTMLButtonElement>("#save-retry")!;
const saveListSync = document.querySelector<HTMLButtonElement>("#save-list-sync")!;
const saveListLocal = document.querySelector<HTMLButtonElement>("#save-list-local")!;
const saveListBackup = document.querySelector<HTMLButtonElement>("#save-list-backup")!;
const saveChoices = document.querySelector<HTMLDivElement>("#save-choices")!;
const saveChoicesLabel = document.querySelector<HTMLLabelElement>("#save-choices-label")!;
const saveVersions = document.querySelector<HTMLSelectElement>("#save-versions")!;
const saveRestoreLaunch = document.querySelector<HTMLButtonElement>("#save-restore-launch")!;
let saveView: { game: Game; source: SaveSource } | null = null;

const entryPicker = document.querySelector<HTMLDialogElement>("#entry-picker")!;
const entryPickerFields = document.querySelector<HTMLFieldSetElement>("#entry-picker-fields")!;
const entryHeading = document.querySelector<HTMLHeadingElement>("#entry-picker-heading")!;
const entrySearch = document.querySelector<HTMLInputElement>("#entry-search")!;
const entryResults = document.querySelector<HTMLDivElement>("#entry-results")!;
const entryInstallation = document.querySelector<HTMLSelectElement>("#entry-installation")!;
const entryInstallationLabel = document.querySelector<HTMLLabelElement>("#entry-installation-label")!;
const entryNotice = document.querySelector<HTMLParagraphElement>("#entry-picker-notice")!;
const entryCreate = document.querySelector<HTMLButtonElement>("#entry-create")!;
const entryLink = document.querySelector<HTMLButtonElement>("#entry-link")!;
type EntryCandidate = Game & { archived: boolean };
let entryCandidates: EntryCandidate[] = [];
let linkSource: Game | undefined;
let linkTarget: EntryCandidate | undefined;

const launchDialog = document.querySelector<HTMLDialogElement>("#launch-dialog")!;
const launchFields = document.querySelector<HTMLFieldSetElement>("#launch-fields")!;
const launchHeading = document.querySelector<HTMLHeadingElement>("#launch-heading")!;
const launchMessage = document.querySelector<HTMLParagraphElement>("#launch-message")!;
const launchError = document.querySelector<HTMLParagraphElement>("#launch-error")!;
const launchVersionsLabel = document.querySelector<HTMLLabelElement>("#launch-versions-label")!;
const launchVersions = document.querySelector<HTMLSelectElement>("#launch-versions")!;
const launchRestore = document.querySelector<HTMLButtonElement>("#launch-restore")!;
const launchShareVersion = document.querySelector<HTMLButtonElement>("#launch-share-version")!;
const launchLocal = document.querySelector<HTMLButtonElement>("#launch-local")!;
const launchNew = document.querySelector<HTMLButtonElement>("#launch-new")!;
const launchShareLocal = document.querySelector<HTMLButtonElement>("#launch-share-local")!;
let launchTarget: Game | null = null;
let launchTool: ToolRequest | null = null;
const launchRepair = document.querySelector<HTMLButtonElement>("#launch-repair")!;
const launchNormal = document.querySelector<HTMLButtonElement>("#launch-normal")!;
const launchRetry = document.querySelector<HTMLButtonElement>("#launch-retry")!;
const cheatLaunchNote = document.querySelector<HTMLParagraphElement>("#cheat-launch-note")!;
const cheatPlans = new Map<number, CheatPlan>();
let launchHeads: string[] = [];

const playedDate = new Intl.DateTimeFormat(document.documentElement.lang, {
  dateStyle: "medium", timeStyle: "medium",
});
let games: GameOverview[] = [];
let showingArchive = false;
let selectedGame: GameOverview | undefined;
let selectedArchive = false;
let launchingSelected = false;
let statsRequest = 0;
let editing: { id: number; initial: GameFormValues; archived: boolean } | null = null;
let loadVersion = 0;
let checkingLibrary = false;
const coverLights = Array.from(document.querySelectorAll<HTMLElement>(".cover-light"), layer => ({
  layer,
  tint: layer.querySelector<HTMLCanvasElement>(".cover-tint")!,
  detail: layer.querySelector<HTMLCanvasElement>(".cover-detail")!,
}));
let coverLightSource = "";

function updateCoverLight(image: HTMLImageElement | null): void {
  if (image && (!image.complete || !image.hasAttribute("src"))) return;
  const source = image?.naturalWidth ? image.src : "";
  if (source === coverLightSource) return;

  const nextLight = coverLights.find(({ layer }) => !layer.hasAttribute("data-active"));
  if (nextLight && image && source) {
    // Draw both layers from the decoded card image without reading its pixels.
    const { tint, detail } = nextLight;
    const context = tint.getContext("2d");
    if (context) {
      context.clearRect(0, 0, tint.width, tint.height);
      context.drawImage(image, 0, 0, tint.width, tint.height);
    }

    // Keep the artwork's proportions and bound the size of the background canvas.
    const scale = Math.min(1, 512 / Math.max(image.naturalWidth, image.naturalHeight));
    detail.width = Math.max(1, Math.round(image.naturalWidth * scale));
    detail.height = Math.max(1, Math.round(image.naturalHeight * scale));
    detail.style.setProperty("--cover-detail-ratio", String(detail.width / detail.height));
    detail.getContext("2d")?.drawImage(image, 0, 0, detail.width, detail.height);
  }
  for (const light of coverLights) light.layer.toggleAttribute("data-active", Boolean(source) && light === nextLight);
  coverLightSource = source;
}

function onCoverSettled(event: Event): void {
  const image = event.target;
  if (image instanceof HTMLImageElement && image.closest('.game-entry[aria-pressed="true"]')) {
    updateCoverLight(image);
  }
}

library.addEventListener("load", onCoverSettled, true);
library.addEventListener("error", onCoverSettled, true);

const coverVisibility = new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (entry.intersectionRatio > 0 && entry.target instanceof HTMLImageElement) requestCover(entry.target);
  }
}, { threshold: 0.01 });

function requestCover(image: HTMLImageElement): void {
  const source = image.dataset.src;
  if (source) {
    coverVisibility.unobserve(image);
    image.src = source;
  }
}

function loadVisibleCovers(): HTMLImageElement[] {
  const row = library.getBoundingClientRect();
  const left = row.left + library.clientLeft;
  const right = left + library.clientWidth;
  const visible = Array.from(library.querySelectorAll("img")).filter(image => {
    const bounds = image.getBoundingClientRect();
    if (bounds.left < Math.min(right, window.innerWidth) && bounds.right > Math.max(left, 0) &&
        bounds.top < window.innerHeight && bounds.bottom > 0) return true;
    coverVisibility.observe(image);
    return false;
  });
  visible.forEach(requestCover);
  return visible;
}

function formatPlayedTime(timestamp: number | null): string {
  return timestamp === null ? "尚未游玩" : playedDate.format(timestamp);
}

function formatDuration(milliseconds: number): string {
  const hours = Math.floor(milliseconds / 3_600_000);
  const minutes = Math.floor(milliseconds / 60_000) % 60;
  const seconds = (milliseconds % 60_000) / 1_000;
  return [hours && hours + " 小时", minutes && minutes + " 分钟", seconds + " 秒"]
    .filter(Boolean).join(" ");
}

async function showPlayHistory(game: Game): Promise<void> {
  historyHeading.textContent = game.title + " · 游玩记录";
  const content = document.createElement("div");
  content.textContent = "正在读取游玩记录…";
  historyBody.replaceChildren(content);
  historyDialog.showModal();

  try {
    const stats = await invoke<PlayStats>("play_stats", { id: game.id });
    const details = document.createElement("dl");
    details.className = "play-stats";
    for (const [label, value] of [
      ["首次游玩", formatPlayedTime(stats.first_played_unix_ms)],
      ["最近游玩", formatPlayedTime(stats.last_played_unix_ms)],
      ["累计游玩时长", formatDuration(stats.total_played_ms)],
    ]) {
      const term = document.createElement("dt");
      term.textContent = label;
      const description = document.createElement("dd");
      description.textContent = value;
      details.append(term, description);
    }
    content.replaceChildren(details, await cheatHistory(game));
  } catch (error) {
    content.textContent = "无法读取游玩记录 · " + String(error);
  }
}

const runEnds = {
  exited_first: "工具先退出", closed: "游戏退出后已请求关闭", kept_open: "关闭请求后仍保留（可能有未保存提示）",
  not_closable: "无法请求关闭，已保留",
};

/** Opened tools only record that Windows started them; nothing claims a cheat took effect. */
async function cheatHistory(game: Game): Promise<HTMLElement> {
  const section = document.createElement("section");
  const heading = document.createElement("h3");
  heading.textContent = "已打开金手指";
  section.append(heading);
  let sessions: CheatSession[];
  try {
    sessions = await invoke<CheatSession[]>("cheat_history", { id: game.id });
  } catch (error) {
    const failed = document.createElement("p");
    failed.textContent = "无法读取金手指历史 · " + String(error);
    section.append(failed);
    return section;
  }
  if (!sessions.length) {
    const empty = document.createElement("p");
    empty.textContent = "没有使用金手指的游玩记录。";
    section.append(empty);
    return section;
  }
  const list = document.createElement("ul");
  list.className = "cheat-history";
  for (const session of sessions) {
    const item = document.createElement("li");
    const lines = [formatPlayedTime(session.started_unix_ms) + (session.session_id === null ? " · 游戏未启动"
      : session.running ? " · 游戏运行中" : " · 游玩 " + formatDuration(session.duration_ms ?? 0))];
    if (!session.runs.length) lines.push("使用金手指启动 · 仅手动打开，启动器未打开工具");
    for (const run of session.runs) {
      const outcome = run.outcome === "opened" ? "已打开" : run.outcome === "failed" ? "未能打开" : "已取消";
      lines.push([outcome + " " + run.name, run.release ?? "版本 " + run.version_id.slice(0, 8),
        run.while_running ? "运行中打开" : "", run.end ? runEnds[run.end] : "", run.detail ?? ""]
        .filter(Boolean).join(" · "));
    }
    if (session.session_id !== null) {
      lines.push(session.restore_point ? "使用前恢复点 " + session.restore_point : "没有使用前恢复点");
      lines.push(session.exit_save ? "退出存档 " + session.exit_save
        : session.running ? "退出存档待生成" : "没有退出存档");
    }
    item.textContent = lines.join("\n");
    list.append(item);
  }
  const note = document.createElement("p");
  note.textContent = "「已打开」只表示启动器打开了工具，不代表表格已加载或效果已启用。存档版本可在「存档」中恢复。";
  section.append(list, note);
  return section;
}

function setSaveNotice(element: HTMLParagraphElement, message = ""): void {
  element.textContent = message;
  element.hidden = !message;
}

function showSaveSettings(details: SaveStatus): void {
  const local = details.local_directory;
  saveLocal.textContent = local ? "本机存档位置 · " + local : "请先在「编辑」中设置本机存档位置。";
  const notices: string[] = [];
  if (details.latest_local) {
    notices.push("已保存到本机 · " + formatPlayedTime(details.latest_local.created_unix_ms));
    if (!details.pending) notices.push("已写入 Drive 目录");
  }
  if (details.pending) notices.push(details.pending + " 份版本等待写入 Drive");
  if (details.local_error) notices.push("本机保存失败 · " + details.local_error);
  if (details.drive_error) notices.push("写入 Drive 失败 · " + details.drive_error);
  if (details.legacy_folder_id) {
    notices.push("旧版 Drive 文件夹 ID · " + details.legacy_folder_id + "。在资源管理器中找到对应文件夹后，可将原版本迁移到新目录。");
  }
  if (details.directory) notices.push("传输进度请在 Drive 桌面端查看。");
  if (!notices.length) notices.push("可在「Drive 设置」中启用同步。");
  saveStatus.textContent = notices.join("\n");
  saveListSync.disabled = !details.directory;
  saveListLocal.disabled = !details.latest_local;
  saveListBackup.disabled = !local;
  saveSnapshot.disabled = !details.directory || !local;
  saveLegacy.hidden = !details.legacy_folder_id;
  saveLegacy.disabled = !local;
  saveRetry.hidden = !details.drive_configured || !details.pending;
  saveChoices.hidden = true;
  saveFields.hidden = false;
}

async function runSaveAction<T>(
  command: string, params: object, progress: string, onSuccess: (result: T) => void | Promise<void>,
): Promise<void> {
  const view = saveView;
  if (!view || saveFields.disabled) return;
  saveFields.disabled = true;
  setSaveNotice(saveError);
  setSaveNotice(saveFeedback, progress);
  try {
    const result = await invoke<T>(command, params);
    if (saveView === view) {
      setSaveNotice(saveFeedback);
      await onSuccess(result);
    }
  } catch (error) {
    if (saveView === view) {
      setSaveNotice(saveFeedback);
      setSaveNotice(saveError, String(error));
    }
  } finally {
    if (saveView === view) saveFields.disabled = false;
  }
}

function openSaveDialog(game: Game): void {
  saveView = { game, source: "sync" };
  saveHeading.textContent = game.title + " · 云端存档";
  saveLocal.textContent = "";
  saveStatus.textContent = "";
  saveFields.hidden = true;
  saveFields.disabled = false;
  saveDialog.showModal();
  void runSaveAction<SaveStatus>("save_status", { id: game.id }, "正在读取存档状态…", showSaveSettings);
}

saveDialog.addEventListener("close", () => {
  if (!saveDialog.open) saveView = null;
});
saveRetry.addEventListener("click", () => {
  const view = saveView!;
  void runSaveAction<DriveSync>("drive_sync", {}, "正在重试写入 Drive…", async () => {
    const details = await invoke<SaveStatus>("save_status", { id: view.game.id });
    if (saveView === view) showSaveSettings(details);
  });
});
saveLegacy.addEventListener("click", () => {
  const view = saveView!;
  void runSaveAction<string | null>("choose_path", { kind: "legacy_save_directory" }, "正在选择旧版存档目录…", async folder => {
    if (!folder || saveView !== view) return;
    const result = await invoke<DriveSync>("save_legacy_folder", { id: view.game.id, folder });
    const details = await invoke<SaveStatus>("save_status", { id: view.game.id });
    if (saveView !== view) return;
    showSaveSettings(details);
    setSaveNotice(saveFeedback, result.warnings.join("。") || "已登记旧版存档目录。");
  });
});
saveSnapshot.addEventListener("click", () => {
  const view = saveView!;
  saveChoices.hidden = true;
  void runSaveAction<SaveVersion>("save_snapshot", { id: view.game.id }, "正在保存版本…", async () => {
    const details = await invoke<SaveStatus>("save_status", { id: view.game.id });
    if (saveView !== view) return;
    showSaveSettings(details);
    if (!details.drive_configured) setSaveNotice(saveFeedback, "已写入 Drive 目录。");
  });
});
function fillVersions(select: HTMLSelectElement, versions: SaveVersion[]): void {
  const placeholder = new Option("请选择存档版本", "");
  placeholder.disabled = true;
  select.replaceChildren(placeholder, ...versions.map(version => new Option(
    version.device + " · " + formatPlayedTime(version.created_unix_ms), version.id,
  )));
  select.value = "";
}

function loadSaveVersions(source: SaveSource): void {
  const view = saveView!;
  saveChoices.hidden = true;
  void runSaveAction<SaveVersion[]>("save_versions", { id: view.game.id, source }, "正在读取存档版本…", versions => {
    if (!versions.length) {
      setSaveNotice(saveFeedback, source === "sync" ? "暂无存档版本。换机时请确认 Drive 已同步。" : "暂无本机版本。");
      return;
    }
    view.source = source;
    saveChoicesLabel.textContent = { backup: "本机备份", sync: "云端存档版本", local: "本机保存版本" }[source];
    fillVersions(saveVersions, versions);
    saveRestoreLaunch.disabled = true;
    saveChoices.hidden = false;
  });
}
saveListSync.addEventListener("click", () => { loadSaveVersions("sync"); });
saveListLocal.addEventListener("click", () => { loadSaveVersions("local"); });
saveListBackup.addEventListener("click", () => { loadSaveVersions("backup"); });
saveVersions.addEventListener("change", () => { saveRestoreLaunch.disabled = !saveVersions.value; });
saveRestoreLaunch.addEventListener("click", () => {
  const { game, source } = saveView!;
  const selection = { source, version: saveVersions.value };
  void runSaveAction("save_restore_launch", { id: game.id, selection }, "正在备份、恢复并启动…", () => {
    saveDialog.close();
    followInReference(game.id);
    status.textContent = "已恢复存档并启动 " + game.title;
  });
});

/** The reference window's toggle key opens the game being played. */
function followInReference(id: number): void {
  void invoke("reference_follow", { game: id }).catch(() => {});
}

const toolStates = { opened: "已打开", failed: "未能打开", scheduled: "将延迟打开", manual: "仅手动打开" };

/** What a launch with tools reports. "Opened" only means Windows started the tool. */
function launchSummary(outcome: Extract<LaunchOutcome, { status: "launched" }>): string[] {
  const notes = outcome.save_notice ? [outcome.save_notice] : [];
  const point = outcome.restore_point;
  if (point?.status === "created") notes.push("已保留使用前恢复点 " + formatPlayedTime(point.version.created_unix_ms));
  if (point?.notice) notes.push(point.notice);
  for (const tool of outcome.tools ?? []) {
    notes.push(tool.name + " " + toolStates[tool.state] + (tool.message ? "（" + tool.message + "）" : ""));
  }
  return notes;
}

/** A blocked cheat launch offers repair, a normal launch or cancel instead of save choices. */
function showLaunchChoices(blocked: boolean): void {
  launchRepair.hidden = launchNormal.hidden = !blocked;
  launchRetry.textContent = blocked ? "重试" : "重新检查";
  if (blocked) {
    launchLocal.hidden = launchNew.hidden = launchShareLocal.hidden = true;
    launchVersionsLabel.hidden = launchVersions.hidden = launchRestore.hidden = launchShareVersion.hidden = true;
  }
}

async function launchForGame(game: Game, choice: LaunchChoice, tool: ToolRequest | null = null): Promise<void> {
  launchFields.disabled = true;
  setSaveNotice(launchError);
  status.textContent = (tool ? "正在检查存档、保留恢复点并使用金手指启动 " : "正在检查存档并启动 ") + game.title + "…";
  try {
    const outcome = await invoke<LaunchOutcome>("launch_game", { id: game.id, choice, tool });
    if (outcome.status === "launched") {
      followInReference(game.id);
      if (launchDialog.open) launchDialog.close();
      status.textContent = ["已启动 " + game.title, ...launchSummary(outcome)].join(" · ");
      return;
    }
    launchTarget = game;
    launchTool = tool;
    if (outcome.status === "tool_blocked") {
      launchHeading.textContent = game.title + " · 无法使用金手指启动";
      launchMessage.textContent = outcome.message + "。游戏未启动，可修复后重试、不使用金手指正常启动，或取消。";
      status.textContent = "未启动 " + game.title + " · " + outcome.message;
      showLaunchChoices(true);
      if (!launchDialog.open) launchDialog.showModal();
      return;
    }
    showLaunchChoices(false);
    launchHeads = outcome.heads;
    launchHeading.textContent = game.title + " · 存档接续";
    launchMessage.textContent = outcome.message;
    status.textContent = "请选择 " + game.title + " 的存档进度";
    launchLocal.hidden = !outcome.local_save;
    launchNew.hidden = outcome.local_save;
    launchShareLocal.hidden = !outcome.local_save || !outcome.can_share;
    launchVersionsLabel.hidden = launchVersions.hidden = launchRestore.hidden = !outcome.versions.length;
    launchShareVersion.hidden = !outcome.versions.length || !outcome.can_share;
    fillVersions(launchVersions, outcome.versions);
    launchRestore.disabled = launchShareVersion.disabled = true;
    if (!launchDialog.open) launchDialog.showModal();
  } catch (error) {
    status.textContent = "无法启动 " + game.title + " · " + String(error);
    if (launchDialog.open) setSaveNotice(launchError, String(error));
  } finally {
    launchFields.disabled = false;
  }
}

function launchAction(selector: string, choice: () => LaunchChoice): void {
  document.querySelector(selector)!.addEventListener("click", () => {
    if (launchTarget) void launchForGame(launchTarget, choice(), launchTool);
  });
}
launchNormal.addEventListener("click", () => {
  if (launchTarget) void launchForGame(launchTarget, { kind: "automatic" });
});
launchRepair.addEventListener("click", () => {
  const game = launchTarget;
  launchDialog.close();
  if (game) cheats.open(game.id);
});

launchAction("#launch-retry", () => ({ kind: "automatic" }));
launchAction("#launch-local", () => ({ kind: "continue_local" }));
launchAction("#launch-new", () => ({ kind: "start_new" }));
launchAction("#launch-share-local", () => ({ kind: "share_local", seen_heads: launchHeads }));
launchAction("#launch-share-version", () => ({ kind: "share_version", version: launchVersions.value, seen_heads: launchHeads }));
launchAction("#launch-restore", () => ({ kind: "restore", source: "sync", version: launchVersions.value }));
launchVersions.addEventListener("change", () => {
  launchRestore.disabled = launchShareVersion.disabled = !launchVersions.value;
});
document.querySelector("#launch-cancel")!.addEventListener("click", () => launchDialog.close());
launchDialog.addEventListener("cancel", event => {
  if (launchFields.disabled) event.preventDefault();
});
launchDialog.addEventListener("close", () => { launchTarget = launchTool = null; });

function gameAction(game: Game, label: string, onClick: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "game-action";
  button.type = "button";
  button.textContent = label;
  button.setAttribute("aria-label", game.title + " · " + label);
  button.addEventListener("click", () => {
    setGameActionsOpen(false);
    moreActions.focus();
    onClick();
  });
  return button;
}

const cheats = mountCheats(() => {
  for (const card of library.querySelectorAll<HTMLElement>(".game")) {
    cheats.decorate(card.querySelector(".game-entry")!, Number(card.dataset.gameId));
  }
  if (selectedGame) {
    labelCheatTrigger(selectedGame);
    void refreshCheatPlan(selectedGame);
  }
});

/** The play button launches normally unless the player chose otherwise on this device. */
function showCheatPlan(game: Game): void {
  const plan = cheatPlans.get(game.id);
  const always = Boolean(plan?.always && plan.tool);
  playGame.setAttribute("aria-label", (always ? "使用金手指启动 " : "正常启动 ") + game.title);
  playGame.title = always ? "本机设置为始终使用金手指启动" : "";
  setSaveNotice(cheatLaunchNote, !plan?.always || playGame.disabled ? ""
    : plan.tool ? "本机设置为始终使用金手指启动 · " + plan.tool.name + "。可在「...」›「金手指」中单次正常启动。"
      : "本机设置为始终使用金手指启动，但" + (plan.reason ?? "默认金手指不可用") + "，将正常启动。");
}

/** Bumped by every plan read or preference change, so an older read never wins. */
const planRequests = new Map<number, number>();
function nextPlanRequest(id: number): number {
  const request = (planRequests.get(id) ?? 0) + 1;
  planRequests.set(id, request);
  return request;
}

async function refreshCheatPlan(game: Game): Promise<void> {
  const request = nextPlanRequest(game.id);
  const before = JSON.stringify(cheatPlans.get(game.id));
  let plan: CheatPlan;
  try {
    plan = await invoke<CheatPlan>("cheat_plan", { id: game.id });
  } catch (error) {
    plan = { always: false, tool: null, reason: "无法读取默认金手指 · " + String(error) };
  }
  if (planRequests.get(game.id) !== request) return;
  cheatPlans.set(game.id, plan);
  if (selectedGame?.id !== game.id || before === JSON.stringify(plan)) return;
  showCheatPlan(game);
  renderGameActions(game);
}

async function openToolWhileRunning(game: Game, tool: ToolRequest & { name: string }): Promise<void> {
  status.textContent = "正在为运行中的 " + game.title + " 打开 " + tool.name + "…";
  try {
    const result = await invoke<ToolStatus>("open_cheat_tool", { id: game.id, tool });
    status.textContent = result.name + " " + toolStates[result.state] + (result.message ? " · " + result.message : "");
  } catch (error) {
    status.textContent = "未能打开金手指 · " + String(error);
  }
}

function gameCard(game: GameOverview): HTMLElement {
  const card = document.createElement("article");
  card.className = "game";
  card.dataset.gameId = String(game.id);
  const entry = document.createElement("button");
  entry.className = "game-entry";
  entry.type = "button";
  entry.tabIndex = -1;
  entry.setAttribute("aria-pressed", "false");
  entry.addEventListener("click", () => selectGame(game));

  const cover = document.createElement("span");
  cover.className = "cover";
  cover.setAttribute("aria-hidden", "true");
  cover.textContent = game.title;
  if (game.has_cover) {
    const image = new Image();
    image.alt = "";
    image.decoding = "async";
    image.addEventListener("error", () => { cover.textContent = game.title; }, { once: true });
    image.dataset.src = "http://cover.localhost/" + game.id + "?version=" + loadVersion;
    cover.replaceChildren(image);
  }

  const title = document.createElement("span");
  title.className = "game-title";
  title.textContent = game.title;
  entry.append(cover, title);
  cheats.decorate(entry, game.id);
  entry.addEventListener("contextmenu", event => {
    event.preventDefault();
    selectGame(game);
    setGameActionsOpen(true);
    gameActions.querySelector("button")?.focus();
  });
  card.append(entry);
  return card;
}

function setGameActionsOpen(open: boolean): void {
  setCheatMenuOpen(false);
  gameActions.hidden = !open;
  moreActions.setAttribute("aria-expanded", String(open));
  if (open) positionGameActions();
}

function positionGameActions(): void {
  if (gameActions.hidden) return;
  const anchor = moreActions.getBoundingClientRect();
  const below = window.innerHeight - anchor.bottom - 16;
  const above = anchor.top - 16;
  const opensUp = gameActions.scrollHeight + 2 > below && above > below;
  gameActions.classList.toggle("opens-up", opensUp);
  gameActions.style.maxHeight = Math.max(0, opensUp ? above : below) + "px";
}

/** Opens the cheat submenu beside the game menu; it is a sibling so the menu's scrolling never clips it. */
const cheatTrigger = document.createElement("button");
cheatTrigger.className = "game-action cheat-trigger";
cheatTrigger.type = "button";
cheatTrigger.setAttribute("aria-controls", cheatMenu.id);
cheatTrigger.setAttribute("aria-expanded", "false");
const cheatTriggerMark = document.createElement("span");
cheatTriggerMark.className = "cheat-mark";
cheatTriggerMark.textContent = "✦";
cheatTriggerMark.setAttribute("aria-hidden", "true");
const cheatTriggerArrow = document.createElement("span");
cheatTriggerArrow.className = "cheat-arrow";
cheatTriggerArrow.textContent = "›";
cheatTriggerArrow.setAttribute("aria-hidden", "true");
cheatTrigger.append("金手指", cheatTriggerMark, cheatTriggerArrow);
let cheatMenuTimer = 0;
let cheatMenuHoverOpenedAt = 0;

function labelCheatTrigger(game: Game): void {
  const summary = cheats.summary(game.id);
  cheatTrigger.title = summary;
  cheatTriggerMark.hidden = !summary;
  cheatTrigger.setAttribute("aria-label", game.title + " · 金手指" + (summary ? " · " + summary : ""));
}

function setCheatMenuOpen(open: boolean, focusFirst = false): void {
  window.clearTimeout(cheatMenuTimer);
  if (open && gameActions.hidden) open = false;
  cheatMenu.hidden = !open;
  cheatTrigger.setAttribute("aria-expanded", String(open));
  if (!open) return;
  positionCheatMenu();
  if (focusFirst) cheatMenu.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
}

/** Prefers the left of the game menu, which is anchored to the right, and flips right when there is no room. */
function positionCheatMenu(): void {
  if (cheatMenu.hidden) return;
  const margin = 8;
  const gap = 4;
  cheatMenu.style.maxHeight = Math.max(0, window.innerHeight - margin * 2) + "px";
  const host = (cheatMenu.offsetParent ?? document.body).getBoundingClientRect();
  const menu = gameActions.getBoundingClientRect();
  const anchor = cheatTrigger.getBoundingClientRect();
  const width = cheatMenu.offsetWidth;
  const height = cheatMenu.offsetHeight;
  const leftRoom = menu.left - gap - margin;
  const rightRoom = window.innerWidth - margin - menu.right - gap;
  const left = width <= leftRoom || leftRoom >= rightRoom
    ? Math.max(margin, menu.left - gap - width)
    : Math.min(menu.right + gap, window.innerWidth - margin - width);
  const top = Math.max(margin, Math.min(anchor.top - 5, window.innerHeight - margin - height));
  cheatMenu.style.left = left - host.left + "px";
  cheatMenu.style.top = top - host.top + "px";
}

cheatTrigger.addEventListener("click", event => {
  // A mouse click right after hover opened the submenu should not immediately close it again.
  if (!cheatMenu.hidden && event.detail > 0 && performance.now() - cheatMenuHoverOpenedAt < 500) return;
  const open = cheatMenu.hidden;
  setCheatMenuOpen(open, open && event.detail === 0);
});
cheatTrigger.addEventListener("keydown", event => {
  if (event.key !== "ArrowRight" || event.isComposing) return;
  event.preventDefault();
  setCheatMenuOpen(true, true);
});
cheatTrigger.addEventListener("pointerenter", event => {
  if (event.pointerType !== "mouse") return;
  window.clearTimeout(cheatMenuTimer);
  if (!cheatMenu.hidden) return;
  cheatMenuTimer = window.setTimeout(() => {
    cheatMenuHoverOpenedAt = performance.now();
    setCheatMenuOpen(true);
  }, 150);
});
cheatTrigger.addEventListener("pointerleave", () => {
  if (cheatMenu.hidden) window.clearTimeout(cheatMenuTimer);
});
// Moving to another item closes the submenu after a grace period, so a diagonal path toward it survives.
gameActions.addEventListener("pointerover", event => {
  if (cheatMenu.hidden || !(event.target instanceof Element)) return;
  const item = event.target.closest(".game-action");
  if (!item || item === cheatTrigger) return;
  window.clearTimeout(cheatMenuTimer);
  cheatMenuTimer = window.setTimeout(() => setCheatMenuOpen(false), 300);
});
cheatMenu.addEventListener("pointerenter", () => window.clearTimeout(cheatMenuTimer));
gameActions.addEventListener("focusin", event => {
  if (event.target !== cheatTrigger) setCheatMenuOpen(false);
});
gameActions.addEventListener("scroll", positionCheatMenu);
cheatMenu.addEventListener("keydown", event => {
  if ((event.key !== "ArrowLeft" && event.key !== "Escape") || event.isComposing) return;
  event.preventDefault();
  event.stopPropagation();
  setCheatMenuOpen(false);
  cheatTrigger.focus();
});

function renderGameActions(game: Game): void {
  labelCheatTrigger(game);
  const actions = [cheatTrigger, gameAction(game, "游玩记录", () => { void showPlayHistory(game); })];
  const cheatActions = [gameAction(game, "管理金手指", () => cheats.open(game.id))];
  const plan = cheatPlans.get(game.id);
  const tool = plan?.tool ?? null;
  const blocked = showingArchive ? "游戏已归档" : !game.installed ? "未配置本机安装" : "";
  const toolReason = blocked || (!plan ? "正在读取默认金手指" : plan.reason ?? "");
  const guarded = (label: string, reason: string, onClick: () => void) => {
    const button = gameAction(game, label, onClick);
    if (reason) {
      button.disabled = true;
      button.title = reason;
      button.setAttribute("aria-label", game.title + " · " + label + " · " + reason);
    }
    return button;
  };
  const launch = (with_tool: boolean) => () => {
    if (!launchingSelected && !playGame.disabled) void launchSelected(game, with_tool ? tool : null);
  };
  cheatActions.push(plan?.always && tool
    ? guarded("本次正常启动", blocked, launch(false))
    : guarded("本次使用金手指启动" + (tool ? " · " + tool.name : ""), toolReason, launch(true)));
  cheatActions.push(guarded("打开金手指（游戏运行中）", toolReason, () => {
    if (tool) void openToolWhileRunning(game, tool);
  }));
  const always = guarded(plan?.always ? "取消始终使用金手指（本机）" : "始终使用金手指启动（本机）", blocked, () => {
    const request = nextPlanRequest(game.id);
    void invoke<CheatPlan>("set_cheat_preference", { id: game.id, always: !plan?.always }).then(next => {
      if (planRequests.get(game.id) !== request) return;
      cheatPlans.set(game.id, next);
      if (selectedGame?.id === game.id) {
        showCheatPlan(game);
        renderGameActions(game);
      }
    }, error => { status.textContent = "无法保存启动偏好 · " + String(error); });
  });
  always.setAttribute("aria-pressed", String(Boolean(plan?.always)));
  cheatActions.push(always);
  cheatActions.push(gameAction(game, "金手指速查", () => {
    void invoke("reference_open", { game: game.id }).catch(error => {
      status.textContent = "无法打开金手指速查 · " + String(error);
    });
  }));
  for (const [label, reason] of [
    ["查找金手指", "搜索提示词尚未开放"],
  ]) {
    const button = gameAction(game, label, () => {});
    button.disabled = true;
    button.title = reason;
    button.setAttribute("aria-label", label + " · " + reason);
    cheatActions.push(button);
  }
  actions.push(gameAction(game, "打开截图文件夹", () => {
    void invoke("open_screenshots", { id: game.id }).catch(error => {
      status.textContent = "无法打开截图文件夹 · " + String(error);
    });
  }));
  if (!showingArchive) {
    actions.push(gameAction(game, game.installed ? "编辑" : "配置本机安装", () => {
      void openGameForm(game);
    }));
    if (game.installed) {
      actions.push(gameAction(game, "存档", () => { openSaveDialog(game); }));
    }
  }
  if (game.installed) {
    actions.push(gameAction(game, "关联条目", () => { void openEntryPicker(game); }));
  }
  const archiveEntry = !showingArchive;
  const archiveAction = archiveEntry ? "归档" : "恢复";
  actions.push(gameAction(game, archiveAction, () => {
    void changeArchiveStatus(game, archiveEntry, archiveAction);
  }));
  gameActions.replaceChildren(...actions);
  cheatMenu.replaceChildren(...cheatActions);
  positionCheatMenu();
}

function gameCardButton(id: number | undefined): HTMLButtonElement | null {
  return id === undefined ? null : library.querySelector('[data-game-id="' + id + '"] .game-entry');
}

function revealCard(button: HTMLButtonElement): void {
  const row = library.getBoundingClientRect();
  const card = button.parentElement!.getBoundingClientRect();
  if (card.left < row.left) library.scrollLeft += card.left - row.left - 4;
  if (card.right > row.right) library.scrollLeft += card.right - row.right + 4;
}

async function refreshSelectedStats(): Promise<void> {
  const id = selectedGame?.id;
  if (id === undefined) return;
  const request = ++statsRequest;
  try {
    const stats = await invoke<PlayStats>("play_stats", { id });
    if (request !== statsRequest || selectedGame?.id !== id) return;
    gameLastPlayed.textContent = formatPlayedTime(stats.last_played_unix_ms);
    gameTotalPlayed.textContent = formatDuration(stats.total_played_ms);
  } catch {
    if (request !== statsRequest || selectedGame?.id !== id) return;
    gameLastPlayed.textContent = gameTotalPlayed.textContent = "无法读取";
  }
}

function selectGame(game: GameOverview | undefined): void {
  const previous = selectedGame;
  const previousCard = library.querySelector<HTMLButtonElement>('.game-entry[aria-pressed="true"]');
  const card = gameCardButton(game?.id);
  if (previousCard !== card) {
    previousCard?.setAttribute("aria-pressed", "false");
    if (previousCard) previousCard.tabIndex = -1;
    card?.setAttribute("aria-pressed", "true");
    if (card) card.tabIndex = 0;
  }
  if (card) revealCard(card);
  updateCoverLight(card?.querySelector(".cover img") ?? null);

  selectedGame = game;
  selectedDetails.hidden = !game;
  if (!game) {
    setGameActionsOpen(false);
    return;
  }
  selectedTitle.textContent = game.title;
  labelCheatTrigger(game);
  gameAdded.textContent = game.added_unix_ms === null ? "未知" : playedDate.format(game.added_unix_ms);
  const reason = showingArchive ? "游戏已归档" : game.installed ? "" : "未配置本机安装";
  playGame.disabled = Boolean(reason);
  setSaveNotice(playReason, reason);

  if (game.id !== previous?.id || game.title !== previous.title ||
      game.installed !== previous.installed || showingArchive !== selectedArchive) {
    setGameActionsOpen(false);
    renderGameActions(game);
    selectedArchive = showingArchive;
  }
  if (game.id !== previous?.id) {
    gameLastPlayed.textContent = gameTotalPlayed.textContent = "读取中…";
    void refreshSelectedStats();
    void refreshCheatPlan(game);
  }
  showCheatPlan(game);
}

moreActions.addEventListener("click", () => setGameActionsOpen(gameActions.hidden));
window.addEventListener("resize", () => {
  positionGameActions();
  positionCheatMenu();
});
selectedActions.addEventListener("keydown", event => {
  if (event.key !== "Escape" || gameActions.hidden) return;
  event.preventDefault();
  setGameActionsOpen(false);
  moreActions.focus();
});
selectedActions.addEventListener("focusout", event => {
  if (!(event.relatedTarget instanceof Node) || !selectedActions.contains(event.relatedTarget)) {
    setGameActionsOpen(false);
  }
});
document.addEventListener("pointerdown", event => {
  if (event.target instanceof Node && !selectedActions.contains(event.target)) setGameActionsOpen(false);
});
async function launchSelected(game: Game, tool: ToolRequest | null): Promise<void> {
  launchingSelected = true;
  playGame.setAttribute("aria-disabled", "true");
  setGameActionsOpen(false);
  try {
    await launchForGame(game, { kind: "automatic" }, tool);
  } finally {
    launchingSelected = false;
    playGame.removeAttribute("aria-disabled");
  }
}

playGame.addEventListener("click", () => {
  if (!selectedGame || playGame.disabled || launchingSelected) return;
  const plan = cheatPlans.get(selectedGame.id);
  void launchSelected(selectedGame, plan?.always ? plan.tool : null);
});

function renderLibrary(preferredId = selectedGame?.id): HTMLImageElement[] {
  coverVisibility.disconnect();
  const query = search.value.trim().toLowerCase();
  const results = games.filter(game => game.title.toLowerCase().includes(query));
  const hadCardFocus = library.contains(document.activeElement);
  const cards = results.map(gameCard);
  library.replaceChildren(...cards);
  selectGame(results.find(game => game.id === preferredId) ?? results[0]);
  if (hadCardFocus) gameCardButton(selectedGame?.id)?.focus({ preventScroll: true });
  const count = results.length
    ? results.length + (showingArchive ? " 个已归档条目" : " 个游戏条目")
    : query ? "没有匹配的游戏条目" : showingArchive ? "没有已归档的游戏条目" : "游戏库为空";
  status.textContent = query ? "“" + search.value.trim() + "” · " + count : count;
  return loadVisibleCovers();
}

function setLibraryBusy(busy: boolean): void {
  refresh.disabled = busy;
  syncLibrary.disabled = busy;
  setAddGameDisabled(busy);
  archiveToggle.disabled = busy;
  library.inert = busy;
  selectedDetails.inert = busy;
}

async function loadLibrary(message?: string, archived = showingArchive, preferredId?: number): Promise<void> {
  const initialLoad = search.disabled;
  const requestedAt = performance.now();
  loadVersion++;
  setLibraryBusy(true);
  try {
    const { entries, measure_startup } = await invoke<GameLibrary<GameOverview>>("library_overview", { archived });
    const receivedAt = performance.now();
    games = entries;
    showingArchive = archived;
    void cheats.refresh();
    archiveToggle.setAttribute("aria-pressed", String(archived));
    addGameHost.hidden = archived;
    const previousId = selectedGame?.id;
    const visibleCovers = renderLibrary(preferredId);
    if (previousId === selectedGame?.id) void refreshSelectedStats();
    search.disabled = false;
    if (message) status.textContent = message;
    if (initialLoad && measure_startup) {
      void recordStartup(games, visibleCovers, receivedAt - requestedAt, performance.now() - receivedAt)
        .catch(console.warn);
    }
  } catch (error) {
    status.textContent = (message ? message + "。" : "") + "无法读取游戏库 · " + String(error);
  } finally {
    setLibraryBusy(false);
  }
}

async function checkLibraryActivity(): Promise<void> {
  if (document.hidden || library.inert || checkingLibrary) return;
  const version = loadVersion;
  checkingLibrary = true;
  try {
    const { entries } = await invoke<GameLibrary<GameOverview>>("library_overview", { archived: showingArchive });
    if (version !== loadVersion || library.inert) return;
    const unchanged = entries.length === games.length && entries.every((game, index) =>
      game.id === games[index].id && game.title === games[index].title &&
      game.has_cover === games[index].has_cover && game.installed === games[index].installed &&
      game.added_unix_ms === games[index].added_unix_ms
    );
    const previousId = selectedGame?.id;
    if (!unchanged) {
      games = entries;
      void cheats.refresh();
      renderLibrary();
    }
    if (previousId === selectedGame?.id) await refreshSelectedStats();
  } catch (error) {
    console.warn("无法更新游戏库", error);
  } finally {
    checkingLibrary = false;
  }
}

async function changeArchiveStatus(game: Game, archived: boolean, action: string): Promise<void> {
  setLibraryBusy(true);
  try {
    await invoke("set_archived", { id: game.id, archived });
    await loadLibrary("已" + action + " " + game.title);
    toolbarMore.focus();
  } catch (error) {
    status.textContent = "无法" + action + " " + game.title + " · " + String(error);
  } finally {
    setLibraryBusy(false);
  }
}

function showFormError(message = ""): void {
  formError.textContent = message;
  formError.hidden = !message;
}

async function choosePath(
  field: HTMLInputElement,
  kind: "executable" | "working_directory" | "save_directory" | "cover",
): Promise<void> {
  fields.disabled = true;
  showFormError();
  try {
    const selected = await invoke<string | null>("choose_path", { kind });
    if (selected !== null) {
      field.value = selected;
      if (kind === "cover") covers.setLocal(selected);
    }
  } catch (error) {
    showFormError("无法选择路径 · " + String(error));
  } finally {
    fields.disabled = false;
    field.focus();
  }
}

async function recordStartup(
  games: Game[],
  visibleCovers: HTMLImageElement[],
  libraryIpcMs: number,
  renderMs: number,
): Promise<void> {
  const coversStartedAt = performance.now();
  const decoded = await Promise.allSettled(visibleCovers.map(image => image.decode()));
  const decodedAt = performance.now();
  await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
  await invoke("library_ready", {
    frontend: {
      library_ipc_ms: libraryIpcMs,
      render_ms: renderMs,
      covers_ms: decodedAt - coversStartedAt,
      paint_ms: performance.now() - decodedAt,
    },
    entries: games.length,
    coveredEntries: games.filter(game => game.has_cover).length,
    visibleCovers: visibleCovers.length,
    decodedCovers: decoded.filter(result => result.status === "fulfilled").length,
  });
}

search.addEventListener("input", () => { renderLibrary(); });
search.addEventListener("keydown", event => {
  if (event.key !== "Enter" || event.isComposing) return;
  event.preventDefault();
  (gameCardButton(selectedGame?.id) ?? toolbarMore).focus();
});
window.setInterval(() => { void checkLibraryActivity(); }, 2000);
document.addEventListener("visibilitychange", () => { void checkLibraryActivity(); });
library.addEventListener("wheel", event => {
  if (event.ctrlKey || event.shiftKey || Math.abs(event.deltaX) >= Math.abs(event.deltaY)) return;
  const scale = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 :
    event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? library.clientWidth : 1;
  const before = library.scrollLeft;
  library.scrollLeft += event.deltaY * scale;
  if (library.scrollLeft !== before) event.preventDefault();
}, { passive: false });
library.addEventListener("keydown", event => {
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  const button = event.target;
  if (!(button instanceof HTMLButtonElement) || !button.matches(".game-entry")) return;
  event.preventDefault();
  const card = button.parentElement!;
  const sibling = event.key === "ArrowLeft" ? card.previousElementSibling : card.nextElementSibling;
  const nextButton = sibling?.querySelector<HTMLButtonElement>(".game-entry");
  if (nextButton) {
    nextButton.click();
    nextButton.focus({ preventScroll: true });
  }
});
async function checkDrive(): Promise<string | undefined> {
  try {
    const result = await invoke<DriveSync>("drive_sync");
    return result.warnings.length ? result.warnings.join("。") : undefined;
  } catch (error) {
    return "无法同步 Drive · " + String(error);
  }
}

async function refreshFromDrive(): Promise<void> {
  setLibraryBusy(true);
  await loadLibrary(await checkDrive());
}

function openDriveSettings(settings: DriveSettings): void {
  firstDriveSetup = !settings.confirmed;
  librarySyncFolder.value = settings.root ?? settings.candidate ?? "";
  driveSkip.hidden = settings.confirmed && !settings.root;
  driveSkipLabel.textContent = settings.root ? "停用同步" : "暂时跳过";
  document.querySelector<HTMLButtonElement>("#sync-library-cancel")!.hidden = !settings.confirmed;
  syncLibraryError.hidden = true;
  syncLibraryDialog.showModal();
}

refresh.addEventListener("click", () => { void refreshFromDrive(); });
syncLibrary.addEventListener("click", async () => {
  try {
    openDriveSettings(await invoke<DriveSettings>("drive_settings"));
  } catch (error) {
    status.textContent = "无法读取 Drive 设置 · " + String(error);
  }
});
document.querySelector("#sync-library-cancel")!.addEventListener("click", () => {
  syncLibraryDialog.close();
});
syncLibraryDialog.addEventListener("cancel", event => {
  if (syncLibraryFields.disabled || firstDriveSetup) {
    event.preventDefault();
    if (!syncLibraryFields.disabled) void configureDrive(null);
  }
});
document.querySelector("#library-sync-browse")!.addEventListener("click", async () => {
  syncLibraryFields.disabled = true;
  syncLibraryError.hidden = true;
  try {
    const selected = await invoke<string | null>("choose_path", { kind: "drive_root" });
    if (selected !== null) librarySyncFolder.value = selected;
  } catch (error) {
    syncLibraryError.textContent = "无法选择文件夹 · " + String(error);
    syncLibraryError.hidden = false;
  } finally {
    syncLibraryFields.disabled = false;
    librarySyncFolder.focus();
  }
});
async function configureDrive(root: string | null): Promise<void> {
  if (syncLibraryFields.disabled) return;
  syncLibraryFields.disabled = true;
  syncLibraryError.hidden = true;
  try {
    const summary = await invoke<DriveSync>("drive_configure", { root });
    syncLibraryDialog.close();
    const message = root ? "已启用 Drive 同步。" : "Drive 同步已停用。";
    await loadLibrary(message + summary.warnings.join("。"));
  } catch (error) {
    syncLibraryError.textContent = "无法保存 Drive 设置 · " + String(error);
    syncLibraryError.hidden = false;
  } finally {
    syncLibraryFields.disabled = false;
  }
}

driveSkip.addEventListener("click", () => { void configureDrive(null); });
syncLibraryForm.addEventListener("submit", event => {
  event.preventDefault();
  const root = librarySyncFolder.value.trim();
  if (root) void configureDrive(root);
});
archiveToggle.addEventListener("click", async () => {
  await loadLibrary(undefined, !showingArchive);
});
function nameMatches(title: string, query: string): boolean {
  const name = title.normalize("NFKC").toLowerCase();
  const words = query.normalize("NFKC").toLowerCase().trim().split(/\s+/);
  return words.every(word => name.includes(word));
}

function renderEntryCandidates(): void {
  const candidates = entryCandidates.filter(game => nameMatches(game.title, entrySearch.value));
  entryResults.replaceChildren(...candidates.map(game => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "action entry-result";
    const cover = document.createElement("span");
    cover.className = "entry-cover";
    cover.setAttribute("aria-hidden", "true");
    if (game.has_cover) {
      const image = new Image();
      image.alt = "";
      image.loading = "lazy";
      image.src = "http://cover.localhost/" + game.id + "?version=" + loadVersion;
      cover.append(image);
    }
    const text = document.createElement("span");
    const title = document.createElement("strong");
    title.textContent = game.title;
    const state = document.createElement("small");
    state.textContent = (game.installed ? "已配置本机安装" : "未配置本机安装") + (game.archived ? " · 已归档" : "");
    text.append(title, state);
    button.append(cover, text);
    if (linkSource) button.setAttribute("aria-pressed", String(game.id === linkTarget?.id));
    button.addEventListener("click", () => {
      if (linkSource) {
        void chooseLinkTarget(game, button);
      } else {
        entryPicker.close();
        void openGameForm(game, game.archived, true);
      }
    });
    return button;
  }));
  if (!candidates.length) entryResults.textContent = "没有匹配的游戏条目";
  observeLiquidControls(entryResults);
}

async function chooseLinkTarget(game: EntryCandidate, button: HTMLButtonElement): Promise<void> {
  const source = linkSource!;
  linkTarget = game;
  entryResults.querySelector('[aria-pressed="true"]')?.setAttribute("aria-pressed", "false");
  button.setAttribute("aria-pressed", "true");
  const needsChoice = source.installed && game.installed;
  entryInstallation.hidden = entryInstallationLabel.hidden = !needsChoice;
  entryLink.disabled = needsChoice;
  if (!needsChoice) return;
  entryPickerFields.disabled = true;
  try {
    const installations = await Promise.all([source, game].map(entry =>
      invoke<GameDetails>("game_details", { id: entry.id }),
    ));
    entryInstallation.replaceChildren(new Option("请选择本机安装", ""), ...installations.map((entry, index) =>
      new Option((index === 0 ? "原条目 · " : "目标条目 · ") + entry.installation?.executable, index === 0 ? "source" : "target"),
    ));
  } catch (error) {
    setSaveNotice(entryNotice, "无法读取本机安装 · " + String(error));
  } finally {
    entryPickerFields.disabled = false;
  }
}

async function openEntryPicker(source?: Game): Promise<void> {
  linkSource = source;
  linkTarget = undefined;
  entryCandidates = [];
  entryHeading.textContent = source ? "关联游戏条目 · " + source.title : "添加游戏";
  entrySearch.value = source?.title ?? "";
  entryResults.replaceChildren();
  observeLiquidControls(entryResults);
  entryInstallation.hidden = entryInstallationLabel.hidden = true;
  entryCreate.hidden = Boolean(source);
  entryLink.hidden = !source;
  entryLink.disabled = true;
  entryPickerFields.disabled = true;
  setSaveNotice(entryNotice, "正在检查游戏条目…");
  entryPicker.showModal();
  try {
    const warning = await checkDrive();
    const grouped = await Promise.all([false, true].map(async archived => {
      const { entries } = await invoke<GameLibrary>("games", { archived });
      return entries.filter(game => game.id !== source?.id).map(game => ({ ...game, archived }));
    }));
    entryCandidates = grouped.flat();
    renderEntryCandidates();
    setSaveNotice(entryNotice, warning);
  } catch (error) {
    setSaveNotice(entryNotice, "无法读取条目 · " + String(error));
  } finally {
    entryPickerFields.disabled = false;
    entrySearch.focus();
    entrySearch.select();
  }
}

entrySearch.addEventListener("input", () => {
  if (linkTarget && !nameMatches(linkTarget.title, entrySearch.value)) {
    linkTarget = undefined;
    entryLink.disabled = true;
    entryInstallation.hidden = entryInstallationLabel.hidden = true;
  }
  renderEntryCandidates();
});
entryInstallation.addEventListener("change", () => { entryLink.disabled = !entryInstallation.value; });
entryPicker.addEventListener("cancel", event => {
  if (entryPickerFields.disabled) event.preventDefault();
});
entryLink.addEventListener("click", async () => {
  if (!linkSource || !linkTarget) return;
  entryPickerFields.disabled = true;
  try {
    const result = await invoke<DriveSync>("link_game", {
      source: linkSource.id,
      target: linkTarget.id,
      choice: entryInstallation.hidden ? null : entryInstallation.value,
    });
    entryPicker.close();
    await loadLibrary("已关联到 " + linkTarget.title + "。" + result.warnings.join("。"), linkTarget.archived);
  } catch (error) {
    setSaveNotice(entryNotice, "无法关联条目 · " + String(error));
  } finally {
    entryPickerFields.disabled = false;
  }
});
document.querySelector("#entry-cancel")!.addEventListener("click", () => entryPicker.close());
entryCreate.addEventListener("click", () => {
  entryPicker.close();
  void openGameForm(undefined, false, false, entrySearch.value.trim());
});
document.querySelector("#cancel-game")!.addEventListener("click", () => dialog.close());
dialog.addEventListener("cancel", event => {
  if (fields.disabled) event.preventDefault();
});
document.querySelector("#browse-executable")!.addEventListener("click", () => {
  void choosePath(executable, "executable");
});
document.querySelector("#browse-cwd")!.addEventListener("click", () => {
  void choosePath(workingDirectory, "working_directory");
});
document.querySelector("#browse-save-dir")!.addEventListener("click", () => {
  void choosePath(saveDirectory, "save_directory");
});
browseCover.addEventListener("click", () => { void choosePath(coverPath, "cover"); });
keepOriginalCover.addEventListener("click", () => {
  covers.keepOriginal();
  form.requestSubmit();
});

async function openGameForm(game?: Game, archived = false, reuse = false, newTitle = ""): Promise<void> {
  editing = null;
  form.reset();
  keepOriginalCover.hidden = true;
  showFormError();
  formHeading.textContent = reuse || game && !game.installed ? "配置本机安装" : game ? "编辑游戏" : "新建游戏条目";
  saveGameLabel.textContent = game ? "保存更改" : "添加到游戏库";
  fields.disabled = Boolean(game);
  titleInput.readOnly = reuse;
  browseCover.disabled = reuse;
  executable.required = true;
  titleInput.value = newTitle;
  covers.reset(reuse ? "reuse" : game ? "edit" : "add");
  dialog.showModal();
  if (!game) return;

  try {
    const original = await invoke<GameDetails>("game_details", { id: game.id });
    const installation = original.installation;
    titleInput.value = original.title;
    executable.value = installation?.executable ?? "";
    workingDirectory.value = installation?.working_directory ?? "";
    saveDirectory.value = installation?.save_directory ?? "";
    if (original.has_cover) covers.setOriginal(`http://cover.localhost/${game.id}?version=${loadVersion}`);
    // Preserve a final empty argument when displaying the argument list.
    const launchArgs = installation?.args ?? [];
    args.value = launchArgs.join("\n") + (launchArgs.at(-1) === "" ? "\n" : "");
    editing = { id: game.id, initial: gameFormValues(), archived };
  } catch (error) {
    dialog.close();
    status.textContent = "无法读取游戏配置 · " + String(error);
  } finally {
    fields.disabled = false;
    if (dialog.open) (reuse ? executable : titleInput).focus();
  }
}

function gameFormValues(): GameFormValues {
  return {
    title: titleInput.value,
    executable: executable.value,
    argumentText: args.value,
    workingDirectory: workingDirectory.value,
    saveDirectory: saveDirectory.value,
  };
}

form.addEventListener("submit", async event => {
  event.preventDefault();
  if (fields.disabled) return;
  fields.disabled = true;
  keepOriginalCover.hidden = true;
  showFormError();
  const values = gameFormValues();
  const saveDir = values.saveDirectory.trim() ? values.saveDirectory : null;
  const launchArgs = values.argumentText
    ? values.argumentText.replace(/\n$/, "").split("\n")
    : [];
  const selection = covers.selection;
  const localCover = selection.kind === "local" ? selection.path : null;
  const onlineCover = selection.kind === "online"
    ? { url: selection.grid.url, automatic: selection.automatic } : null;
  try {
    let result: GameSave;
    if (editing) {
      const { initial } = editing;
      const cwdChanged = values.workingDirectory !== initial.workingDirectory;
      const cwdEdit = values.workingDirectory.trim() ? { set: values.workingDirectory } : "clear";
      const saveDirChanged = values.saveDirectory !== initial.saveDirectory;
      const saveDirEdit = saveDir === null ? "clear" : { set: saveDir };
      result = await invoke<GameSave>("edit_game", {
        id: editing.id,
        onlineCover,
        edit: {
          title: values.title !== initial.title ? values.title : undefined,
          executable: values.executable !== initial.executable ? values.executable : undefined,
          args: values.argumentText !== initial.argumentText ? launchArgs : undefined,
          working_directory: cwdChanged ? cwdEdit : undefined,
          save_directory: saveDirChanged ? saveDirEdit : undefined,
          cover: localCover ? { set: localCover } : selection.kind === "clear" ? "clear" : undefined,
        },
      });
    } else {
      result = await invoke<GameSave>("add_game", {
        title: values.title,
        cover: localCover,
        onlineCover,
        installation: {
          executable: values.executable.trim(),
          args: launchArgs,
          working_directory: values.workingDirectory.trim() || null,
          save_directory: saveDir,
        },
      });
    }
    if (result.status === "cover_download_failed") {
      showFormError(`${result.message}。可以重试保存，或继续使用原来的封面设置。`);
      keepOriginalCoverLabel.textContent = covers.hasOriginal ? "保留原封面并保存" : "不带封面保存";
      keepOriginalCover.hidden = false;
      return;
    }
    const { game, cover_warning: coverWarning } = result;
    dialog.close();
    search.value = "";
    const message = (editing ? "已保存 " : "已添加 ") + game.title;
    await loadLibrary(message + (coverWarning ? " · 推荐封面下载失败" : ""), editing?.archived ?? false,
      editing ? undefined : game.id);
    (gameCardButton(selectedGame?.id) ?? toolbarMore).focus({ preventScroll: true });
  } catch (error) {
    showFormError((editing ? "无法保存更改" : "无法添加游戏") + " · " + String(error));
  } finally {
    fields.disabled = false;
  }
});

async function start(): Promise<void> {
  document.body.inert = true;
  await loadLibrary();
  if (search.disabled) { document.body.inert = false; return; }
  let initializing = true;
  await startUpdates(() => initializing || launchFields.disabled || library.inert || !toolbarOptions.hidden);
  document.body.inert = false;
  try {
    const settings = await invoke<DriveSettings>("drive_settings");
    if (!settings.confirmed) openDriveSettings(settings);
    else if (settings.root) await loadLibrary(await checkDrive());
  } catch (error) {
    console.warn("无法读取 Drive 设置", error);
  } finally {
    initializing = false;
  }
}

void start();

export {};
