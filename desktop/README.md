# 游戏启动器 desktop

The nsh desktop app for the Windows launcher. `App.tsx` is the entry and the TSX UI lives under `src/`.
The Rust side is `ext/desktop-native`, an [nshm](https://nsh.dev/docs/nshm) crate listed in `nsh.json`
`"dependencies"` by path; its `#[native_module("desktop-native")]` exposes the `game-launcher` core and the
desktop commands, including the self-update layer, to TSX.

```text
App.tsx              the entry
src/                 the app's TSX modules
└── skins/           built-in skin registry, three-tier contract, motion controller, and skins
ext/                 the app's Rust: one nshm crate per directory
└── desktop-native/
    ├── Cargo.toml
    └── src/lib.rs
nsh.json             "dependencies": { "desktop-native": { "path": "ext/desktop-native" } }
```

```sh
nsh run                      # this machine's backend; --target windows, macos, linux, ...
nsh check                    # type checks App.tsx and runs cargo check on the Rust crates
nsh test                     # App.test.tsx and the other TSX tests, headless (cargo test in ext/<crate> for the Rust)
nsh package --target windows # portable directory and ZIP in .nsh/out
```

`nsh package --target windows` writes only the runner, `nsh/` (`app.json`, `bundle.nshc`, assets), `dxcompiler.dll` and its licenses
to `.nsh/out/game-launcher-nsh/` (alongside `.iss` and `.zip`). It omits `game-launcher.exe` and `game-launcher-updater.exe`,
so use `powershell -File ../scripts/build_acceptance.ps1` for manual acceptance builds that can launch games and track sessions.
The portable release ZIP (`target/packages/GameLauncher-<version>-windows-x64.zip`)
is assembled by `../scripts/build_release.ps1`, which packages `target/nsh-package/game-launcher-nsh/` together with the CLI, the updater,
`README.txt` (`docs/portable-release.txt`, setup/upgrade/usage instructions) and the Agent prompt templates (placed at archive root).

`nsh` describes the crate's exports with a small program of the crate and builds the app's hosts with it linked in.
TSX edits are hot updates; Rust edits rebuild and restart the app. The first build writes the crate's TypeScript
declarations into `.nsh/types/desktop-native.d.ts`, doc comments included.

Keep the `nsh-*` crate dependencies in `ext/desktop-native/Cargo.toml` at the version of the `nsh` CLI you run;
`../scripts/update_nsh.ps1` upgrades the CLI and realigns them.

## Overview
Root package of the `nsh` desktop application (`game-launcher-nsh`, `com.game-launcher.prototype`, v0.6.0). Bootstraps the native Rust core before mounting the main window shell, the floating reference overlay window, and the standalone guide window, and defines the Material 3 light/dark theme tokens, built-in skin contract, and TypeScript configuration.

## Interface
- `App.tsx` — Root entry module (no exports); initializes `nativeDesktop()`, binds `bindThemeLogger(nativeLogsApi().uiLog)`, fires `restoreTheme()`, `restoreMotionPreference()`, `nativeReference().start()`, and `nativeUpdates().start()`, creates `guideApi` / `guideGameId` / `guideRevision` / `openGuide`, then synchronously mounts `<MainWindow><Shell ... /></MainWindow>` alongside `<ReferenceScene ... />` and `<GuideScene ... />` `[App.tsx:mount]`, `[App.tsx:nativeDesktop]`, `[App.tsx:bindThemeLogger]`, `[App.tsx:reference]`, `[App.tsx:updates]`, `[App.tsx:guideApi]`
- `nsh.json` — App manifest (`name: "game-launcher-nsh"`, `id: "com.game-launcher.prototype"`, `version: "0.6.0"`, `build: 1`), `theme.cssVars` (radius `"1rem"`, 39 explicit light/dark CSS variables each; 52 string color keys total in `.nsh/types/nsh/tokens.d.ts` once framework keys are filled), and local path dependency `"desktop-native": { "path": "ext/desktop-native" }` `[nsh.json:name]`, `[nsh.json:cssVars]`, `[nsh.json:desktop-native]`
- `tsconfig.json` — Extends `./.nsh/tsconfig.json` and includes `**/*.ts` and `**/*.tsx` `[tsconfig.json:extends]`, `[tsconfig.json:include]`
- Subdirectories:
  - `src`: [./src/README.md](./src/README.md) — `nsh` TSX views, controllers, built-in skin registry/contract (`src/skins/`), state helpers, and lazy `desktop-native` API wrappers.
  - `ext`: [./ext/README.md](./ext/README.md) — Native Rust `nshm` extensions (`desktop-native`).

## Invariants
- `nativeDesktop()` must run before `mount()` creates the window so the launcher lock and updater trial check execute before UI creation `[App.tsx:nativeDesktop]`.
- `mount()` remains synchronous; `restoreTheme()`, `restoreMotionPreference()`, `reference.start()`, and `updates.start()` run asynchronously so skin initialization or shader errors never block `--update-trial` readiness `[App.tsx:mount]`.
- Closing `MainWindow` (`!event.open`) unconditionally calls `Application.quit()`; neither `ReferenceScene` nor `GuideScene` keeps the app alive on its own `[App.tsx:onOpenChange]`.
- Single module-scoped `reference`, `updates`, and `guideApi` instances are created once at startup and shared between `Shell`, `ReferenceScene`, and `GuideScene` `[App.tsx:reference]`, `[App.tsx:guideApi]`.
- Light and dark `theme.cssVars` maps define identical 39-key sets (19 semantic tokens and 20 `md-sys-color-*` tokens); built-in skins compile full symmetric 52-key opaque base maps (`alpha = 1`) via `src/skins/theme-compiler.ts` `[nsh.json:cssVars]`.
- Global Tier 1 opaque base tokens (shared by `ReferenceScene`, `GuideScene`, and modal dialogs) are separated from the main window's `SurfaceContext` (`"glass"` blur layer while shader mode is active vs `"solid"` fallback when shaders are unavailable or fail); secondary windows never mount a second animated backdrop `<Shader>`.
- Animated skin backdrops pause automatically from `Window.get("main")?.state()` (unfocused, minimized, or hidden), `reduceMotion()`, or manual pause with zero Rust changes; transient window pauses never overwrite the user's manual preference.
- Appearance selection (`"game-launcher-theme"`) and manual motion pause (`"game-launcher-skin-motion-paused"`) are stored strictly device-locally in `nsh` `Storage` and are never synced.

## Side Effects
- Synchronously calls `nativeDesktop()` at module load to initialize the native core and launcher lock, then connects `bindThemeLogger(nativeLogsApi().uiLog)` `[App.tsx:nativeDesktop]`, `[App.tsx:bindThemeLogger]`.
- Fires unawaited `restoreTheme()`, `restoreMotionPreference()`, `reference.start()` (registers global toggle hotkey), and `updates.start()` (checks updates when enabled, storage `"automatic-updates"` is readable and not `"off"`, and `result` is neither `"updated"` nor `"failed"`) at module load `[App.tsx:restoreTheme]`, `[App.tsx:restoreMotionPreference]`, `[App.tsx:reference.start]`, `[App.tsx:updates.start]`.
- Mounts the desktop UI (`MainWindow`, `ReferenceScene`, `GuideScene`) via `mount()` and terminates the app via `Application.quit()` when `MainWindow` closes `[App.tsx:mount]`, `[App.tsx:Application.quit]`.

## Verification
- Run: `nsh test desktop`
