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

async function loadLibrary(): Promise<void> {
  const requestedAt = performance.now();
  const { entries: games, measure_startup } = await invoke<{
    entries: Game[]; measure_startup: boolean;
  }>("games");
  const receivedAt = performance.now();
  function render(): HTMLImageElement[] {
    coverVisibility.disconnect();
    const query = search.value.trim().toLocaleLowerCase();
    const results = games.filter(game => game.title.toLocaleLowerCase().includes(query));
    library.replaceChildren(...results.map(gameCard));
    status.textContent = results.length ? results.length + " 个游戏条目" : "没有匹配的游戏条目";
    return loadVisibleCovers();
  }
  const visibleCovers = render();
  search.addEventListener("input", render);
  search.disabled = false;
  if (measure_startup) {
    void recordStartup(games, visibleCovers, receivedAt - requestedAt, performance.now() - receivedAt)
      .catch(console.warn);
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

void loadLibrary().catch(error => { status.textContent = "无法读取游戏库 · " + String(error); });

export {};
