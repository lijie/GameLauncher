# 安装、构建与 CLI 指南

本文档汇总 **游戏启动器（GameLauncher）** 的便携版运行、源码构建、打包测试、GitHub 发布、CLI 使用参考和旧版游戏库升级步骤。产品功能与截图介绍请返回 [README](../README.md)。

## 下载与运行便携版

将发布 ZIP 完整解压到任意**当前用户可写**的目录，双击 `game-launcher-nsh.exe` 即可启动桌面端。

请保留同目录下的全部随包文件（尤其是 `nsh/` 文件夹、`dxcompiler.dll`、`game-launcher.exe` 和 `game-launcher-updater.exe`），桌面端启动游戏、管理游玩会话以及执行自动更新时会依赖它们。

- **数据目录**：游戏库和本机配置默认保存在 `%LOCALAPPDATA%\GameLauncherPrototype`，可设置环境变量 `GAME_LAUNCHER_DATA_DIR` 使用独立数据目录。
- **从 0.4.0 及更早旧桌面端升级**：便携包目录布局已改变，旧版自动更新器无法直接安装新布局。首次升级请先退出启动器和游戏，手动完整解压覆盖安装目录（0.5.1 或更新版本）。游戏库仍在默认数据目录，无需迁移；从 0.5.1 起自动更新器按压缩包内容整体替换，后续可自动完成更新。
- **随包提示词**：ZIP 根目录提供 `import-local-games.md`、6 份金手指提示词与 2 份攻略提示词，可直接交给 AI Agent 使用。自动更新会替换这些提示词，如需自定义请另存副本。

## 从源码构建与运行测试

准备好 Rust MSVC 工具链、Visual Studio C++ 生成工具和 [nsh CLI](https://nsh.dev)。如果使用仓库自带工具链，请设置 `CARGO_HOME=.local/cargo`、`RUSTUP_HOME=.local/rustup` 并把 `.local/cargo/bin` 加入 `PATH`。

在仓库根目录运行以下命令：

```powershell
cargo build --locked --release --workspace
cargo test --locked --workspace
```

桌面端在 `desktop/` 中开发、测试与打包：

```powershell
nsh run desktop                                                  # 直接运行桌面端
nsh test desktop                                                 # 运行 TSX 与 desktop-native 自动化测试
cargo test --manifest-path desktop/ext/desktop-native/Cargo.toml # 单独运行 desktop-native Rust 测试
cd desktop; nsh package --target windows                         # 打包到 desktop/.nsh/out/game-launcher-nsh/
```

桌面端启动游戏和管理游玩会话时需要与 `game-launcher-nsh.exe` 同目录的 `game-launcher.exe`；完整便携包由 `scripts/build_release.ps1` 组装。

## 打包换机测试

在 Windows x64 构建机上打开 PowerShell 7，准备好上文的构建工具后运行：

```powershell
.\scripts\build_release.ps1
```

ZIP 默认输出到 `target/packages/`，可用 `-OutputDirectory` 指定其他目录。把 ZIP 复制到另一台 Windows 11 x64 电脑，完整解压后双击 `game-launcher-nsh.exe`。包内的 `README.txt` 包含运行时和存档接力的设置步骤。

## 从本机发布到 GitHub

使用 PowerShell 7。首次运行 `.\scripts\setup_publish.ps1`，导入原签名私钥并核对公钥。先将版本变更提交并推送，再执行发布命令：

```powershell
.\scripts\publish.ps1 HEAD -DryRun  # 本地构建、测试和签名
.\scripts\publish.ps1 HEAD          # 直接公开发布，也可以把 HEAD 换成提交哈希
```

首次生成密钥后，请按[跨机器备份和恢复](portable-updates.md#跨机器备份和恢复)保存加密副本。详见[密钥配置、重试和手动 Actions 备用流程](portable-updates.md)。

## CLI 使用参考

CLI 与桌面端共享同一份本机 SQLite 游戏库（默认 `%LOCALAPPDATA%\GameLauncherPrototype`，可用 `GAME_LAUNCHER_DATA_DIR` 覆盖），离线即可使用，无需 Google 登录。运行 `.\game-launcher.exe --help` 可查看全部命令与参数。

### 游戏条目管理与游玩追踪

```powershell
$cli = '.\target\release\game-launcher.exe'
& $cli add '我的游戏' 'C:\Games\Example\Game.exe' --arg=-windowed --cwd 'C:\Games\Example'
& $cli list
& $cli launch 1
& $cli sessions 1
& $cli stats 1
```

- `launch`、`sessions` 和 `stats` 接收 `list` 显示的本机数字 ID。
- `add` 接受可选的 `--cover`（JPEG 或 PNG 封面）、`--cwd`（工作目录）、`--save-dir`（本机存档位置）和可重复提供的 `--arg`（每次一个启动参数）。
- 在桌面端点击「添加游戏」可搜索并复用已有共享条目；点击「新建游戏条目」填写名称与 `.exe` 路径（多个启动参数每行一个，空白行表示空参数）。CLI 修改后打开桌面端或点击「刷新」即可看到最新数据。

封面更新与筛选：

```powershell
& $cli edit 1 --cover 'C:\Games\Example\Cover.png'
& $cli edit 1 --clear-cover
& $cli list --search '我的游戏' --recent
```

编辑、归档与恢复：

```powershell
& $cli edit 1 --title '我的游戏（重装）' --exe 'C:\Games\New\Game.exe' --cwd 'C:\Games\New'
& $cli archive 1
& $cli list --archived
& $cli restore 1
```

`edit` 会保留省略的字段；重复提供 `--arg` 会替换整组启动参数；使用 `--clear-args` 或 `--clear-cwd` 可清空对应配置。

本机存档位置配置（每台电脑独立保存，离线亦可修改）：

```powershell
& $cli edit 1 --save-dir 'C:\Users\Me\Saved Games\Example'
& $cli show 1
& $cli edit 1 --clear-save-dir
```

游玩会话跟踪指定 `.exe` 进程，后台进程以 Windows 排除睡眠时钟计时，通常每 5 秒保存一次时长。`sessions` 显示每次会话状态（`active`、`completed` 或 `interrupted`）；意外断电或重启后打开游戏库会自动恢复中断会话。启用 Drive 后，同一游戏条目在各台电脑上的会话会通过共享目录合并，重复同步只累计一次。

### Google Drive 与存档接力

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

- 只有新建条目时才用 `add`；换机复用已有条目时先 `list --search` 查找，再用 `edit <ID> --exe <路径> --save-dir <路径>` 配置本机安装。
- 启动存在存档分支或冲突时，CLI 会提示可用选项，包括 `--local`、`--start-new`、`--share-local` 和 `--share-version <版本 ID>`。发布时可附上提示提供的 `--expect-head` 参数，确认待解决分支仍为检查时看到的版本。
- 本机保存的 ZIP 和恢复前备份分别存放在数据目录的 `save-versions/` 和 `save-backups/` 下，也可在桌面端「存档」对话框中手动恢复或重试写入。

更多同步细节与文件格式见[跨设备同步游戏条目](library-sync.md)。

### 批量导入本地游戏

批量扫描并导入本地游戏清单（JSONL）的用法详见[本地游戏批量导入](local-game-import.md)和 [AI Agent 扫描提示词](prompts/import-local-games.md)。

### 金手指与攻略命令

CLI 同时提供金手指资源管理与无剧透攻略的校验/导入/导出能力：

- **金手指 (`cheats`)**：`cheats list`、`info`、`missing`、`outdated`、`validate`、`import`、`update`、`export`、`prompts`、`run`（以及运行中打开工具的 `open-tool`）。
- **攻略 (`guide`)**：`guide validate --file <path> [--json]`、`guide export --game <ID> --out <path>`、`guide import --game <ID> --file <path> [--allow-progress-loss | --reset-progress] [--dry-run] [--json]`。

完整参数与选项请运行 `.\game-launcher.exe cheats --help` 或 `.\game-launcher.exe guide --help` 查看。

## 升级已有游戏库

确认 Google Drive 根目录后，启动器会把原逐游戏目录中的 ZIP 复制到共享 ID 对应的新目录，并保留原文件。

- 以前仅通过 Drive 文件夹 ID 关联的游戏，可在桌面端「存档」查看该 ID，在 Drive 中找到对应文件夹，再点「选择旧版存档目录」确认资源管理器中的路径。CLI 可运行 `saves configure <ID> <旧目录的本机路径>`，随后用 `drive sync` 执行迁移。
- 若旧版使用单独的游戏库同步文件夹，可先对该文件夹运行一次 `sync-library <旧目录>`，收齐已有共享条目。
- 两台电脑此前独立添加同一款游戏时，在多出来的条目上点「关联条目」，按名称搜索并选中要使用的共享条目；目标已有本机安装时，选择要沿用的配置。关联后可在目标条目查看本机游玩记录并恢复两边的存档版本。CLI 对应命令为：

```powershell
& $cli drive associate <原条目 ID> <目标条目 ID> --installation source   # 沿用原条目本机安装
& $cli drive associate <原条目 ID> <目标条目 ID> --installation target   # 沿用目标条目本机安装
```
