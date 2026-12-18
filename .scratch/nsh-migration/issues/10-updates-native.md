# 10 自更新命令层迁入 nshm

Status: resolved
Type: implementation
Blocked by: 01, 08

[需求规格](../spec.md) · 决策 4

## 范围

复用现有 `game_launcher::update` 与 `game-launcher-updater.exe`（不改签名/校验/回滚协议），把 `desktop/src/updates.rs` 的 5 个命令（`update_start`、`check_update`、`update_progress`、`install_update`、`release_page`）迁到 nshm，并把 `--update-trial` 启动路径接入新壳。

## 验收

- [x] 检查更新、下载、安装、重启可用，trial/commit 回滚逻辑与现版本一致（硬约束 5）。
- [x] 便携 ZIP 布局中的文件清单 `FILES` 更新为新壳产物。
- [x] 从上一版本升级到新壳的路径有测试或手工验证记录。

## Answer

- nshm 命令层：新增 `ext/desktop-native/src/updates.rs`，迁移 `desktop/src/updates.rs` 的 5 个命令并在 `Desktop` 导出 `updateStart`/`checkUpdate`/`updateProgress`/`installUpdate`/`releasePage`（DTO `UpdateStart`）。行为与旧命令一致：仅 HTTPS、6 s 连接 / 120 s 总超时、`latest.json` 16 KB 与 ZIP 128 MB 限制、下载进度 0–99、`update-blocked` 版本暂停、EXE 旁 `.launcher-update-*` 暂存目录与 `UPDATER` 复制 `worker.exe`、`ready`/`commit` 握手（50 ms × 300 次，超时报「更新未确认」）、`--update-failed`、`launcher.lock` 共享/排他锁（`installUpdate` 忙时返回 `false` 并恢复共享锁）、worker 启动后 3 s 清理暂存目录与 `previous`（含 `nsh/` 子目录）。`Desktop::new` 在窗口创建前打开 `Updates`（`App.tsx` 启动即创建原生 `Desktop`），校验失败或已有实例时写日志并退出，更新器可立即看到启动失败并回滚。`installUpdate` 启动 worker 后调用 nsh `desktop::quit()` 退出。
- 新壳启动路径：`updates.start()` 经 `updateStart` 取版本、启用状态与上次结果；`--update-trial` 仅在启用更新的构建（编译时带公钥）生效，普通本地/调试构建保持 `enabled=false`。
- 便携 ZIP 布局：`src/update.rs` 新增 `LAUNCHER`/`CLI`/`UPDATER` 常量，`FILES` 改为 17 项新壳产物：`game-launcher-nsh.exe`、`game-launcher.exe`、`game-launcher-updater.exe`、`nsh/app.json`、`nsh/bundle.nshc`、`dxcompiler.dll` 及三份许可、`README.txt` 与 7 份提示词（`docs/prompts` 全部，含 `import-local-games.md`）。`src/bin/game-launcher-updater.rs` 的 `unpack`、`replace` 备份与 `replace_file` 支持 `nsh/` 等子目录并自动建目录；签名、校验与 trial/commit 回滚协议未改。`tests/cheats_prompts.rs` 去掉旧“3 个可执行文件”数量假设，保留提示词覆盖断言；新布局全集断言在 `update::tests::portable_layout_matches_the_new_shell_artifacts`。
- TS 包装：`src/updates-api.ts` 直接映射 `Desktop` 的更新方法，移除更新命令缺失时的禁用回退；`UpdatesClient` 与生成的声明对齐（`updateStart(): Promise<UpdateStart>`、`installUpdate(): boolean` 等）。
- 升级路径：0.4.0 Tauri 旧壳的更新器按其内置的旧 11 项 `FILES` 校验压缩包（`archive.len() == FILES.len()`），会拒绝含 `nsh/` 的新布局并保留原版本，因此旧壳到新壳为一次性手动完整解压；数据目录 `%LOCALAPPDATA%\GameLauncherPrototype`（或 `GAME_LAUNCHER_DATA_DIR`）不变。已在 `docs/portable-updates.md`、`docs/portable-release.txt` 记录；升级到新壳后的后续版本由新 `FILES` 自动更新（`nsh` 子目录可备份、替换、回滚与清理）。
- 验证：`cargo test --locked --workspace` 通过（新增 `update` 布局全集断言与 updater `unpack` 嵌套目录 / 布局拒绝 / `replace_file` 嵌套目标 3 个用例）；`desktop-nsh/ext/desktop-native` `cargo test` 35 passed（新增 10 个状态机用例：启动结果、锁冲突、有效 trial 握手、无效 trial 各条件、提交后清理、进度初值、安装前置条件、未启用构建拒绝检查）；`nsh check` 通过；`nsh test` 193 passed；`nsh package --target windows` 成功。
- 手工验证记录（trial/commit 实际进程）：以一次性测试公钥设置 `LAUNCHER_UPDATE_PUBLIC_KEY` 后执行 `nsh package --target windows --out target/verify/out`，准备隔离数据目录（`data/.launcher-update-verify/snapshot.sqlite3`）与暂存目录（`testing`、`previous/`），运行 `game-launcher-nsh.exe --update-trial <stage>`（`GAME_LAUNCHER_DATA_DIR` 指向隔离目录）：新壳写入 `ready`；写入 `commit` 后取得 `data/launcher.lock`，约 3 秒后暂存目录被清理，日志记录 `version=0.4.0` 启动。
- 已知/后续：线上 GitHub `latest.json` 下载、签名校验与 worker 安装需发布版公钥构建与已发布的新版本，未在本地联网联调（由票据 12 最终验收）；`scripts/build_release.ps1` 与 `scripts/test_update.ps1` 仍按旧 Tauri 布局构建/测试，由票据 11 替换为新 nsh 产物与发布 ZIP。
