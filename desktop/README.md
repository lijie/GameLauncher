# 游戏启动器 desktop

The nsh desktop app for the Windows launcher. `App.tsx` is the entry and the TSX UI lives under `src/`.
The Rust side is `ext/desktop-native`, an [nshm](https://nsh.dev/docs/nshm) crate listed in `nsh.json`
`"dependencies"` by path; its `#[native_module("desktop-native")]` exposes the `game-launcher` core and the
desktop commands, including the self-update layer, to TSX.

```text
App.tsx              the entry
src/                 the app's TSX modules
ext/                 the app's Rust: one nshm crate per directory
└── desktop-native/
    ├── Cargo.toml
    └── src/lib.rs
nsh.json             "dependencies": { "desktop-native": { "path": "ext/desktop-native" } }
```

```sh
nsh run                      # this machine's backend; --target windows, macos, linux, ...
nsh check                    # type checks App.tsx against the declarations generated from the crate
nsh test                     # App.test.tsx and the other TSX tests, headless (cargo test in ext/<crate> for the Rust)
nsh package --target windows # portable directory and ZIP in .nsh/out
```

`nsh package --target windows` writes the runner, the bundle, `dxcompiler.dll` and its licenses to
`.nsh/out/game-launcher-nsh/`. The portable release ZIP is assembled by `../scripts/build_release.ps1`, which adds the
CLI, the updater, the release notes and the Agent prompt templates beside those files.

`nsh` describes the crate's exports with a small program of the crate and builds the app's hosts with it linked in.
TSX edits are hot updates; Rust edits rebuild and restart the app. The first build writes the crate's TypeScript
declarations into `.nsh/types/desktop-native.d.ts`, doc comments included.

Keep the `nsh-*` crate dependencies in `ext/desktop-native/Cargo.toml` at the version of the `nsh` CLI you run;
`scripts/update_nsh.ps1` upgrades the CLI and realigns them.
