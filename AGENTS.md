## Debug acceptance build

After every feature change, run `npm run build` and then `cargo build --locked --workspace` from the repository root. Verify that the Debug launcher was rebuilt and link `target/debug/game-launcher-desktop.exe` in the handoff for manual acceptance testing.

## Agent skills

### Issue tracker

Specs and tickets live under `.scratch/`. See `docs/agents/issue-tracker.md` when reading, creating, or updating them.

### Triage labels

Use the default role names for ticket statuses. See `docs/agents/triage-labels.md` when triaging an issue.

### Domain docs

This repo uses a single-context layout. See `docs/agents/domain.md` before exploring the codebase.
