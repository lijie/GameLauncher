# 11 发布脚本与旧壳清理

Status: resolved
Type: implementation
Blocked by: 03, 04, 05, 06, 07, 08, 09, 10

[需求规格](../spec.md) · 决策 6、7

## 范围

- 版本同步脚本覆盖 `desktop-nsh/nsh.json`（及 nshm crate 版本）。
- 发布脚本构建 nsh 产物（`nsh package`/发布 ZIP）并替换旧 Tauri 构建步骤。
- 删除 `desktop/`、`ui/`、`package.json`/`node_modules` 相关前端依赖及 Tauri 配置；`desktop-nsh/` 改名为 `desktop/`。
- 清理 `Cargo.toml` workspace 成员、`CLAUDE.md` 中的构建说明。

## 验收

- [x] `scripts/publish.ps1` 能构建并产出新的便携 ZIP 与签名。
- [x] 仓库中不再有 Tauri/React 残留依赖，构建测试全部通过。
- [x] 新目录名为 `desktop/`。

## Answer

- 目录：`desktop-nsh/` 改名为 `desktop/`（nsh app 入口 `App.tsx`、`src/`、`ext/desktop-native/`）；旧 Tauri 壳 `desktop/Cargo.toml`、`build.rs`、`desktop/src/*.rs`、`tauri.conf.json`、`icons/` 与 `ui/`、`package.json`、`package-lock.json`、`tsconfig.json`、`vite.config.mjs` 全部删除；根 `Cargo.toml` 去掉 workspace 成员 `desktop`（根仍是单个 `game-launcher` crate，含 CLI/updater/fake 二进制）；`.gitignore` 去掉 `node_modules`、`ui/dist`、`desktop/gen`；`.github/workflows/release.yml` 改装 nsh 并运行 `nsh test desktop`；`README.md`、`AGENTS.md`、`CLAUDE.md`、`docs/portable-updates.md`、`desktop/README.md` 的构建说明改为 nsh。
- 脚本：`scripts/sync_version.ps1` 同步根 `Cargo.toml`/`Cargo.lock` 与 `desktop/nsh.json`、`desktop/nsh.lock`、`desktop/ext/desktop-native/Cargo.toml`/`Cargo.lock`；`scripts/publish.ps1` 的版本提交列表改为这六个文件；`scripts/publish_common.ps1` 新增 `Find-Nsh`/`Resolve-Nsh`（`NSH_INSTALL_DIR`、`%LOCALAPPDATA%\nsh\bin` 回退），`Initialize-Toolchain` 改为检查 `nsh.exe`；`scripts/build_release.ps1` 改为 `cargo build --release --bin game-launcher --bin game-launcher-updater` + `nsh package --target windows`，打包 17 个文件（`game-launcher-nsh.exe`、`game-launcher.exe`、`game-launcher-updater.exe`、`nsh/app.json`、`nsh/bundle.nshc`、`dxcompiler.dll` 及三份许可、`README.txt`、7 份提示词）并校验 `nsh.json`、`nsh.lock`、`desktop/ext/desktop-native/Cargo.toml` 版本与根一致；`scripts/test_update.ps1` 改为在临时副本构建 0.1.0/0.2.0 两个 nsh 便携包并驱动更新器做篡改、回滚与完整升级；`scripts/update_nsh.ps1` 指向 `desktop/` 并恢复工具链环境变量。
- 删除旧 Tauri 专用验证脚本 `scripts/validate-windows.ps1`、`scripts/validate-reference.mjs`、`scripts/validate-window-drag.mjs`（它们驱动旧 exe/webview），以及引用已删除 `ui/*.ts` 的旧 Node 测试 `tests/agent-run.mjs`、`tests/cheat-import.mjs`、`tests/cheat-library.mjs`、`tests/cheat-migration.mjs`、`tests/cheat-prompts.mjs`、`tests/reference.mjs`（已由 `desktop/src/*.test.ts` 取代）；`README.md` 删除对应「Windows 原型验收」一节。
- 验证：`cargo test --locked --workspace` 通过；`nsh test desktop` 193 通过（`nsh test` 同时运行 `desktop-native` 的 35 个 Rust 测试）；`desktop/ext/desktop-native` 内 `cargo test --locked` 35 通过；`pwsh -File scripts/test_publish.ps1` 通过（含版本同步与 nsh 查找新用例）；`pwsh -File scripts/test_update.ps1` 通过（`tamper verified`、`rollback verified`、`Upgrade verified`，0.1.0 → 0.2.0 便携包 17 文件与 `src/update.rs` `FILES` 一致）；仓库内已无 Tauri/React/Vite 依赖（仅注释与迁移文档提及）。
- 审查修正：`build_release.ps1` 补齐 `nsh.lock` 与 nshm crate 版本校验；`test_update.ps1` 的 `ready` 检查改为在 worker 运行期间轮询，避免暂存目录被清理后的竞态；`update_nsh.ps1` 恢复 `Initialize-Toolchain` 修改的 `PATH`/`CARGO_HOME`/`RUSTUP_HOME`。
- 已知：`scripts/publish.ps1` 的实际 GitHub 发布仍需维护者密钥（mock 测试覆盖流程）；旧壳 0.4.0 到新壳为手动解压一次（见 `docs/portable-updates.md`）。
