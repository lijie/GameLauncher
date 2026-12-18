# 发布 Windows 便携更新

从旧版本首次升级需要手动完整解压。把程序放在当前用户可写的目录，game-launcher-nsh.exe、nsh 文件夹、dxcompiler.dll 与另外两个 EXE 保持相对位置，更新时会整组替换。正式发布和 RC 内置同一公钥，只自动安装 GitHub Latest 提供的更高稳定版。普通本地构建和 Debug 不启用更新。可在「设置 → 关于与更新」关闭自动检查、手动检查或打开发布页。

从 0.4.0 及更早的 Tauri 桌面端升级到 nsh 新壳需要手动完整解压一次（解压 0.5.1 或更新版本即可）：0.5.0 及更早的更新器按内置的固定文件清单和数量校验压缩包，会拒绝新布局（保留原版本）。把新 ZIP 解压到可写目录即可，库数据目录不变（%LOCALAPPDATA%\GameLauncherPrototype，或用 `GAME_LAUNCHER_DATA_DIR` 指定）。沿用同一签名、便携 ZIP 与 trial/commit 回滚协议。从 0.5.1 起，更新器不再限制压缩包的文件清单或数量，按压缩包中的全部文件整体替换（只要求包含桌面外壳、CLI 和更新器三个程序），后续版本增删文件也能自动更新。0.5.1 的发布包漏掉了 `nsh/assets`（界面图标），装过 0.5.1 的机器会出现图标缺失；之后包含 `nsh/assets` 的版本更新时会自动补齐。

## 首次配置

在受信任的 Windows x64 机器上准备 Git、nsh CLI、Rust MSVC、Visual Studio C++ 生成工具和 PowerShell 7。在仓库根目录执行以下命令。

```powershell
.\scripts\setup_publish.ps1 -Import
```

脚本检查工具链，缺少 GitHub CLI 时通过 winget 安装，引导登录 github.com 并检查对 lijie/GameLauncher 的写权限。配置和发布脚本都会查找已安装的 gh.exe，无需重启 PowerShell。粘贴原来备份的 Base64 ECDSA P-256 CNG 私钥，输入不会回显。密钥通过 Windows DPAPI 加密保存在 `%LOCALAPPDATA%\GameLauncher\publish-key.dpapi`，仅供本机当前用户使用。核对输出公钥和上次使用的公钥。可预设环境变量 `LAUNCHER_UPDATE_PUBLIC_KEY` 强制匹配。

直接运行 `.\scripts\setup_publish.ps1` 可复查配置。仅首次建立信任或明确接受旧客户端无法自动更新时才选 `-Generate`，需要输入 GENERATE。替换本机密钥还需输入 REPLACE。GitHub Secret 无法用于取回原私钥。请单独保留加密离线备份。

## 跨机器备份和恢复

在 Windows PowerShell 7.2 或更高版本的 pwsh 中，从仓库根目录运行。以下示例将文件写入当前用户主目录，也可指定移动硬盘路径。请使用密码管理器生成并单独保存至少 16 个字符的随机密码。密码和私钥都无需写入命令行。

```powershell
.\scripts\backup_publish_key.ps1 -Output "$HOME\publish-key.backup"
.\scripts\restore_publish_key.ps1 -InputFile "$HOME\publish-key.backup" -VerifyOnly
```

备份脚本要求输入两次密码，自动解密并比较原始私钥后才保存，拒绝覆盖已有文件。请把加密备份复制到另一台设备，另存一份可信的公钥用于核对。仅保存在本机无法防止磁盘损坏。遗失密码后，若原机器仍能读取密钥，可用新密码另做备份。

在新机器上将备份放入用户主目录。先用 `-VerifyOnly` 核对完整公钥与原机一致，再执行以下命令。也可以事先设置 `$env:LAUNCHER_UPDATE_PUBLIC_KEY` 强制核对。

```powershell
.\scripts\restore_publish_key.ps1 -InputFile "$HOME\publish-key.backup"
.\scripts\setup_publish.ps1
```

恢复时使用新机器当前用户的 DPAPI 重新加密。已有本地密钥时必须输入 REPLACE 才会覆盖。之后运行配置脚本登录 GitHub，沿用恢复的密钥。不要再次使用 `-Generate`。

备份格式 GLK1 采用 PBKDF2-HMAC-SHA256（600,000 次迭代、16 字节随机盐）派生 AES-256-GCM 密钥，每份备份使用独立的 12 字节随机 nonce 和 16 字节认证标签。运行 `.\scripts\test_publish_key.ps1` 可用临时密钥测试恢复和错误处理。

## 每次发布

### 自动递增正式版本

在仓库根目录使用 PowerShell 7。以 1.2.3 为例，正式发布命令任选一条。

```powershell
.\scripts\publish.ps1 -Bump patch -DryRun  # 试构建 1.2.4，不提交、不推送、不发布
.\scripts\publish.ps1 -Bump patch          # 1.2.4
.\scripts\publish.ps1 -Bump minor          # 1.3.0
.\scripts\publish.ps1 -Bump major          # 2.0.0
```

`-Bump` 只读取 HEAD 中的正式版本。正式执行前请提交或暂存到 stash，确认当前分支上尚未推送的提交都可以公开。脚本在临时工作树中同步并提交六个版本文件，构建、测试和签名成功后快进当前分支，推送到 origin 同名分支并直接发布。推送会包含该分支之前未推送的提交。

如果当前分支已更新但推送失败，先按报错提示补推。推送成功后若发布中断，用 `.\scripts\publish.ps1 HEAD` 或日志中的版本提交哈希重试，勿再次传入 `-Bump`。RC 版本及转正式版请手动指定版本。

### 手动指定版本或重试

1. 修改根 Cargo.toml 的版本，例如 0.2.0-rc.1 或 0.2.0。运行 `./scripts/sync_version.ps1`，检查并一起提交根 Cargo.toml、Cargo.lock、desktop/nsh.json、desktop/nsh.lock 以及 desktop/ext/desktop-native 的 Cargo.toml 和 Cargo.lock。将提交推到 origin 分支，首次使用请确保默认分支已包含手动触发的工作流。
2. 在仓库根目录选择一条命令运行。正式发布无需二次确认，省略 `-Bump` 时不会推送本地分支。只从审核过的提交和可信的本地发布脚本构建。

```powershell
.\scripts\publish.ps1 HEAD -DryRun
.\scripts\publish.ps1 HEAD
.\scripts\publish.ps1 a1b2c3d
```

脚本固定提交哈希，在临时 worktree 内同步版本、构建 Windows x64 ZIP 并运行工作区测试，测试通过后签名。当前工作区可以有未提交的修改。目标提交须包含构建和版本同步脚本。DryRun 跳过 GitHub 检查与发布，缺少本地密钥时用一次性测试密钥，输出到 `target/releases/dry-run/v<版本>/`，请勿分发。依赖安装仍可能联网。

正式产物和 publish.log 保存在 `target/releases/v<版本>/`。正式版须高于 Latest，RC 标为预发布且不更新 Latest。脚本生成发布说明，先创建草稿，核对 ZIP、同名 .sig 和 latest.json 上传完毕后公开。中断后可重跑同一提交，重新构建并替换同一草稿的三份附件。不要让多台机器同时发布同一版本。已公开版本、指向其他提交的标签或不匹配的草稿会被拒绝。

签名覆盖 UTF-8 编码的 `GameLauncher/windows-x64/<版本号>`、一个 LF 及完整 ZIP 字节。客户端按固定仓库和版本推导下载地址。发布后用已安装上个正式版的隔离账户检查启动、升级、重启和游戏库。

## 手动 Actions 备用流程

推送标签不再触发发布。在 Actions 中手动运行 Windows portable release，选择包含本工作流和脚本的可信分支，按所选提交的版本发布。仓库管理员可在可信机器上用同一密钥配置 Actions。以下命令不会打印私钥。

```powershell
. ./scripts/publish_common.ps1
$private = Read-SigningKey
$public = Get-PublicKey $private
gh variable set LAUNCHER_UPDATE_PUBLIC_KEY --body $public --repo lijie/GameLauncher
$private | gh secret set LAUNCHER_UPDATE_PRIVATE_KEY --repo lijie/GameLauncher
Remove-Variable private
```

禁止将私钥写入仓库、构建产物或日志。限制 v* 标签的创建权限，仅从审核过的提交发布。已有客户端只信任原公钥，直接换密钥会导致它们无法更新。更新包签名不提供 Windows Authenticode 发布者身份。

## 本地复验

运行 `.\scripts\test_publish.ps1` 测试 DPAPI、版本检查和模拟 GitHub 发布，测试不会连接 GitHub。

在 Windows 上于独立 PowerShell 进程中运行 `pwsh -File scripts/test_update.ps1`。脚本使用一次性密钥和 target 下的独立游戏库，在临时副本中依次构建两个 nsh 便携包，直接向更新器提供测试包并执行一次完整升级。它不访问线上发布接口。不要分发测试产物。

## 排障

数据目录默认在 %LOCALAPPDATA%\GameLauncherPrototype。检查和安装错误分别记录在 update-check.log 和 update-error.log。update-blocked 记录试启动失败的版本。发布版本号更高的修正版可恢复自动更新。出现文件占用时关闭其他启动器，等待游玩会话结束。无法写入时将程序移至可写目录。

升级阶段请勿切断电源。若更新器本身被中止，保留 .launcher-update-* 暂存目录，先备份数据目录，再核对 previous 文件并恢复匹配版本。回滚只覆盖启动验证期间的失败，不会撤销验证通过后发生的同步。
