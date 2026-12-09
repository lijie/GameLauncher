interface Game {
  id: number;
  title: string;
  has_cover: boolean;
}

declare global {
  interface Window {
    __TAURI__: { core: { invoke<T>(command: string, args?: object): Promise<T> } };
  }
}

const { invoke } = window.__TAURI__.core;
const library = document.querySelector<HTMLDivElement>("#library")!;
const search = document.querySelector<HTMLInputElement>("#search")!;
const status = document.querySelector<HTMLParagraphElement>("#status")!;
const refresh = document.querySelector<HTMLButtonElement>("#refresh-library")!;
const addGame = document.querySelector<HTMLButtonElement>("#add-game")!;
const dialog = document.querySelector<HTMLDialogElement>("#add-game-dialog")!;
const form = document.querySelector<HTMLFormElement>("#game-form")!;
const fields = document.querySelector<HTMLFieldSetElement>("#game-fields")!;
const titleInput = document.querySelector<HTMLInputElement>("#game-title")!;
const executable = document.querySelector<HTMLInputElement>("#game-executable")!;
const args = document.querySelector<HTMLTextAreaElement>("#game-args")!;
const workingDirectory = document.querySelector<HTMLInputElement>("#game-cwd")!;
const formError = document.querySelector<HTMLParagraphElement>("#game-form-error")!;
let games: Game[] = [];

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

function gameCard(game: Game): HTMLButtonElement {
  const button = document.createElement("button");
  button.className = "game";
  button.type = "button";

  const cover = document.createElement("span");
  cover.className = "cover";
  cover.setAttribute("aria-hidden", "true");
  cover.textContent = game.title;
  if (game.has_cover) {
    const image = new Image();
    image.alt = "";
    image.decoding = "async";
    image.addEventListener("error", () => { cover.textContent = game.title; }, { once: true });
    image.dataset.src = "http://cover.localhost/" + game.id;
    cover.replaceChildren(image);
  }

  const title = document.createElement("span");
  title.className = "game-title";
  title.textContent = game.title;
  button.append(cover, title);

  button.addEventListener("click", async () => {
    button.disabled = true;
    try {
      await invoke("launch_game", { id: game.id });
      status.textContent = "已启动 " + game.title;
    } catch (error) {
      status.textContent = "无法启动 " + game.title + " · " + String(error);
    } finally {
      button.disabled = false;
    }
  });

  return button;
}

function renderLibrary(): HTMLImageElement[] {
  coverVisibility.disconnect();
  const query = search.value.trim().toLocaleLowerCase();
  const results = games.filter(game => game.title.toLocaleLowerCase().includes(query));
  library.replaceChildren(...results.map(gameCard));
  status.textContent = results.length
    ? results.length + " 个游戏条目"
    : query ? "没有匹配的游戏条目" : "游戏库为空";
  return loadVisibleCovers();
}

async function loadLibrary(addedTitle?: string): Promise<void> {
  const initialLoad = search.disabled;
  const requestedAt = performance.now();
  refresh.disabled = true;
  addGame.disabled = true;
  try {
    const { entries, measure_startup } = await invoke<{
      entries: Game[]; measure_startup: boolean;
    }>("games");
    const receivedAt = performance.now();
    games = entries;
    const visibleCovers = renderLibrary();
    search.disabled = false;
    if (addedTitle) status.textContent = "已添加 " + addedTitle;
    if (initialLoad && measure_startup) {
      void recordStartup(games, visibleCovers, receivedAt - requestedAt, performance.now() - receivedAt)
        .catch(console.warn);
    }
  } catch (error) {
    const saved = addedTitle ? "已添加 " + addedTitle + "。" : "";
    status.textContent = saved + "无法读取游戏库 · " + String(error);
  } finally {
    refresh.disabled = false;
    addGame.disabled = false;
  }
}

function showFormError(message = ""): void {
  formError.textContent = message;
  formError.hidden = !message;
}

async function choosePath(
  field: HTMLInputElement,
  kind: "executable" | "working_directory",
): Promise<void> {
  fields.disabled = true;
  showFormError();
  try {
    const selected = await invoke<string | null>("choose_installation_path", { kind });
    if (selected !== null) field.value = selected;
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
refresh.addEventListener("click", () => { void loadLibrary(); });
addGame.addEventListener("click", () => {
  form.reset();
  showFormError();
  dialog.showModal();
});
document.querySelector("#cancel-add")!.addEventListener("click", () => dialog.close());
dialog.addEventListener("cancel", event => {
  if (fields.disabled) event.preventDefault();
});
document.querySelector("#browse-executable")!.addEventListener("click", () => {
  void choosePath(executable, "executable");
});
document.querySelector("#browse-cwd")!.addEventListener("click", () => {
  void choosePath(workingDirectory, "working_directory");
});

form.addEventListener("submit", async event => {
  event.preventDefault();
  if (fields.disabled) return;
  fields.disabled = true;
  showFormError();
  const argumentLines = args.value;
  try {
    const game = await invoke<Game>("add_game", {
      title: titleInput.value,
      installation: {
        executable: executable.value.trim(),
        args: argumentLines ? argumentLines.replace(/\n$/, "").split("\n") : [],
        working_directory: workingDirectory.value.trim() || null,
      },
    });
    dialog.close();
    search.value = "";
    await loadLibrary(game.title);
    addGame.focus();
  } catch (error) {
    showFormError("无法添加游戏 · " + String(error));
  } finally {
    fields.disabled = false;
  }
});

void loadLibrary();

export {};
