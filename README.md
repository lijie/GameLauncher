# 游戏启动器（GameLauncher）

面向 Windows 11 x64 的个人游戏管理与启动器。桌面端基于 **nsh** 渲染到原生视图，底层由 **Rust** 核心与本机 SQLite 驱动——默认完全离线可用、无需账号登录；使用两台电脑时，可通过 **Google Drive 桌面端** 零服务器同步游戏库、存档版本、金手指资源与攻略进度。

[安装、构建与 CLI 指南](docs/install-guide.md) · [跨设备同步](docs/library-sync.md) · [批量导入本地游戏](docs/local-game-import.md) · [便携版自动更新](docs/portable-updates.md) · [术语表](GLOSSARY.md)

---

## 核心功能

以下截图来自实际桌面端应用，以游戏库中的 **`FINAL FANTASY RESONANCE`**（含封面、FLiNG 修改器金手指与 39 节点无剧透流程攻略）作为示例。

### 1. 游戏库管理与游玩追踪

![游戏库主界面](docs/images/library-overview.png)

- **集中浏览与智能排序**：横向封面卡片流，支持实时搜索游戏名称，按添加时间与最近游玩时间中较新的一项倒序排列；支持归档与恢复（归档后仍保留游玩记录、存档与攻略）。
- **在线封面**：接入 SteamGridDB 自动推荐与手选竖版封面（API Key 仅保存在本机 Windows 凭据管理器），也可随时选择本地 JPEG/PNG 封面或移除封面。
- **后台精准计时**：启动游戏时由独立后台进程基于 Windows 排除睡眠时钟追踪游玩会话，每 5 秒落盘一次；意外断电或重启后打开游戏库会自动恢复中断会话，汇总添加时间、首次游玩、最近游玩与累计游玩时长。
- **批量导入**：配套[本地游戏批量导入](docs/local-game-import.md)与 [AI Agent 扫描提示词](docs/prompts/import-local-games.md)，可由 Agent 扫描目录并预检生成清单。

### 2. 金手指管理与速查悬浮窗

![金手指管理](docs/images/cheats-manager.png)

- **统一收藏与隔离运行**：集中管理 **Trainer**、**Cheat Engine 表格（CT）**、**文本秘籍**与仅来源链接；按内容指纹保存不可变多版本原件，运行时总是生成独立的**运行副本**，避免修改污染收藏原件。
- **安全边界与本机信任**：**本机信任**仅记录在当前设备上、绝不随同步或迁移导出转移，打开工具前会重新校验；**兼容性**绑定本机当前**游戏构建**指纹（已验证 / 已标记失效 / 待重新验证），游戏更新后自动提示待重新验证。
- **启动联动与恢复点**：支持配置 Trainer **启动顺序**（游戏启动前 / 启动后默认 / 启动后延迟 / 仅手动）以及本机专属的「始终使用金手指启动」偏好；带金手指启动前自动保存**使用前恢复点**并记录**金手指历史**。
- **多端协作与 AI 辅助**：支持收藏作者、30 天**回收站**、离线**迁移导出**（保留原标识，跨机导入不产生重复条目）与**待裁决**冲突处理；内置 6 份金手指 AI 提示词，并支持通过外部 Agent **代跑**检索、补全、更新、整理、翻译与核验（导入、信任确认和默认版本仍由玩家手动决定）。

#### 金手指速查悬浮窗

![金手指速查悬浮窗](docs/images/cheats-reference.png)

- 独立于主窗口的普通置顶窗口，**不注入游戏进程**；支持全局**切换键**在任意程序中呼出或隐藏（不抢游戏焦点）。
- 可调节透明度、尺寸位置并记住当前游戏选择，同屏展示中文与原文功能、快捷键冲突提醒、出处备注及可一键复制的文本秘籍。

### 3. 无剧透游戏攻略与进度追踪

![无剧透游戏攻略窗口](docs/images/guide-window.png)

- **独立攻略窗口与双模式结构**：普通可缩放独立窗口，每款游戏维护一份最新攻略，统一支持：
  - **流程攻略**：基于严格有向无环图（DAG）组织章节与**攻略节点**，通过前置/后续跳转芯片呈现分支与合流，追踪整体完成度；
  - **参考攻略**：面向格斗、肉鸽等非流程型游戏的分类技巧与资料表，不展示进度条或 `0%`。
- **细粒度进度与防剧透预警**：**攻略事件**支持 `未完成 / 已完成 / 已错过` 三态，节点状态由事件唯一推导（不含事件的节点直接记录三态），支持「完成当前节点」与多周目重置进度。针对**不可逆项**，默认仅展示无剧透操作指引和截止节点提醒，剧透后果与收益说明默认折叠。
- **高效检索与外链兜底**：内置关键词筛选、全部 / 未完成 / 仅不可逆项过滤、易遗漏总览与一键「定位到当前进度」；图片仅使用外部链接并在失败时优雅降级为文字卡片，视频与参考来源直接通过默认浏览器打开。
- **AI 收集与校验闭环**：随附初次生成与中途纠错两份提示词，配合 `game-launcher guide validate / export / import` 命令（导入时默认拦截会导致已完成进度丢失的覆盖）。

### 4. 跨设备同步与存档接力

在两台电脑的 Google Drive 桌面端登录同一个账号并确认各自「我的云端硬盘」路径（盘符可不同）后，即可共享同一份 `GameLauncher` 文件夹：

- **全维度共享同步**：自动同步**游戏条目**、**游玩会话**（合并后去重累计）、**金手指资源**以及**攻略正文与进度**（两条独立不可变修订流，避免 Google Drive 冲突副本）。每台电脑仍保留独立的本机安装路径、启动参数与存档位置。
- **版本化存档接力**：游戏退出后先在本机保存完整 ZIP，再写入 Drive 目录；换机启动时自动检查接续关系，可安全接续时先备份本机存档再完整恢复。遇到多分支**存档冲突**时，可选择继续本机进度、恢复历史版本或发布共享接续版本，原版本仍保留在列表与本机备份中。

### 5. 原生桌面体验与便携更新

- **Material 3 原生外观**：无边框自绘标题栏、圆角与阴影，支持浅色、深色与跟随系统主题。
- **游戏截图快捷键**：游戏运行期间可按全局快捷键（默认 `F12`，与速查切换键互斥校验）通过 Windows Graphics Capture 抓取游戏窗口 PNG 截图。
- **签名便携更新**：GitHub 发布版支持 ECDSA P-256 签名校验自动更新，在空闲时机安全替换并快照数据库，若新版启动失败自动整包回滚。

---

## 文档导航

| 文档 | 说明 |
| --- | --- |
| [安装、构建与 CLI 指南](docs/install-guide.md) | 便携版运行、源码构建、打包测试、发布流程、CLI 命令参考与升级已有游戏库 |
| [跨设备同步游戏条目](docs/library-sync.md) | Google Drive 同步目录布局、不可变修订规则与会话合并格式 |
| [本地游戏批量导入](docs/local-game-import.md) | 使用 JSONL 清单与 AI Agent 扫描提示词批量导入本地游戏 |
| [便携版自动更新](docs/portable-updates.md) | 签名发布、密钥加密备份恢复与手动 Actions 备用流程 |
| [领域术语表](GLOSSARY.md) | 游戏库、存档、金手指与攻略的统一名词定义 |

---

<details>
<summary>架构概览与开发者参考（System Overview）</summary>

### System Overview

Windows 11 x64 personal game launcher structured into three top-level code boundaries:
- A Windows-only Rust core crate and CLI (`game-launcher`) plus standalone self-updater worker (`game-launcher-updater`) in `src/`, owning SQLite storage, play-session tracking, Google Drive sync/save handoff, cheat library/sync/packages, spoiler-free guide validation/sync (`guide`, `guide_sync`), Agent prompt and headless run orchestration, reference sheet/layout management, Windows Graphics Capture screenshots, rotating logging, and ECDSA P-256 update verification.
- An `nsh` TSX desktop application (`game-launcher-nsh`) with a standalone Rust `nshm` native extension (`desktop-native`) in `desktop/`, exposing the core library, SteamGridDB cover lookups, Windows Credential Manager storage, global shortcuts, floating reference overlay, standalone guide window (`GuideScene`), and self-updater orchestration to TSX views.
- PowerShell 7 release, version-synchronization, ECDSA signing key management, DPAPI/AES-GCM key backup, portable ZIP packaging, GitHub Release publishing, and `nsh` upgrade scripts in `scripts/`.

### Subdirectories & System Boundaries

- `src`: [./src/README.md](./src/README.md) - Windows-only Rust core library (`game_launcher`), CLI (`game-launcher`), updater binary (`game-launcher-updater`), and subsystems (`agent`, `agent_run`, `bin`, `guide`, `library`, `saves`, `screenshots`).
- `desktop`: [./desktop/README.md](./desktop/README.md) - `nsh` TSX desktop frontend (`desktop/src`) and standalone `desktop-native` Rust `nshm` crate (`desktop/ext/desktop-native`).
- `scripts`: [./scripts/README.md](./scripts/README.md) - PowerShell 7 build, version sync, signing, encrypted key backup, portable ZIP packaging, GitHub Release publishing, and `nsh` upgrade automation.

### Global Invariants

- **Shared data directory & locking**: Both CLI and desktop resolve data from `GAME_LAUNCHER_DATA_DIR` or `%LOCALAPPDATA%\GameLauncherPrototype` and hold a shared `launcher.lock` (`update::usage`) while running; `desktop/App.tsx` calls `nativeDesktop()` before `mount()` so lock acquisition and updater trial checks run before window creation `[src/library.rs:data_dir]`, `[src/update.rs:usage]`, `[src/main.rs:main]`, `[desktop/App.tsx:nativeDesktop]`, `[desktop/ext/desktop-native/src/lib.rs:Desktop::new]`.
- **SQLite integrity & migrations**: `Library::open` enables WAL, `FULL` synchronous, `foreign_keys = ON`, `busy_timeout = 5s`, migrates sequentially to `user_version = 20` (skipping 4; v20 adds `guide_summaries` and `guide_payloads`), and recovers interrupted play sessions via `worker_event_exists` / `process_is_running` `[src/library.rs:Library::open]`, `[src/library.rs:Library::recover_interrupted_sessions]`, `[src/library/guide_sync.rs:GUIDES_DIRECTORY]`.
- **Non-overlapping paths & safe file handling**: Save directories, data dirs, lock dirs, executables, and Drive roots must remain separate (`validate_local_directory`, `validate_separate_directories`); save archives, cheat packages, and migration imports reject reparse points, symlinks, Windows reserved device names, and private paths `[src/saves.rs:validate_local_directory]`, `[src/saves.rs:validate_separate_directories]`, `[src/save_archive.rs:valid_windows_name]`, `[src/library/packages/input.rs:check_path]`, `[src/library/packages/input.rs:check_disk]`, `[src/library/packages/input.rs:private_path]`.
- **Manual-review safety for cheats & Agents**: Local trust (`local_cheat_trust`) is never transferred via sync or migration exports and is re-checked immediately before opening tools; headless Agent runs stay read-only against the library (writing only one `manifest.json` inside `run_dir`) and close `Library` before spawning the Agent inside a kill-on-close Job Object `[src/library/packages/copies.rs:Library::verified_entry]`, `[src/library/packages/migration.rs:Library::export_cheats]`, `[src/agent_run/headless.rs:section]`, `[src/agent_run/run.rs:new_job]`, `[src/agent.rs:run]`.
- **Signed update verification & rollback**: Debug builds disable updates (`KEY = None`); release updates verify ECDSA P-256 signatures over SHA-256(`"GameLauncher/windows-x64/{version}\n" || zip`), require all three `REQUIRED` binaries (`game-launcher-nsh.exe`, `game-launcher.exe`, `game-launcher-updater.exe`), replace `game-launcher-nsh.exe` last after snapshotting `library.sqlite3`, and roll back on trial failure `[src/update.rs:KEY]`, `[src/update.rs:REQUIRED]`, `[src/update.rs:Manifest::verify]`, `[src/bin/game-launcher-updater.rs:replace]`, `[src/bin/game-launcher-updater.rs:trial]`, `[scripts/sign_release.ps1:WriteAllText]`.
- **Cross-manifest version lockstep**: `build_release.ps1` enforces case-sensitive equality of `Cargo.toml`, `desktop/nsh.json`, `desktop/nsh.lock`, and `desktop/ext/desktop-native/Cargo.toml` versions `[scripts/build_release.ps1:$version]`.
- **Mutual hotkey exclusivity**: Screenshot (`screenshots.json`) and reference overlay (`reference.json`) shortcuts cannot collide, and non-function keys require `ctrl || alt` `[src/reference.rs:Shortcut::check]`, `[src/screenshots.rs:Settings::save]`, `[desktop/src/screenshots.ts:normaliseScreenshotKey]`.

### Global Side Effects

- **Local persistent state**: Reads/writes `<data_dir>` (`library.sqlite3`, `launcher.lock`, `logs.json`, `logs/*.log` including `logs/desktop.log`, `update-check.log`, `update-error.log`, `update-blocked`, `agent.json`, `agent-runs/`, `reference.json`, `screenshots.json`, `screenshots.log`, `game-locks/`, `save-versions/`, `save-backups/`) `[src/library.rs:data_dir]`, `[src/logging.rs:Settings::save]`, `[desktop/ext/desktop-native/src/logs.rs:Logger::write]`, `[desktop/ext/desktop-native/src/updates.rs:Updates::check_update]`, `[src/bin/game-launcher-updater.rs:replace]`.
- **Cloud Drive & external filesystem**: Syncs `<root>/GameLauncher/` (`game-launcher-library-v1`, `game-launcher-sessions-v1`, `game-launcher-guides-v1`, `game-launcher-guide-progress-v1`, `Cheats/{Objects,Resources,Defaults,Authors,Settings}`, `saves/<shared_entry_id>`), writes PNG screenshots, migration exports, and prompt files `[src/drive.rs:sync_drive]`, `[src/library/sync.rs:EXCHANGE_DIRECTORY]`, `[src/library/cheat_sync.rs:sync_cheats_at]`, `[src/library/guide_sync.rs:GUIDES_DIRECTORY]`, `[src/screenshots.rs:save_png]`, `[src/agent.rs:write_prompts]`.
- **Processes & Win32 OS integration**: Spawns games, detached tracker workers (`CreateProcessW`), cheat tools (`ShellExecuteExW`), headless Agent CLI trees (Job Objects), `game-launcher-updater.exe`, `explorer.exe`, and `rundll32.exe`; reads/writes Windows Credential Manager (`GameLauncher/SteamGridDB`), Registry (CE/Windows version), global hotkeys, Windows Graphics Capture/D3D11, audio feedback (`PlaySoundW`), and modal `MessageBoxW` on panic `[src/session.rs:spawn_worker]`, `[src/library/tools.rs:shell::open]`, `[src/agent_run/run.rs:new_job]`, `[desktop/ext/desktop-native/src/covers.rs:configure_cover_key]`, `[src/screenshots/capture.rs:capture]`, `[desktop/ext/desktop-native/src/logs.rs:set_hook]`.
- **Outbound network & release automation**: Performs HTTPS GET requests to SteamGridDB API/image CDNs and GitHub Releases (`latest.json`, update ZIPs); release scripts run `git`/`gh`/`cargo`/`nsh`, store DPAPI keys at `%LOCALAPPDATA%\GameLauncher\publish-key.dpapi`, and publish signed GitHub Releases `[desktop/ext/desktop-native/src/covers.rs:api_list]`, `[desktop/ext/desktop-native/src/updates.rs:download]`, `[scripts/publish.ps1:push]`, `[scripts/publish_common.ps1:$keyPath]`.

### System Verification

- Run: `cargo test --locked --workspace`
- Run: `nsh test desktop`
- Run: `cargo test --manifest-path desktop/ext/desktop-native/Cargo.toml`

</details>
