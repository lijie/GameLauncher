# desktop/ext/desktop-native

## Overview
Standalone Rust workspace (`Cargo.toml` / `Cargo.lock`) defining the `desktop-native` nshm crate (v0.5.3, edition 2024, `publish = false`). Runtime dependencies: `nsh-core 0.10.0`, `nsh-base 0.10.0` (`default-features = false`), `game-launcher` (`../../..`), `anyhow`, `base64`, `log`, `reqwest 0.13` (`default-features = false`, `features = ["native-tls"]`), `serde`, `serde_json`, `tempfile`, `url`, and `windows-sys`. Dev dependencies: `tokio` (`features = ["rt", "macros"]`).

## Subdirectories & Boundaries
- `src`: [./src/README.md](./src/README.md) - Native module implementation exposing `Desktop`, `Badge`, `Format`, `Counter`, cheat/agent/reference bridges, SteamGridDB cover lookups, rotating logs, DTOs, and the portable self-updater.
