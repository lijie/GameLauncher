# Windows 游戏启动器原型

这是个人游戏启动器的 Windows 11 x64 技术原型。桌面端用 Tauri 2 和 TypeScript 显示可搜索的封面网格，CLI 与桌面端共享本机 SQLite 游戏库。每次游玩由独立进程计时，游戏退出后保存游玩会话。

使用两台电脑时，可通过 [跨设备同步游戏条目](docs/library-sync.md) 共享游戏库。

## 构建

准备好 Node.js、Rust MSVC 工具链、Visual Studio C++ 生成工具和 WebView2 Runtime。在仓库根目录运行以下命令。

```powershell
npm ci
npm run typecheck
npm run build
cargo build --locked --release --workspace
cargo test --locked --workspace
```

将 `game-launcher.exe` 和 `game-launcher-desktop.exe` 放在同一目录即可使用桌面端。CLI 可单独运行。

## 使用

```powershell
$cli = '.\target\release\game-launcher.exe'
& $cli add '我的游戏' 'C:\Games\Example\Game.exe' --arg=-windowed --cwd 'C:\Games\Example'
& $cli list
& $cli launch 1
& $cli sessions 1
& $cli stats 1
.\target\release\game-launcher-desktop.exe
```

在桌面端点击「添加游戏」，填写名称并选择游戏的 `.exe` 文件。启动参数和工作目录可留空。填写多个参数时，每行输入一个，参数内的空格会保留，空白行表示空参数。CLI 添加的条目会在打开桌面端或点击「刷新」时显示。没有封面的条目显示游戏名称。

`launch`、`sessions` 和 `stats` 接收 `list` 显示的游戏条目 ID。`add` 接受可选的 `--cover`（JPEG 或 PNG 封面）、`--cwd`（工作目录）和可重复提供的 `--arg`（每次一个启动参数）。两个入口都能离线使用同一份本机 SQLite 游戏库，无需 Google 登录。游戏库默认存放在 `%LOCALAPPDATA%\GameLauncherPrototype`，可设定 `GAME_LAUNCHER_DATA_DIR` 使用独立游戏库。

在桌面端添加或编辑游戏时，可选择、替换或移除本地封面。封面保存在游戏库中。用搜索框按名称查找游戏，或选择「最近游玩」排序。游玩会话记录保存后，桌面端会更新顺序，尚未游玩的条目排在末尾。点击封面或游戏名即可启动游戏，也可用 Tab 聚焦游戏卡片、用方向键在卡片之间移动，再按 Enter 启动。

```powershell
& $cli edit 1 --cover 'C:\Games\Example\Cover.png'
& $cli edit 1 --clear-cover
& $cli list --search '我的游戏' --recent
```

在 CLI 修改封面后，可点击桌面端的「刷新」查看变更。

在桌面端点击游戏卡片上的「编辑」，即可修改游戏名称、程序路径、启动参数和工作目录。点击「归档」可把条目收进工具栏的「已归档」视图，在那里点击「恢复」可将条目放回游戏库。归档后仍能查看游玩记录，恢复后可沿用原本机安装启动。CLI 对应命令如下。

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

游戏卡片上的「游玩记录」和 CLI 的 `stats` 显示首次游玩时间、最近游玩时间和累计时长，统计包含正常结束和中断的会话。CLI 的 `sessions` 可查看每次会话的状态（`active`、`completed` 或 `interrupted`）。

游玩会话跟踪指定 `.exe` 的进程，后台进程以 Windows 排除睡眠的时钟计时，通常每 5 秒保存一次时长。CLI 返回表示 Windows 已创建指定进程且已保存会话起点。验收脚本随后确认实际游戏窗口出现。若游戏通过启动壳转交给另一个进程，会话会随指定进程退出。意外断电或重启后，打开游戏库会恢复中断会话，时长保留到最后一次保存。保存进度前发生中断时，时长记为零。

## Google Drive 云端存档目录

在 Google Cloud 项目中启用 Google Drive API，创建类型为「桌面应用」的 OAuth 客户端。如果同意屏幕处于测试状态，将要登录的 Google 账号添加为测试用户。下载客户端 JSON，在两台电脑上都将同一份文件保存为游戏库目录下的 `google-oauth-client.json`。授权时，两台电脑选择同一个 Google 账号。启动器请求 `drive.file` 权限，并通过 Windows 用户保护保存用于续期的授权。

在桌面端打开游戏卡片的「云端存档」，点击「启用 Google Drive 同步」。离线时可先保存这一步。联网后点击「登录 Google Drive」，在浏览器完成授权，然后点击「创建云端存档目录」。在 Google Drive 的「我的云端硬盘」中，游戏文件夹位于 `GameLauncher Saves` 下。

在第二台电脑上为本机安装配置存档位置，然后在「云端存档」中登录并点击「查找已有目录」。选择第一台电脑创建的文件夹，再点击「关联目录」。列表同时显示文件夹名称和 ID，便于区分同名目录。游戏或文件夹改名后，已保存的关联仍使用同一个 ID。

```powershell
# 两台电脑都执行一次，可先离线启用
& $cli drive enable 1
& $cli drive auth

# 第一台创建目录
& $cli drive create 1

# 第二台列出目录，用选中的 ID 关联
& $cli drive list
& $cli drive link 1 '<Drive 文件夹 ID>'
& $cli show 1
```

## Windows 原型验收

在交互式 PowerShell 7 会话中，选择一个可直接启动及正常关闭的本机游戏。脚本会启动并关闭两次游戏窗口，并在 `.local/validation/` 中保留独立测试库与 JSON 报告。

```powershell
.\scripts\validate-windows.ps1 -GameTitle '我的游戏' -GameExe 'C:\Games\Example\Game.exe'
```

脚本生成 200 张不同的 480 × 720 JPEG 封面，记录从启动 GUI 到首屏封面完成解码且可操作的时间，通过 CLI 和 GUI 各启动游戏一次，并在关闭 GUI 后每秒记录后台进程的内存，最后检查游玩会话和后台进程退出状态。

仅复测启动时，在命令末尾加 `-StartupOnly`。每轮验证首屏封面已解码，仅请求了首屏封面，并在 JSON 中记录数据库打开、窗口创建、游戏库读取、封面解码和绘制耗时。

验收结果和选型见 [01 跑通 Windows 技术原型](.scratch/game-launcher/issues/01-validate-windows-prototype.md)。
