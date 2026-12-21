## Acceptance build

After every feature change, build the nsh app together with the CLI and updater binaries for manual acceptance:

```sh
powershell -File scripts/build_acceptance.ps1
```

Running `nsh package --target windows` alone does not copy `game-launcher.exe` or `game-launcher-updater.exe` next to the shell executable, so launching a game from that directory will fail with a missing session worker error. Link `desktop/.nsh/out/game-launcher-nsh/game-launcher-nsh.exe` in the handoff. The nsh CLI is at `%LOCALAPPDATA%\nsh\bin\nsh.exe`; cargo comes from the repo-local toolchain (`CARGO_HOME=.local/cargo`, `RUSTUP_HOME=.local/rustup`, `PATH` including `.local/cargo/bin`). Run `cargo test --locked --workspace` and `nsh test desktop` for the automated checks.

## Agent skills

### Issue tracker

Specs and tickets live under `.scratch/`. See `docs/agents/issue-tracker.md` when reading, creating, or updating them.

### Triage labels

Use the default role names for ticket statuses. See `docs/agents/triage-labels.md` when triaging an issue.

### Domain docs

This repo uses a single-context layout. See `docs/agents/domain.md` before exploring the codebase.

### 语言约束

* 优先使用中文回复我
* 常用名词, 关键词或者习惯表达可以保留英文
