## Acceptance build

After every feature change, build the nsh app for manual acceptance (the nsh migration is in progress; `target/debug/game-launcher-desktop.exe` is the old Tauri shell and is not the acceptance artifact):

```sh
cd desktop-nsh
nsh package --target windows
```

Link `desktop-nsh/.nsh/out/游戏启动器/游戏启动器.exe` in the handoff. The nsh CLI is at `%LOCALAPPDATA%\nsh\bin\nsh.exe`; cargo comes from the repo-local toolchain (`CARGO_HOME=.local/cargo`, `RUSTUP_HOME=.local/rustup`, `PATH` including `.local/cargo/bin`). Run `npm run build` and `cargo build --locked --workspace` only when changing the old `desktop/` or `ui/` shell, until ticket 11 removes it.

## Agent skills

### Issue tracker

Specs and tickets live under `.scratch/`. See `docs/agents/issue-tracker.md` when reading, creating, or updating them.

### Triage labels

Use the default role names for ticket statuses. See `docs/agents/triage-labels.md` when triaging an issue.

### Domain docs

This repo uses a single-context layout. See `docs/agents/domain.md` before exploring the codebase.
