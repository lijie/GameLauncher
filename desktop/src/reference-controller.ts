import { signal } from "nsh";
import { GlobalShortcut, Window } from "nsh/desktop";
import type { ReferenceApi } from "./reference-api";
import { nativeReferenceApi } from "./reference-api";
import { errorText } from "./launch";
import { defaultShortcut, keystrokeOf, shortcutLabel, type Layout, type Shortcut } from "./reference";

/** Registers the system-wide toggle key; nsh's `GlobalShortcut` in the app. */
export interface ShortcutRegistry {
  register(keystroke: string, onPress: () => void): Promise<boolean>;
  unregister(keystroke: string): void;
}

const nativeShortcuts: ShortcutRegistry = {
  register: (keystroke, onPress) => GlobalShortcut.register(keystroke, onPress),
  unregister: (keystroke) => GlobalShortcut.unregister(keystroke),
};

/** The look and toggle key before anything was saved: see-through, pinned, Ctrl+Alt+F1. */
const defaultLayout: Layout = {
  rect: null,
  opacity: 0.92,
  on_top: true,
  shortcut: defaultShortcut,
  game: null,
};

export interface ReferenceController {
  readonly api: ReferenceApi;
  /** Whether the reference window should be open. */
  open: () => boolean;
  /** Whether opening the window takes the keyboard focus (the launcher asked for it). */
  activate: () => boolean;
  layout: () => Layout;
  /** The game the window shows, or `null` for none picked yet. */
  game: () => number | null;
  /** Whether the game in front was Direct3D exclusive fullscreen when the toggle showed the window. */
  fullscreen: () => boolean;
  /** Why the saved toggle key is not active, shown until the player fixes it. */
  toggleKeyError: () => string | null;
  /** Loads the saved layout and registers the saved toggle key. */
  start(): Promise<void>;
  /** Follows a launched game without showing the window. */
  follow(game: number): Promise<void>;
  /** Shows the window for `game` (or the followed game), taking focus. */
  openFor(game?: number | null): Promise<void>;
  /** Hides the window. */
  hide(): void;
  /** The global toggle: hides an open window, else shows it without taking focus. */
  toggle(): Promise<void>;
  /** Remembers the game picked in the window itself. */
  choose(game: number | null): Promise<void>;
  /** Saves opacity, pin state and toggle key; rejects with a message for the player. */
  configure(opacity: number, onTop: boolean, shortcut: Shortcut | null): Promise<void>;
}

/** The reference window's shared state: both windows read the same signals. */
export function createReferenceController(
  api: ReferenceApi,
  shortcuts: ShortcutRegistry = nativeShortcuts,
  focusWindow: () => void = () => Window.get("reference")?.focus(),
): ReferenceController {
  const open = signal(false);
  const activate = signal(false);
  const layout = signal<Layout>({ ...defaultLayout });
  const game = signal<number | null>(null);
  const fullscreen = signal(false);
  const toggleKeyError = signal<string | null>(null);

  let started = false;
  /** A game or the settings changed before the saved state arrived: it must not overwrite them. */
  let interacted = false;
  /** The settings were saved before the saved state arrived: that save registered the key. */
  let configured = false;
  /** The toggle key registered with the system right now, if any. */
  let registered: Shortcut | null = null;

  async function register(next: Shortcut): Promise<void> {
    const ok = await shortcuts.register(keystrokeOf(next), () => {
      void toggle();
    });
    if (!ok) throw new Error(shortcutLabel(next) + " 已被其他程序占用，请换一个");
  }

  async function start(): Promise<void> {
    if (started) return;
    started = true;
    let loaded: Layout;
    try {
      loaded = await api.state();
    } catch {
      return;
    }
    // The launcher or the settings may have acted while the saved state was on its way.
    if (!interacted) {
      layout.set(loaded);
      game.set(loaded.game);
    }
    if (configured || !loaded.shortcut) return;
    try {
      await api.checkShortcut(loaded.shortcut);
      await register(loaded.shortcut);
      registered = loaded.shortcut;
      toggleKeyError.set(null);
    } catch (error) {
      toggleKeyError.set(errorText(error));
    }
  }

  async function follow(id: number): Promise<void> {
    interacted = true;
    const saved = await api.follow(id);
    layout.set(saved);
    game.set(saved.game);
  }

  async function choose(id: number | null): Promise<void> {
    interacted = true;
    const saved = await api.choose(id);
    layout.set(saved);
    game.set(saved.game);
  }

  async function toggle(): Promise<void> {
    if (open()) {
      hide();
      return;
    }
    let exclusive = false;
    try {
      exclusive = await api.fullscreen();
    } catch {
      // Treat a failed check as a windowed game: the window is still useful there.
    }
    fullscreen.set(exclusive);
    activate.set(false);
    open.set(true);
  }

  async function openFor(id?: number | null): Promise<void> {
    if (id !== undefined && id !== null) await follow(id);
    fullscreen.set(false);
    activate.set(true);
    if (open()) focusWindow();
    else open.set(true);
  }

  function hide(): void {
    open.set(false);
  }

  async function configure(
    opacity: number,
    onTop: boolean,
    shortcut: Shortcut | null,
  ): Promise<void> {
    interacted = true;
    configured = true;
    // Validate first so an unusable key is refused with the core's message.
    await api.checkShortcut(shortcut);
    const previous = registered;
    const changed = shortcut !== null && (previous === null || keystrokeOf(previous) !== keystrokeOf(shortcut));
    if (changed) await register(shortcut);
    let saved: Layout;
    try {
      saved = await api.configure(opacity, onTop, shortcut);
    } catch (error) {
      // The layout was not saved: keep the previous key working.
      if (changed && shortcut) shortcuts.unregister(keystrokeOf(shortcut));
      throw error;
    }
    if (previous && (shortcut === null || changed)) shortcuts.unregister(keystrokeOf(previous));
    registered = shortcut;
    layout.set(saved);
    toggleKeyError.set(null);
  }

  return {
    api,
    open,
    activate,
    layout,
    game,
    fullscreen,
    toggleKeyError,
    start,
    follow,
    openFor,
    hide,
    toggle,
    choose,
    configure,
  };
}

let shared: ReferenceController | null = null;

/** The app's one reference controller, wired to the native core and nsh's global shortcuts. */
export function nativeReference(): ReferenceController {
  return (shared ??= createReferenceController(nativeReferenceApi()));
}
