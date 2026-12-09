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
    image.loading = "lazy";
    image.decoding = "async";
    image.addEventListener("error", () => { cover.textContent = game.title; }, { once: true });
    image.src = "http://cover.localhost/" + game.id;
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
  const { entries: games, measure_startup } = await invoke<{
    entries: Game[]; measure_startup: boolean;
  }>("games");
  function render(): void {
    const query = search.value.trim().toLocaleLowerCase();
    const results = games.filter(game => game.title.toLocaleLowerCase().includes(query));
    library.replaceChildren(...results.map(gameCard));
    status.textContent = results.length ? results.length + " 个游戏条目" : "没有匹配的游戏条目";
  }
  render();
  search.addEventListener("input", render);
  search.disabled = false;
  if (measure_startup) void recordStartup(games).catch(console.warn);
}

async function recordStartup(games: Game[]): Promise<void> {
  const visibleCovers = Array.from(library.querySelectorAll("img")).filter(image => {
    const bounds = image.getBoundingClientRect();
    return bounds.top < window.innerHeight && bounds.bottom > 0;
  });
  const decoded = await Promise.allSettled(visibleCovers.map(image => {
    image.loading = "eager";
    return image.decode();
  }));
  await new Promise<void>(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
  await invoke("library_ready", {
    entries: games.length,
    coveredEntries: games.filter(game => game.has_cover).length,
    visibleCovers: visibleCovers.length,
    decodedCovers: decoded.filter(result => result.status === "fulfilled").length,
  });
}

void loadLibrary().catch(error => { status.textContent = "无法读取游戏库 · " + String(error); });

export {};
