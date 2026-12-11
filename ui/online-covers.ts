interface GameMatch {
  id: number;
  name: string;
  release_date: number | null;
}

interface Grid {
  id: number;
  url: string;
  thumb: string;
}

interface Gallery {
  game: GameMatch;
  grids: Grid[];
}

interface Lookup {
  query: string;
  matches: GameMatch[];
  gallery?: Gallery;
}

type Selection = { kind: "original" } | { kind: "clear" } | { kind: "local"; path: string }
  | { kind: "online"; grid: Grid; automatic: boolean };

type Configuration = "checking" | "ready" | "missing" | "invalid";
type Mode = "add" | "edit" | "reuse";

function normalizedTitle(title: string): string {
  return title.normalize("NFC").trim().replace(/\s+/g, " ").toLowerCase();
}

function exactMatch(lookup: Lookup): GameMatch | undefined {
  const query = normalizedTitle(lookup.query);
  const exact = lookup.matches.filter(game => normalizedTitle(game.name) === query);
  return exact.length === 1 ? exact[0] : undefined;
}

function gameLabel(game: GameMatch): string {
  if (!game.release_date || game.release_date < 0) return game.name;
  const year = new Date(game.release_date * 1000).getUTCFullYear();
  return Number.isFinite(year) ? `${game.name}（${year}）` : game.name;
}

function setNotice(element: HTMLElement, text: string): void {
  element.textContent = text;
  element.hidden = !text;
}

export function mountOnlineCovers(
  formDialog: HTMLDialogElement,
  titleInput: HTMLInputElement,
  onSelectionChange: () => void,
) {
  const { invoke } = window.__TAURI__.core;
  const coverPath = document.querySelector<HTMLInputElement>("#game-cover")!;
  const preview = document.querySelector<HTMLImageElement>("#game-cover-preview")!;
  const findCover = document.querySelector<HTMLButtonElement>("#find-online-cover")!;
  const findCoverLabel = document.querySelector("#find-online-cover-label")!;
  const removeCover = document.querySelector<HTMLButtonElement>("#remove-cover")!;
  const formStatus = document.querySelector<HTMLParagraphElement>("#online-cover-status")!;
  const picker = document.querySelector<HTMLDialogElement>("#cover-picker")!;
  const queryInput = document.querySelector<HTMLInputElement>("#cover-query")!;
  const pickerStatus = document.querySelector<HTMLParagraphElement>("#cover-picker-status")!;
  const matches = document.querySelector<HTMLDivElement>("#cover-matches")!;
  const gallery = document.querySelector<HTMLDivElement>("#cover-gallery")!;
  const changeGame = document.querySelector<HTMLButtonElement>("#cover-change-game")!;
  const configureFromPicker = document.querySelector<HTMLButtonElement>("#cover-picker-configure")!;
  const settings = document.querySelector<HTMLDialogElement>("#cover-settings")!;
  const keyInput = document.querySelector<HTMLInputElement>("#cover-key")!;
  const keyFields = document.querySelector<HTMLFieldSetElement>("#cover-key-fields")!;
  const keyError = document.querySelector<HTMLParagraphElement>("#cover-key-error")!;
  const clearKey = document.querySelector<HTMLButtonElement>("#cover-key-clear")!;

  let mode: Mode = "reuse";
  let selection: Selection = { kind: "original" };
  let originalCover: string | undefined;
  let configuration: Configuration = "checking";
  let formVersion = 0;
  let autoRequest = 0;
  let pickerRequest = 0;
  let autoQuery: string | undefined;
  let lookup: Lookup | undefined;

  function updateSelection(): void {
    const online = selection.kind === "online" ? selection : undefined;
    const source = online?.grid.thumb ?? (selection.kind === "original" ? originalCover : undefined);
    preview.hidden = !source;
    if (source) {
      if (preview.getAttribute("src") !== source) preview.src = source;
    } else {
      preview.removeAttribute("src");
    }
    coverPath.value = selection.kind === "local" ? selection.path : "";
    coverPath.placeholder = online
      ? online.automatic ? "推荐封面" : "已选择在线封面"
      : source ? "已设置封面" : "未设置封面";
    removeCover.hidden = mode === "reuse" || (!source && !coverPath.value);
    findCover.hidden = mode === "reuse";
    findCover.disabled = configuration === "checking";
    findCoverLabel.textContent = configuration === "missing" || configuration === "invalid"
      ? "配置在线封面" : online ? "更多封面" : "在线找封面";
  }

  function choose(next: Selection): void {
    autoRequest++;
    selection = next;
    setNotice(formStatus, "");
    updateSelection();
    onSelectionChange();
  }

  function handleLookupError(error: unknown, notice: HTMLElement): void {
    if (error && typeof error === "object" && "message" in error && typeof error.message === "string") {
      if ("kind" in error && error.kind === "configuration") {
        configuration = "invalid";
        configureFromPicker.hidden = false;
        updateSelection();
      }
      setNotice(notice, error.message);
    } else {
      setNotice(notice, typeof error === "string" ? error : "无法查找在线封面，请重试");
    }
  }

  async function findGames(query: string): Promise<Lookup> {
    const matches = await invoke<GameMatch[]>("search_cover_games", { title: query });
    return { query, matches };
  }

  async function findGrids(game: GameMatch): Promise<Gallery> {
    const grids = await invoke<Grid[]>("cover_grids", { gameId: game.id });
    return { game, grids };
  }

  async function autoSearch(): Promise<void> {
    const query = titleInput.value.trim();
    if (!formDialog.open || mode !== "add" || configuration !== "ready" || !query || query === autoQuery
        || selection.kind !== "original" || picker.open) return;
    autoQuery = query;
    const request = ++autoRequest;
    const current = () => formDialog.open && request === autoRequest;
    setNotice(formStatus, "正在查找封面…");
    try {
      const found = await findGames(query);
      if (!current()) return;
      lookup = found;
      const game = exactMatch(found);
      if (!game) {
        setNotice(formStatus, found.matches.length ? "打开在线查找，确认是哪一款游戏。" : "未找到匹配游戏，可换个搜索词试试。");
        return;
      }
      const art = await findGrids(game);
      if (!current()) return;
      found.gallery = art;
      if (art.grids.length) choose({ kind: "online", grid: art.grids[0], automatic: true });
      else setNotice(formStatus, "未找到可用的竖版封面。");
    } catch (error) {
      if (current()) handleLookupError(error, formStatus);
    }
  }

  function renderMatches(found: Lookup): void {
    gallery.hidden = true;
    changeGame.hidden = true;
    matches.replaceChildren();
    matches.hidden = !found.matches.length;
    setNotice(pickerStatus, found.matches.length ? "请选择匹配的游戏。" : "未找到匹配游戏，试试另一个名字。");
    for (const game of found.matches) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "action";
      button.textContent = gameLabel(game);
      button.addEventListener("click", () => { void showGameGrids(found, game); });
      matches.append(button);
    }
  }

  function renderGallery(art: Gallery): void {
    matches.hidden = true;
    changeGame.hidden = false;
    gallery.replaceChildren();
    gallery.hidden = !art.grids.length;
    const title = gameLabel(art.game);
    setNotice(pickerStatus, art.grids.length ? title : `${title}暂无可用的竖版封面。`);
    for (const [index, grid] of art.grids.entries()) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "action cover-choice";
      button.setAttribute("aria-label", `选择封面 ${index + 1}`);
      button.setAttribute("aria-pressed", String(selection.kind === "online" && selection.grid.id === grid.id));
      const image = document.createElement("img");
      image.alt = "";
      image.referrerPolicy = "no-referrer";
      image.src = grid.thumb;
      image.addEventListener("error", () => { image.replaceWith(`封面 ${index + 1} 预览不可用`); });
      button.append(image);
      button.addEventListener("click", () => {
        choose({ kind: "online", grid, automatic: false });
        picker.close();
        findCover.focus();
      });
      gallery.append(button);
    }
  }

  async function showGameGrids(found: Lookup, game: GameMatch): Promise<void> {
    const request = ++pickerRequest;
    if (found.gallery?.game.id === game.id) {
      renderGallery(found.gallery);
      return;
    }
    gallery.hidden = true;
    matches.hidden = true;
    changeGame.hidden = false;
    setNotice(pickerStatus, "正在查找封面…");
    try {
      const art = await findGrids(game);
      if (!picker.open || request !== pickerRequest) return;
      found.gallery = art;
      renderGallery(art);
    } catch (error) {
      if (picker.open && request === pickerRequest) handleLookupError(error, pickerStatus);
    }
  }

  async function searchPicker(): Promise<void> {
    const term = queryInput.value.trim();
    const request = ++pickerRequest;
    gallery.hidden = true;
    changeGame.hidden = true;
    matches.hidden = true;
    configureFromPicker.hidden = true;
    lookup = undefined;
    if (!term) {
      setNotice(pickerStatus, "请输入要查找的游戏名。");
      return;
    }
    setNotice(pickerStatus, "正在查找游戏…");
    try {
      const found = await findGames(term);
      if (!picker.open || request !== pickerRequest) return;
      lookup = found;
      const game = exactMatch(found);
      if (game) await showGameGrids(found, game);
      else renderMatches(found);
    } catch (error) {
      if (picker.open && request === pickerRequest) handleLookupError(error, pickerStatus);
    }
  }

  async function readConfiguration(prefilled: string): Promise<void> {
    const version = formVersion;
    try {
      const configured = await invoke<boolean>("cover_configured");
      if (version !== formVersion) return;
      configuration = configured ? "ready" : "missing";
      updateSelection();
      if (document.activeElement !== titleInput || titleInput.value.trim() === prefilled) void autoSearch();
    } catch {
      if (version !== formVersion) return;
      configuration = "invalid";
      updateSelection();
      setNotice(formStatus, "无法读取本机 API Key。");
    }
  }

  function openSettings(): void {
    keyInput.value = "";
    keyInput.placeholder = configuration === "ready" || configuration === "invalid" ? "输入新的 API Key" : "";
    clearKey.hidden = configuration !== "ready" && configuration !== "invalid";
    setNotice(keyError, "");
    settings.showModal();
    keyInput.focus();
    void invoke<boolean>("cover_configured").then(configured => {
      if (!settings.open) return;
      clearKey.hidden = !configured;
      keyInput.placeholder = configured ? "输入新的 API Key" : "";
    }).catch(() => { if (settings.open) setNotice(keyError, "无法读取本机 API Key。"); });
  }

  async function saveKey(key: string | null): Promise<void> {
    keyFields.disabled = true;
    setNotice(keyError, "");
    try {
      await invoke("configure_cover_key", { key });
      formVersion++;
      autoRequest++;
      autoQuery = undefined;
      lookup = undefined;
      configuration = key ? "ready" : "missing";
      setNotice(formStatus, "");
      updateSelection();
      settings.close();
      if (picker.open && key) void searchPicker();
      else if (picker.open) picker.close();
      else void autoSearch();
    } catch (error) {
      setNotice(keyError, String(error));
    } finally {
      keyFields.disabled = false;
    }
  }

  titleInput.addEventListener("input", () => {
    if (mode === "reuse" || titleInput.value.trim() === autoQuery) return;
    lookup = undefined;
    autoQuery = undefined;
    autoRequest++;
    if (selection.kind === "online" && selection.automatic) choose({ kind: "original" });
    else setNotice(formStatus, "");
  });
  titleInput.addEventListener("blur", () => { void autoSearch(); });
  preview.addEventListener("error", () => { preview.hidden = true; });
  preview.referrerPolicy = "no-referrer";
  removeCover.addEventListener("click", () => {
    choose({ kind: "clear" });
    document.querySelector<HTMLButtonElement>("#browse-cover")!.focus();
  });
  findCover.addEventListener("click", () => {
    if (configuration !== "ready") {
      openSettings();
      return;
    }
    autoRequest++;
    pickerRequest++;
    setNotice(formStatus, "");
    queryInput.value = lookup?.query ?? titleInput.value.trim();
    configureFromPicker.hidden = true;
    picker.showModal();
    if (lookup?.gallery) renderGallery(lookup.gallery);
    else if (lookup?.matches.length && !exactMatch(lookup)) renderMatches(lookup);
    else void searchPicker();
  });
  changeGame.addEventListener("click", () => {
    pickerRequest++;
    if (lookup) renderMatches(lookup);
  });
  document.querySelector("#cover-search-form")!.addEventListener("submit", event => {
    event.preventDefault();
    void searchPicker();
  });
  document.querySelector("#online-cover-settings")!.addEventListener("click", openSettings);
  configureFromPicker.addEventListener("click", openSettings);
  document.querySelector("#cover-settings-cancel")!.addEventListener("click", () => settings.close());
  settings.addEventListener("cancel", event => { if (keyFields.disabled) event.preventDefault(); });
  settings.addEventListener("close", () => { if (!settings.open) keyInput.value = ""; });
  document.querySelector("#cover-key-page")!.addEventListener("click", async () => {
    try { await invoke("open_cover_key_page"); }
    catch (error) { setNotice(keyError, String(error)); }
  });
  clearKey.addEventListener("click", () => { void saveKey(null); });
  document.querySelector("#cover-key-form")!.addEventListener("submit", event => {
    event.preventDefault();
    if (!keyFields.disabled) void saveKey(keyInput.value);
  });

  return {
    reset(nextMode: Mode): void {
      formVersion++;
      autoRequest++;
      pickerRequest++;
      mode = nextMode;
      originalCover = undefined;
      autoQuery = undefined;
      lookup = undefined;
      configuration = "checking";
      choose({ kind: "original" });
      if (mode !== "reuse") void readConfiguration(titleInput.value.trim());
    },
    setOriginal(url: string): void {
      originalCover = url;
      updateSelection();
    },
    setLocal(path: string): void { choose({ kind: "local", path }); },
    keepOriginal(): void { choose({ kind: "original" }); },
    get hasOriginal(): boolean { return Boolean(originalCover); },
    get selection() { return selection; },
  };
}
