# 14: 打包可复制的 Windows 发布版

**What to build:** 提供 PowerShell 脚本，构建 Windows x64 Release 并生成可复制到另一台电脑的 ZIP，便于验证存档接力。

**Status:** resolved

- [x] 一条命令构建前端、桌面端和 CLI，并输出带版本号的 ZIP。
- [x] ZIP 解压后可以直接运行，随包说明包含目标系统、运行时和存档接力设置。
- [x] 包内只有运行文件和说明，游戏库、存档和设备配置由各电脑独立保存。
- [x] 用解压后的程序验证 CLI 和桌面端可以运行。

## Answer

运行 `.scriptsuild_release.ps1` 会构建并打包到 `target/packages/GameLauncher-0.1.0-windows-x64.zip`。可通过 `-OutputDirectory` 指定其他位置。构建使用静态 C 运行库，GUI 使用目标机的 WebView2 Runtime。

已在当前 Windows 电脑从 ZIP 解压，检查两个 EXE 均为 x64，并通过解压后的 CLI 和桌面端验证同步目录配置、生成 ZIP、备份和恢复后启动。
