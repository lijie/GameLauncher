# 发布 Windows 便携更新

从旧版本首次升级需要手动完整解压。把程序放在当前用户可写的目录，三个 EXE 保持同级。正式发布和 RC 内置同一公钥，只自动安装 GitHub Latest 提供的更高稳定版。普通本地构建和 Debug 不启用更新。可在「更多 → 关于与更新」关闭自动检查、手动检查或打开发布页。

## 首次配置

在受信任的 Windows 机器上使用 PowerShell 7 生成一次 P-256 密钥。以下命令只将密钥保留在变量中。

```powershell
$key = [Security.Cryptography.ECDsaCng]::new(256)
$public = [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
$private = [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob))
$key.Dispose()
```

将私钥加密离线备份。用已登录且有仓库管理权限的 GitHub CLI 从仓库根目录配置公钥变量和私钥 Secret。

```powershell
gh variable set LAUNCHER_UPDATE_PUBLIC_KEY --body $public --repo lijie/GameLauncher
$private | gh secret set LAUNCHER_UPDATE_PRIVATE_KEY --repo lijie/GameLauncher
Remove-Variable private
```

禁止将私钥写入仓库、构建产物或日志。限制 v* 标签的创建权限，仅从审核过的提交发布。已有客户端只信任原公钥，直接换密钥会导致它们无法更新。更新包签名不提供 Windows Authenticode 发布者身份。

## 每次发布

1. 修改根 Cargo.toml 的版本，例如 0.2.0-rc.1 或 0.2.0。运行 `./scripts/sync_version.ps1`，检查并一起提交两个 Cargo 清单、Cargo.lock 和 Tauri 配置。
2. 完成本地测试。推送相同版本的 v 前缀标签会触发公开发布。仅在版本高于当前 Latest 时发布正式版。
3. Actions 在 Windows 构建并测试，校验公私钥，生成带版本号的 ZIP、同名 .sig 和 latest.json。签名覆盖 UTF-8 编码的 `GameLauncher/windows-x64/<版本号>`、一个 LF 及完整 ZIP 字节。客户端按固定仓库和版本推导下载地址。RC 标记为预发布。
4. 用已安装上个正式版的隔离账户检查启动、升级、重启和游戏库。首次正式发布前 Latest 可能返回 404。

## 本地复验

在 Windows 上先运行 `npm run build`，再在独立 PowerShell 进程中运行 `pwsh -File scripts/test_update.ps1`。脚本使用一次性密钥和 target 下的独立游戏库，依次构建两个 Release，直接向更新器提供测试包。它不访问线上发布接口。不要分发测试产物。

## 排障

数据目录默认在 %LOCALAPPDATA%\GameLauncherPrototype。检查和安装错误分别记录在 update-check.log 和 update-error.log。update-blocked 记录试启动失败的版本。发布版本号更高的修正版可恢复自动更新。出现文件占用时关闭其他启动器，等待游玩会话结束。无法写入时将程序移至可写目录。

升级阶段请勿切断电源。若更新器本身被中止，保留 .launcher-update-* 暂存目录，先备份数据目录，再核对 previous 文件并恢复匹配版本。回滚只覆盖启动验证期间的失败，不会撤销验证通过后发生的同步。
