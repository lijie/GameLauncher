interface Game {
  id: number;
  title: string;
  has_cover: boolean;
  installed: boolean;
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

type LaunchOutcome = { status: "launched"; save_notice?: string } | {
  status: "needs_choice";
  message: string;
  local_save: boolean;
  can_share: boolean;
  versions: SaveVersion[];
  heads: string[];
};

interface GameLibrary {
  entries: Game[];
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
    __TAURI__: { core: { invoke<T>(command: string, args?: object): Promise<T> } };
  }
}

const { invoke } = window.__TAURI__.core;
const library = document.querySelector<HTMLDivElement>("#library")!;
const search = document.querySelector<HTMLInputElement>("#search")!;
const sort = document.querySelector<HTMLSelectElement>("#sort")!;
const status = document.querySelector<HTMLParagraphElement>("#status")!;
const refresh = document.querySelector<HTMLButtonElement>("#refresh-library")!;
const syncLibrary = document.querySelector<HTMLButtonElement>("#sync-library")!;
const syncLibraryDialog = document.querySelector<HTMLDialogElement>("#sync-library-dialog")!;
const syncLibraryForm = document.querySelector<HTMLFormElement>("#sync-library-form")!;
const syncLibraryFields = document.querySelector<HTMLFieldSetElement>("#sync-library-fields")!;
const librarySyncFolder = document.querySelector<HTMLInputElement>("#library-sync-folder")!;
const syncLibraryError = document.querySelector<HTMLParagraphElement>("#sync-library-error")!;
const driveSkip = document.querySelector<HTMLButtonElement>("#drive-skip")!;
let firstDriveSetup = false;
const addGame = document.querySelector<HTMLButtonElement>("#add-game")!;
const archiveToggle = document.querySelector<HTMLButtonElement>("#show-archive")!;
const dialog = document.querySelector<HTMLDialogElement>("#game-dialog")!;
const formHeading = document.querySelector<HTMLHeadingElement>("#game-heading")!;
const saveGame = document.querySelector<HTMLButtonElement>("#save-game")!;
const form = document.querySelector<HTMLFormElement>("#game-form")!;
const fields = document.querySelector<HTMLFieldSetElement>("#game-fields")!;
const titleInput = document.querySelector<HTMLInputElement>("#game-title")!;
const executable = document.querySelector<HTMLInputElement>("#game-executable")!;
const args = document.querySelector<HTMLTextAreaElement>("#game-args")!;
const workingDirectory = document.querySelector<HTMLInputElement>("#game-cwd")!;
const saveDirectory = document.querySelector<HTMLInputElement>("#game-save-dir")!;
const coverPath = document.querySelector<HTMLInputElement>("#game-cover")!;
const removeCover = document.querySelector<HTMLButtonElement>("#remove-cover")!;
const browseCover = document.querySelector<HTMLButtonElement>("#browse-cover")!;
const formError = document.querySelector<HTMLParagraphElement>("#game-form-error")!;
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
let launchHeads: string[] = [];

const playedDate = new Intl.DateTimeFormat(document.documentElement.lang, {
  dateStyle: "medium", timeStyle: "medium",
});
let games: Game[] = [];
let showingArchive = false;
let editing: { id: number; initial: GameFormValues; archived: boolean } | null = null;
let coverCleared = false;
let loadVersion = 0;
let checkingRecent = false;

const coverVisibility = new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (entry.isIntersecting && entry.target instanceof HTMLImageElement) requestCover(entry.target);
  }
});

function requestCover(image: HTMLImageElement): void {
  const source = image.dataset.src;
  if (source) {
    coverVisibility.unobserve(image);
    image.src = source;
  }
}

function loadVisibleCovers(): HTMLImageElement[] {
  const visible = Array.from(library.querySelectorAll("img")).filter(image => {
    const bounds = image.getBoundingClientRect();
    if (bounds.top < window.innerHeight && bounds.bottom > 0) return true;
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
    content.replaceChildren(details);
  } catch (error) {
    content.textContent = "无法读取游玩记录 · " + String(error);
  }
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
    status.textContent = "已恢复存档并启动 " + game.title;
  });
});

async function launchForGame(game: Game, choice: LaunchChoice): Promise<void> {
  launchFields.disabled = true;
  setSaveNotice(launchError);
  status.textContent = "正在检查存档并启动 " + game.title + "…";
  try {
    const outcome = await invoke<LaunchOutcome>("launch_game", { id: game.id, choice });
    if (outcome.status === "launched") {
      if (launchDialog.open) launchDialog.close();
      status.textContent = "已启动 " + game.title + (outcome.save_notice ? " · " + outcome.save_notice : "");
      return;
    }
    launchTarget = game;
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
    if (launchTarget) void launchForGame(launchTarget, choice());
  });
}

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
launchDialog.addEventListener("close", () => { launchTarget = null; });

function gameAction(game: Game, label: string, onClick: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "game-action";
  button.type = "button";
  button.textContent = label;
  button.setAttribute("aria-label", game.title + " · " + label);
  button.addEventListener("click", onClick);
  return button;
}

function gameCard(game: Game): HTMLElement {
  const card = document.createElement("article");
  card.className = "game";
  card.dataset.gameId = String(game.id);
  const entry = document.createElement(showingArchive || !game.installed ? "div" : "button");
  entry.className = "game-entry";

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
  if (entry instanceof HTMLButtonElement) {
    entry.classList.add("game-launch");
    entry.type = "button";
    entry.addEventListener("click", async () => {
      if (entry.getAttribute("aria-disabled") === "true") return;
      entry.setAttribute("aria-disabled", "true");
      try {
        await launchForGame(game, { kind: "automatic" });
      } finally {
        entry.removeAttribute("aria-disabled");
      }
    });
  }

  const actions = document.createElement("div");
  actions.className = "game-actions";
  const history = gameAction(game, "游玩记录", () => { void showPlayHistory(game); });
  history.classList.add("game-history");
  actions.append(history);
  if (!showingArchive) {
    const edit = gameAction(game, game.installed ? "编辑" : "配置本机安装", () => {
      void openGameForm(game);
    });
    edit.classList.toggle("game-setup", !game.installed);
    actions.append(edit);
    if (game.installed) {
      actions.append(gameAction(game, "存档", () => { openSaveDialog(game); }));
    }
  }
  if (game.installed) {
    actions.append(gameAction(game, "关联条目", () => { void openEntryPicker(game); }));
  }
  const archiveEntry = !showingArchive;
  const archiveAction = archiveEntry ? "归档" : "恢复";
  actions.append(gameAction(game, archiveAction, () => {
    void changeArchiveStatus(game, archiveEntry, archiveAction);
  }));
  card.append(entry, actions);
  return card;
}

function renderLibrary(): HTMLImageElement[] {
  coverVisibility.disconnect();
  const query = search.value.trim().toLowerCase();
  const results = games.filter(game => game.title.toLowerCase().includes(query));
  const active = document.activeElement;
  const activeCard = active?.closest<HTMLElement>(".game");
  const cards = results.map(gameCard);
  library.replaceChildren(...cards);
  if (active instanceof HTMLButtonElement && activeCard) {
    const buttonIndex = Array.from(activeCard.querySelectorAll("button")).indexOf(active);
    const replacement = cards.find(card => card.dataset.gameId === activeCard.dataset.gameId);
    replacement?.querySelectorAll("button")[buttonIndex]?.focus();
  }
  status.textContent = results.length
    ? results.length + (showingArchive ? " 个已归档条目" : " 个游戏条目")
    : query ? "没有匹配的游戏条目" : showingArchive ? "没有已归档的游戏条目" : "游戏库为空";
  return loadVisibleCovers();
}

function setLibraryBusy(busy: boolean): void {
  refresh.disabled = busy;
  syncLibrary.disabled = busy;
  addGame.disabled = busy;
  archiveToggle.disabled = busy;
  sort.disabled = busy;
  library.inert = busy;
}

async function loadLibrary(message?: string, archived = showingArchive): Promise<void> {
  const initialLoad = search.disabled;
  const requestedAt = performance.now();
  loadVersion++;
  setLibraryBusy(true);
  try {
    const { entries, measure_startup } = await invoke<GameLibrary>("games", {
      archived, recent: sort.value === "recent",
    });
    const receivedAt = performance.now();
    games = entries;
    showingArchive = archived;
    archiveToggle.setAttribute("aria-pressed", String(archived));
    addGame.hidden = archived;
    const visibleCovers = renderLibrary();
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

async function checkRecentGames(): Promise<void> {
  if (sort.value !== "recent" || document.hidden || library.inert || checkingRecent) return;
  const version = loadVersion;
  checkingRecent = true;
  try {
    const { entries } = await invoke<GameLibrary>("games", { archived: showingArchive, recent: true });
    if (version !== loadVersion || library.inert) return;
    const unchanged = entries.length === games.length && entries.every((game, index) =>
      game.id === games[index].id && game.title === games[index].title &&
      game.has_cover === games[index].has_cover && game.installed === games[index].installed
    );
    if (!unchanged) {
      loadVersion++;
      games = entries;
      renderLibrary();
    }
  } catch (error) {
    console.warn("无法更新最近游玩顺序", error);
  } finally {
    checkingRecent = false;
  }
}

async function changeArchiveStatus(game: Game, archived: boolean, action: string): Promise<void> {
  setLibraryBusy(true);
  try {
    await invoke("set_archived", { id: game.id, archived });
    await loadLibrary("已" + action + " " + game.title);
    archiveToggle.focus();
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
      if (kind === "cover") {
        coverCleared = false;
        removeCover.hidden = false;
      }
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

search.addEventListener("input", renderLibrary);
sort.addEventListener("change", async () => {
  await loadLibrary();
  sort.focus();
});
window.setInterval(() => { void checkRecentGames(); }, 2000);
library.addEventListener("keydown", event => {
  const button = event.target;
  const primaryActions = ".game-launch, .game-setup";
  if (!(button instanceof HTMLButtonElement) || !button.matches(primaryActions)) return;
  const columns = getComputedStyle(library).gridTemplateColumns.split(" ").length;
  const offset = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[event.key];
  if (offset === undefined) return;
  const entries = Array.from(library.querySelectorAll<HTMLButtonElement>(primaryActions));
  event.preventDefault();
  entries[entries.indexOf(button) + offset]?.focus();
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
  driveSkip.textContent = settings.root ? "停用同步" : "暂时跳过";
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
  archiveToggle.focus();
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
addGame.addEventListener("click", () => { void openEntryPicker(); });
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
removeCover.addEventListener("click", () => {
  coverCleared = true;
  coverPath.value = "";
  coverPath.placeholder = "未设置封面";
  removeCover.hidden = true;
  browseCover.focus();
});

async function openGameForm(game?: Game, archived = false, reuse = false, newTitle = ""): Promise<void> {
  editing = null;
  form.reset();
  coverCleared = false;
  coverPath.placeholder = "未设置封面";
  removeCover.hidden = true;
  showFormError();
  formHeading.textContent = reuse || game && !game.installed ? "配置本机安装" : game ? "编辑游戏" : "新建游戏条目";
  saveGame.textContent = game ? "保存更改" : "添加到游戏库";
  fields.disabled = Boolean(game);
  titleInput.readOnly = reuse;
  browseCover.disabled = reuse;
  executable.required = true;
  titleInput.value = newTitle;
  dialog.showModal();
  if (!game) return;

  try {
    const original = await invoke<GameDetails>("game_details", { id: game.id });
    const installation = original.installation;
    titleInput.value = original.title;
    executable.value = installation?.executable ?? "";
    workingDirectory.value = installation?.working_directory ?? "";
    saveDirectory.value = installation?.save_directory ?? "";
    if (original.has_cover) {
      coverPath.placeholder = "已设置封面";
      removeCover.hidden = reuse;
    }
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
  showFormError();
  const values = gameFormValues();
  const saveDir = values.saveDirectory.trim() ? values.saveDirectory : null;
  const launchArgs = values.argumentText
    ? values.argumentText.replace(/\n$/, "").split("\n")
    : [];
  try {
    let game: Game;
    if (editing) {
      const { initial } = editing;
      const cwdChanged = values.workingDirectory !== initial.workingDirectory;
      const cwdEdit = values.workingDirectory.trim() ? { set: values.workingDirectory } : "clear";
      const saveDirChanged = values.saveDirectory !== initial.saveDirectory;
      const saveDirEdit = saveDir === null ? "clear" : { set: saveDir };
      game = await invoke<Game>("edit_game", {
        id: editing.id,
        edit: {
          title: values.title !== initial.title ? values.title : undefined,
          executable: values.executable !== initial.executable ? values.executable : undefined,
          args: values.argumentText !== initial.argumentText ? launchArgs : undefined,
          working_directory: cwdChanged ? cwdEdit : undefined,
          save_directory: saveDirChanged ? saveDirEdit : undefined,
          cover: coverPath.value ? { set: coverPath.value } : coverCleared ? "clear" : undefined,
        },
      });
    } else {
      game = await invoke<Game>("add_game", {
        title: values.title,
        cover: coverPath.value || null,
        installation: {
          executable: values.executable.trim(),
          args: launchArgs,
          working_directory: values.workingDirectory.trim() || null,
          save_directory: saveDir,
        },
      });
    }
    dialog.close();
    search.value = "";
    await loadLibrary((editing ? "已保存 " : "已添加 ") + game.title, editing?.archived ?? false);
    const focusTarget = editing
      ? library.querySelector<HTMLButtonElement>('[data-game-id="' + game.id + '"] .game-launch')
      : addGame;
    (focusTarget ?? archiveToggle).focus();
  } catch (error) {
    showFormError((editing ? "无法保存更改" : "无法添加游戏") + " · " + String(error));
  } finally {
    fields.disabled = false;
  }
});

async function start(): Promise<void> {
  await loadLibrary();
  try {
    const settings = await invoke<DriveSettings>("drive_settings");
    if (!settings.confirmed) openDriveSettings(settings);
    else if (settings.root) await loadLibrary(await checkDrive());
  } catch (error) {
    console.warn("无法读取 Drive 设置", error);
  }
}

void start();

export {};
