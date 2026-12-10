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
  | { installation: Installation; drive_sync: DriveSync }
  | { installation: null; drive_sync?: never }
);

type DriveSync =
  | { status: "disabled" | "pending" }
  | { status: "linked"; folder_id: string };

interface DriveFolder {
  id: string;
  name: string;
}

interface LibrarySync {
  published: number;
  imported: number;
  updated: number;
}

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
const driveDialog = document.querySelector<HTMLDialogElement>("#drive-dialog")!;
const driveHeading = document.querySelector<HTMLHeadingElement>("#drive-heading")!;
const driveStatus = document.querySelector<HTMLParagraphElement>("#drive-status")!;
const driveFeedback = document.querySelector<HTMLParagraphElement>("#drive-feedback")!;
const driveError = document.querySelector<HTMLParagraphElement>("#drive-error")!;
const driveFields = document.querySelector<HTMLFieldSetElement>("#drive-fields")!;
const driveEnable = document.querySelector<HTMLButtonElement>("#drive-enable")!;
const driveSetup = document.querySelector<HTMLDivElement>("#drive-setup")!;
const driveChoices = document.querySelector<HTMLDivElement>("#drive-choices")!;
const driveFolders = document.querySelector<HTMLSelectElement>("#drive-folders")!;
const driveLink = document.querySelector<HTMLButtonElement>("#drive-link")!;
let driveGame: { id: number } | null = null;

const playedDate = new Intl.DateTimeFormat(document.documentElement.lang, {
  dateStyle: "medium", timeStyle: "medium",
});
let games: Game[] = [];
let showingArchive = false;
let editing: { id: number; initial: GameFormValues } | null = null;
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

function setDriveNotice(element: HTMLParagraphElement, message = ""): void {
  element.textContent = message;
  element.hidden = !message;
}

function showDriveSync(sync: DriveSync): void {
  driveEnable.hidden = sync.status !== "disabled";
  driveSetup.hidden = sync.status !== "pending";
  driveStatus.textContent = sync.status === "linked"
    ? "已关联 · Google Drive 文件夹 ID " + sync.folder_id
    : sync.status === "pending"
      ? "已启用。联网后可创建或关联云端存档目录。"
      : "尚未启用 Google Drive 同步";
}

async function runDriveAction<T>(
  command: string, params: object, progress: string, onSuccess: (result: T) => void,
): Promise<void> {
  const game = driveGame;
  driveFields.disabled = true;
  setDriveNotice(driveError);
  setDriveNotice(driveFeedback, progress);
  try {
    const result = await invoke<T>(command, params);
    if (driveGame === game) {
      setDriveNotice(driveFeedback);
      onSuccess(result);
    }
  } catch (error) {
    if (driveGame === game) {
      setDriveNotice(driveFeedback);
      setDriveNotice(driveError, String(error));
    }
  } finally {
    if (driveGame === game) driveFields.disabled = false;
  }
}

function openDriveDialog(game: Game): void {
  driveGame = { id: game.id };
  driveHeading.textContent = game.title + " · 云端存档";
  driveStatus.textContent = "";
  driveEnable.hidden = true;
  driveSetup.hidden = true;
  driveChoices.hidden = true;
  driveDialog.showModal();
  void runDriveAction<GameDetails>("game_details", { id: game.id }, "正在读取配置…", details => {
    if (details.installation) showDriveSync(details.drive_sync);
  });
}

driveDialog.addEventListener("close", () => {
  if (!driveDialog.open) driveGame = null;
});
driveEnable.addEventListener("click", () => {
  void runDriveAction<DriveSync>("drive_enable", { id: driveGame!.id }, "正在保存配置…", showDriveSync);
});
document.querySelector("#drive-authorize")!.addEventListener("click", () => {
  driveChoices.hidden = true;
  void runDriveAction("drive_authorize", {}, "请在浏览器中完成 Google 登录…", () => {
    setDriveNotice(driveFeedback, "已登录 Google Drive");
  });
});
document.querySelector("#drive-create")!.addEventListener("click", () => {
  driveChoices.hidden = true;
  void runDriveAction<DriveSync>(
    "drive_create", { id: driveGame!.id }, "正在创建云端存档目录…", showDriveSync,
  );
});
document.querySelector("#drive-list")!.addEventListener("click", () => {
  driveChoices.hidden = true;
  void runDriveAction<DriveFolder[]>("drive_list", {}, "正在查找云端存档目录…", folders => {
    if (!folders.length) {
      setDriveNotice(driveFeedback, "未找到已有云端存档目录");
      return;
    }
    const placeholder = new Option("请选择目录", "");
    placeholder.disabled = true;
    driveFolders.replaceChildren(placeholder, ...folders.map(folder =>
      new Option(folder.name + " · " + folder.id, folder.id)));
    driveFolders.value = "";
    driveLink.disabled = true;
    driveChoices.hidden = false;
  });
});
driveFolders.addEventListener("change", () => { driveLink.disabled = !driveFolders.value; });
driveLink.addEventListener("click", () => {
  void runDriveAction<DriveSync>(
    "drive_link", { id: driveGame!.id, folderId: driveFolders.value }, "正在关联目录…", showDriveSync,
  );
});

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
        await invoke("launch_game", { id: game.id });
        status.textContent = "已启动 " + game.title;
      } catch (error) {
        status.textContent = "无法启动 " + game.title + " · " + String(error);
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
      actions.append(gameAction(game, "云端存档", () => { openDriveDialog(game); }));
    }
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
refresh.addEventListener("click", () => { void loadLibrary(); });
syncLibrary.addEventListener("click", () => {
  syncLibraryError.hidden = true;
  syncLibraryDialog.showModal();
});
document.querySelector("#sync-library-cancel")!.addEventListener("click", () => {
  syncLibraryDialog.close();
});
syncLibraryDialog.addEventListener("cancel", event => {
  if (syncLibraryFields.disabled) event.preventDefault();
});
document.querySelector("#library-sync-browse")!.addEventListener("click", async () => {
  syncLibraryFields.disabled = true;
  syncLibraryError.hidden = true;
  try {
    const selected = await invoke<string | null>("choose_path", { kind: "library_sync_directory" });
    if (selected !== null) librarySyncFolder.value = selected;
  } catch (error) {
    syncLibraryError.textContent = "无法选择文件夹 · " + String(error);
    syncLibraryError.hidden = false;
  } finally {
    syncLibraryFields.disabled = false;
    librarySyncFolder.focus();
  }
});
syncLibraryForm.addEventListener("submit", async event => {
  event.preventDefault();
  if (syncLibraryFields.disabled) return;
  syncLibraryFields.disabled = true;
  syncLibraryError.hidden = true;
  try {
    const summary = await invoke<LibrarySync>("sync_library", { folder: librarySyncFolder.value.trim() });
    syncLibraryDialog.close();
    await loadLibrary("已同步。发布 " + summary.published + " 个版本，导入 "
      + summary.imported + " 个条目，更新 " + summary.updated + " 个条目。");
  } catch (error) {
    syncLibraryError.textContent = "无法同步游戏库 · " + String(error);
    syncLibraryError.hidden = false;
  } finally {
    syncLibraryFields.disabled = false;
  }
});
archiveToggle.addEventListener("click", async () => {
  await loadLibrary(undefined, !showingArchive);
  archiveToggle.focus();
});
addGame.addEventListener("click", () => { void openGameForm(); });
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

async function openGameForm(game?: Game): Promise<void> {
  editing = null;
  form.reset();
  coverCleared = false;
  coverPath.placeholder = "未设置封面";
  removeCover.hidden = true;
  showFormError();
  formHeading.textContent = game ? "编辑游戏" : "添加游戏";
  saveGame.textContent = game ? "保存更改" : "添加到游戏库";
  fields.disabled = Boolean(game);
  executable.required = !game || game.installed;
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
      removeCover.hidden = false;
    }
    // Preserve a final empty argument when displaying the argument list.
    const launchArgs = installation?.args ?? [];
    args.value = launchArgs.join("\n") + (launchArgs.at(-1) === "" ? "\n" : "");
    editing = { id: game.id, initial: gameFormValues() };
  } catch (error) {
    dialog.close();
    status.textContent = "无法读取游戏配置 · " + String(error);
  } finally {
    fields.disabled = false;
    if (dialog.open) titleInput.focus();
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
    await loadLibrary((editing ? "已保存 " : "已添加 ") + game.title);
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

void loadLibrary();

export {};
