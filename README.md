# Windows 游戏启动器原型

这是个人游戏启动器的 Windows 11 x64 技术原型。桌面端用 nsh（TSX 渲染到原生视图）显示可搜索的横向封面列表与所选游戏的详情。CLI 与桌面端共享本机 SQLite 游戏库。每次游玩由独立进程计时，游戏退出后保存游玩会话。

使用两台电脑时，可通过 Google Drive 桌面端共享游戏库和接续存档。[跨设备同步游戏条目](docs/library-sync.md)

[批量导入本地游戏](docs/local-game-import.md) · [AI Agent 扫描提示词](docs/prompts/import-local-games.md)

## 构建

准备好 Rust MSVC 工具链、Visual Studio C++ 生成工具和 nsh CLI（https://nsh.dev）。在仓库根目录运行以下命令。

```powershell
cargo build --locked --release --workspace
cargo test --locked --workspace
```

桌面端在 `desktop/` 中构建和运行：`nsh run desktop` 直接运行，`nsh test desktop` 运行界面测试；打包用 `cd desktop; nsh package --target windows`，产物在 `desktop/.nsh/out/game-launcher-nsh/`。桌面端启动游戏和管理游玩会话时需要与 `game-launcher-nsh.exe` 同目录的 `game-launcher.exe`；完整便携包由 `scripts/build_release.ps1` 组装。

## 打包换机测试

在 Windows x64 构建机上打开 PowerShell 7，准备好上文的构建工具后运行：

```powershell
.\scripts\build_release.ps1
```

ZIP 默认输出到 `target/packages/`。可用 `-OutputDirectory` 指定其他目录。把 ZIP 复制到另一台 Windows 11 x64 电脑，完整解压后双击 `game-launcher-nsh.exe`。包内的 `README.txt` 包含运行时和存档接力的设置步骤。

ZIP 根目录的 `import-local-games.md` 可直接交给 Agent。从 0.4.0 及更早的旧桌面端升级到新壳时，便携包布局已改变，首次升级请先退出启动器和游戏，手动完整解压覆盖安装目录。后续自动更新会一起替换提示词，自定义内容请另存副本。

## 从本机发布到 GitHub

使用 PowerShell 7。首次运行 `.\scripts\setup_publish.ps1`，导入原签名私钥并核对公钥。先将版本变更提交并推送，再执行发布命令。

```powershell
.\scripts\publish.ps1 HEAD -DryRun  # 本地构建、测试和签名
.\scripts\publish.ps1 HEAD          # 直接公开发布，也可以把 HEAD 换成提交哈希
```

首次生成密钥后，请按[跨机器备份和恢复](docs/portable-updates.md#跨机器备份和恢复)保存加密副本。详见[密钥配置、重试和手动 Actions 备用流程](docs/portable-updates.md)。

## 使用

```powershell
$cli = '.\target\release\game-launcher.exe'
& $cli add '我的游戏' 'C:\Games\Example\Game.exe' --arg=-windowed --cwd 'C:\Games\Example'
& $cli list
& $cli launch 1
& $cli sessions 1
& $cli stats 1
# 桌面端：在 desktop/ 中运行 nsh run，或解压便携包后运行 game-launcher-nsh.exe
```

在桌面端点击「添加游戏」，按名称搜索已有条目。选中条目即可配置本机安装。需要新的共享条目时，点「新建游戏条目」，填写名称并选择游戏的 `.exe` 文件。启动参数和工作目录可留空。填写多个参数时，每行输入一个，参数内的空格会保留，空白行表示空参数。CLI 添加的条目会在打开桌面端或点击「刷新」时显示。没有封面的条目显示游戏名称。

`launch`、`sessions` 和 `stats` 接收 `list` 显示的游戏条目 ID。`add` 接受可选的 `--cover`（JPEG 或 PNG 封面）、`--cwd`（工作目录）和可重复提供的 `--arg`（每次一个启动参数）。两个入口都能离线使用同一份本机 SQLite 游戏库，无需 Google 登录。游戏库默认存放在 `%LOCALAPPDATA%\GameLauncherPrototype`，可设定 `GAME_LAUNCHER_DATA_DIR` 使用独立游戏库。

在桌面端添加或编辑游戏时，可选择、替换或移除本地封面。用搜索框按名称查找游戏。桌面端对每款游戏取添加时间和最近游玩时间中较新的一个，按时间从新到旧排序。打开时选中第一款游戏，主动添加后选中新游戏。点击卡片切换游戏，再点击「启动游戏」启动。

```powershell
& $cli edit 1 --cover 'C:\Games\Example\Cover.png'
& $cli edit 1 --clear-cover
& $cli list --search '我的游戏' --recent
```

在 CLI 修改封面后，可点击桌面端的「刷新」查看变更。

在桌面端打开所选游戏详情里的 `...`，可编辑游戏名称、程序路径、启动参数和工作目录，也可归档游戏。工具栏的「已归档」会打开单独的列表，其中每个游戏的 `...` 都提供「恢复」。归档后仍能查看游玩记录，恢复后可沿用原本机安装启动。CLI 对应命令如下。

```powershell
& $cli edit 1 --title '我的游戏（重装）' --exe 'C:\Games\New\Game.exe' --cwd 'C:\Games\New'
& $cli archive 1
& $cli list --archived
& $cli restore 1
```

`edit` 会保留省略的字段。重复提供 `--arg` 可替换整组启动参数。使用 `--clear-args` 或 `--clear-cwd` 可清空对应配置。

在桌面端添加或编辑游戏时，可输入或选择一个本机存档位置。留空可清除已保存的位置。CLI 的 `add` 和 `edit` 均接受 `--save-dir`，`show` 可查看当前的本机安装配置。每台电脑独立保存这项配置，离线时也可修改。

```powershell
& $cli edit 1 --save-dir 'C:\Users\Me\Saved Games\Example'
& $cli show 1
& $cli edit 1 --clear-save-dir
```

所选游戏的详情显示添加时间、最近游玩时间和累计时长，游戏退出后会更新游玩统计。`...` 里的「游玩记录」和 CLI 的 `stats` 也显示首次游玩时间，统计包含正常结束和中断的会话。CLI 的 `sessions` 可查看每次会话的状态（`active`、`completed` 或 `interrupted`）。启用 Drive 后，同一游戏条目在各台电脑上的会话会通过共享目录合并，重复同步只累计一次；首次、最近和累计统计以合并后的会话为准。

游玩会话跟踪指定 `.exe` 的进程，后台进程以 Windows 排除睡眠的时钟计时，通常每 5 秒保存一次时长。CLI 返回表示 Windows 已创建指定进程且已保存会话起点。验收脚本随后确认实际游戏窗口出现。若游戏通过启动壳转交给另一个进程，会话会随指定进程退出。意外断电或重启后，打开游戏库会恢复中断会话，时长保留到最后一次保存。保存进度前发生中断时，时长记为零。

## Google Drive 游戏库与存档接力

在两台电脑的 Google Drive 桌面端登录同一个账号。每台电脑首次打开启动器时，确认资源管理器中「我的云端硬盘」的路径，例如 `G:\我的云端硬盘`。两台电脑可以使用不同盘符。可暂时跳过，稍后从「Drive 设置」启用。启动器将共享文件放在所选路径下的 `GameLauncher` 文件夹。

1. 在电脑 A 新建游戏条目，配置本机安装和存档位置。游戏退出后，后台先在本机保存完整 ZIP，再把这份 ZIP 写入 Drive 目录。所选游戏 `...` 菜单中的「存档」显示本机保存、写入结果和待重试版本。传输进度由 Drive 桌面端显示。
2. 等 Drive 桌面端完成传输。在 B 的「添加游戏」中按名称查找并确认使用同一个条目，再配置 B 的游戏程序和存档位置。改名或更换封面后仍使用同一个共享 ID 和存档目录。
3. 正常启动时，启动器检查当前可见的存档。可以安全接续时，先备份本机存档，再完整恢复并启动。出现多条进度或本机已有独立进度时，可以继续本机进度、手动恢复一份版本，或发布一份共享接续版本。原版本仍可单独恢复。
4. Drive 暂不可读时，有本机存档可继续游玩。首次在换机后的安装上启动且暂时看不到存档时，可以等 Drive 同步后重新检查，也可以明确开始新进度。写入失败时可在「存档」中重试，刷新游戏库或重启启动器也会重试，重试使用当次退出已保存的 ZIP。

CLI 用 `list --search` 查找已有条目，用 `edit <ID> --exe <路径> --save-dir <路径>` 配置本机安装。只有新建条目时才用 `add`。启动需要选择时，CLI 提示可用选项，包括 `--local`、`--start-new`、`--share-local` 和 `--share-version <版本 ID>`。发布时可附上提示提供的 `--expect-head` 参数，确认待解决的分支仍是检查时看到的版本。

```powershell
& $cli drive configure 'G:\我的云端硬盘'
& $cli list --search '我的游戏'
& $cli edit 1 --exe 'C:\Games\Example\Game.exe' --save-dir 'C:\Saved Games\Example'
& $cli launch 1
& $cli drive sync
& $cli saves status 1
& $cli saves list 1
& $cli saves restore-launch 1 '<版本 ID>'
& $cli saves list 1 --local
& $cli saves list 1 --backup
& $cli saves restore-launch 1 '<备份 ID>' --backup
```

本机保存的 ZIP 和恢复前的备份分别保存在游戏库目录的 `save-versions` 和 `save-backups` 下。两者都可从「存档」手动恢复，CLI 用 `--local` 或 `--backup` 选择来源。

### 升级已有游戏库

确认 Drive 根目录后，启动器会把原逐游戏目录中的 ZIP 复制到共享 ID 对应的新目录，保留原文件。以前仅通过 Drive 文件夹 ID 关联的游戏，可在「存档」查看该 ID，在 Drive 中找到对应的文件夹，再点「选择旧版存档目录」确认资源管理器中的路径。CLI 可运行 `saves configure <ID> <旧目录的本机路径>`，随后用 `drive sync` 执行迁移。若旧版使用单独的游戏库同步文件夹，可先对该文件夹运行一次 `sync-library <旧目录>`，收齐已有共享条目。

两台电脑此前独立添加同一款游戏时，在多出来的条目上点「关联条目」，按名称搜索并选中要使用的共享条目。目标已有本机安装时，选择要沿用的配置。关联后可在目标条目查看本机游玩记录并恢复两边的存档版本。CLI 对应命令为 `drive associate <原条目 ID> <目标条目 ID> --installation source`，如要沿用目标的安装则使用 `--installation target`。

## 自动更新

GitHub 发布版通过签名 ZIP 更新。首次配置、版本同步、发布流程、隔离测试和故障处理见[便携版自动更新](docs/portable-updates.md)。

## System Overview

Windows 11 x64 personal game launcher structured into three top-level code boundaries:
- A Windows-only Rust core crate and CLI (`game-launcher`) plus standalone self-updater worker (`game-launcher-updater`) in `src/`, owning SQLite storage, play-session tracking, Google Drive sync/save handoff, cheat library/sync/packages, Agent prompt and headless run orchestration, reference sheet/layout management, Windows Graphics Capture screenshots, rotating logging, and ECDSA P-256 update verification.
- An `nsh` TSX desktop application (`game-launcher-nsh`) with a standalone Rust `nshm` native extension (`desktop-native`) in `desktop/`, exposing the core library, SteamGridDB cover lookups, Windows Credential Manager storage, global shortcuts, floating reference overlay, and self-updater orchestration to TSX views.
- PowerShell 7 release, version-synchronization, ECDSA signing key management, DPAPI/AES-GCM key backup, portable ZIP packaging, GitHub Release publishing, and `nsh` upgrade scripts in `scripts/`.

## Subdirectories & System Boundaries

- `src`: [./src/README.md](./src/README.md) - Windows-only Rust core library (`game_launcher`), CLI (`game-launcher`), updater binary (`game-launcher-updater`), and subsystems (`agent`, `agent_run`, `bin`, `library`, `saves`, `screenshots`).
- `desktop`: [./desktop/README.md](./desktop/README.md) - `nsh` TSX desktop frontend (`desktop/src`) and standalone `desktop-native` Rust `nshm` crate (`desktop/ext/desktop-native`).
- `scripts`: [./scripts/README.md](./scripts/README.md) - PowerShell 7 build, version sync, signing, encrypted key backup, portable ZIP packaging, GitHub Release publishing, and `nsh` upgrade automation.

## Global Invariants

- **Shared data directory & locking**: Both CLI and desktop resolve data from `GAME_LAUNCHER_DATA_DIR` or `%LOCALAPPDATA%\GameLauncherPrototype` and hold a shared `launcher.lock` (`update::usage`) while running; `desktop/App.tsx` calls `nativeDesktop()` before `mount()` so lock acquisition and updater trial checks run before window creation `[src/library.rs:data_dir]`, `[src/update.rs:usage]`, `[src/main.rs:main]`, `[desktop/App.tsx:nativeDesktop]`, `[desktop/ext/desktop-native/src/lib.rs:Desktop::new]`.
- **SQLite integrity & migrations**: `Library::open` enables WAL, `FULL` synchronous, `foreign_keys = ON`, `busy_timeout = 5s`, migrates sequentially to `user_version = 19` (skipping 4), and recovers interrupted play sessions via `worker_event_exists` / `process_is_running` `[src/library.rs:Library::open]`, `[src/library.rs:Library::recover_interrupted_sessions]`.
- **Non-overlapping paths & safe file handling**: Save directories, data dirs, lock dirs, executables, and Drive roots must remain separate (`validate_local_directory`, `validate_separate_directories`); save archives, cheat packages, and migration imports reject reparse points, symlinks, Windows reserved device names, and private paths `[src/saves.rs:validate_local_directory]`, `[src/saves.rs:validate_separate_directories]`, `[src/save_archive.rs:valid_windows_name]`, `[src/library/packages/input.rs:check_path]`, `[src/library/packages/input.rs:check_disk]`, `[src/library/packages/input.rs:private_path]`.
- **Manual-review safety for cheats & Agents**: Local trust (`local_cheat_trust`) is never transferred via sync or migration exports and is re-checked immediately before opening tools; headless Agent runs stay read-only against the library (writing only one `manifest.json` inside `run_dir`) and close `Library` before spawning the Agent inside a kill-on-close Job Object `[src/library/packages/copies.rs:Library::verified_entry]`, `[src/library/packages/migration.rs:Library::export_cheats]`, `[src/agent_run/headless.rs:section]`, `[src/agent_run/run.rs:new_job]`, `[src/agent.rs:run]`.
- **Signed update verification & rollback**: Debug builds disable updates (`KEY = None`); release updates verify ECDSA P-256 signatures over SHA-256(`"GameLauncher/windows-x64/{version}\n" || zip`), require all three `REQUIRED` binaries (`game-launcher-nsh.exe`, `game-launcher.exe`, `game-launcher-updater.exe`), replace `game-launcher-nsh.exe` last after snapshotting `library.sqlite3`, and roll back on trial failure `[src/update.rs:KEY]`, `[src/update.rs:REQUIRED]`, `[src/update.rs:Manifest::verify]`, `[src/bin/game-launcher-updater.rs:replace]`, `[src/bin/game-launcher-updater.rs:trial]`, `[scripts/sign_release.ps1:WriteAllText]`.
- **Cross-manifest version lockstep**: `build_release.ps1` enforces case-sensitive equality of `Cargo.toml`, `desktop/nsh.json`, `desktop/nsh.lock`, and `desktop/ext/desktop-native/Cargo.toml` versions `[scripts/build_release.ps1:$version]`.
- **Mutual hotkey exclusivity**: Screenshot (`screenshots.json`) and reference overlay (`reference.json`) shortcuts cannot collide, and non-function keys require `ctrl || alt` `[src/reference.rs:Shortcut::check]`, `[src/screenshots.rs:Settings::save]`, `[desktop/src/screenshots.ts:normaliseScreenshotKey]`.

## Global Side Effects

- **Local persistent state**: Reads/writes `<data_dir>` (`library.sqlite3`, `launcher.lock`, `logs.json`, `logs/*.log` including `logs/desktop.log`, `update-check.log`, `update-error.log`, `update-blocked`, `agent.json`, `agent-runs/`, `reference.json`, `screenshots.json`, `screenshots.log`, `game-locks/`, `save-versions/`, `save-backups/`) `[src/library.rs:data_dir]`, `[src/logging.rs:Settings::save]`, `[desktop/ext/desktop-native/src/logs.rs:Logger::write]`, `[desktop/ext/desktop-native/src/updates.rs:Updates::check_update]`, `[src/bin/game-launcher-updater.rs:replace]`.
- **Cloud Drive & external filesystem**: Syncs `<root>/GameLauncher/` (`game-launcher-library-v1`, `game-launcher-sessions-v1`, `Cheats/{Objects,Resources,Defaults,Authors,Settings}`, `saves/<shared_entry_id>`), writes PNG screenshots, migration exports, and prompt files `[src/drive.rs:sync_drive]`, `[src/library/sync.rs:EXCHANGE_DIRECTORY]`, `[src/library/cheat_sync.rs:sync_cheats_at]`, `[src/screenshots.rs:save_png]`, `[src/agent.rs:write_prompts]`.
- **Processes & Win32 OS integration**: Spawns games, detached tracker workers (`CreateProcessW`), cheat tools (`ShellExecuteExW`), headless Agent CLI trees (Job Objects), `game-launcher-updater.exe`, `explorer.exe`, and `rundll32.exe`; reads/writes Windows Credential Manager (`GameLauncher/SteamGridDB`), Registry (CE/Windows version), global hotkeys, Windows Graphics Capture/D3D11, audio feedback (`PlaySoundW`), and modal `MessageBoxW` on panic `[src/session.rs:spawn_worker]`, `[src/library/tools.rs:shell::open]`, `[src/agent_run/run.rs:new_job]`, `[desktop/ext/desktop-native/src/covers.rs:configure_cover_key]`, `[src/screenshots/capture.rs:capture]`, `[desktop/ext/desktop-native/src/logs.rs:set_hook]`.
- **Outbound network & release automation**: Performs HTTPS GET requests to SteamGridDB API/image CDNs and GitHub Releases (`latest.json`, update ZIPs); release scripts run `git`/`gh`/`cargo`/`nsh`, store DPAPI keys at `%LOCALAPPDATA%\GameLauncher\publish-key.dpapi`, and publish signed GitHub Releases `[desktop/ext/desktop-native/src/covers.rs:api_list]`, `[desktop/ext/desktop-native/src/updates.rs:download]`, `[scripts/publish.ps1:push]`, `[scripts/publish_common.ps1:$keyPath]`.

## System Verification

- Run: `cargo test --locked --workspace`
- Run: `nsh test desktop`
- Run: `cargo test --manifest-path desktop/ext/desktop-native/Cargo.toml`
