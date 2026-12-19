# desktop/ext

## Overview
Native Rust extensions linked into the `nsh` desktop app via `nsh.json` `"dependencies"`. Contains one `nshm` crate per subdirectory.

## Subdirectories & Boundaries
- `desktop-native`: [./desktop-native/README.md](./desktop-native/README.md) - Standalone Rust crate providing the `desktop-native` native module backed by `game-launcher` and Windows APIs.
