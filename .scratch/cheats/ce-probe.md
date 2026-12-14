# 阶段 00 · CE 集成验证记录

[工单 01](issues/01-ce-probe.md) · [任务地图](map.md)

## 游玩会话基线

2026-12-14，Windows x64 10.0.26200，当前令牌为中等完整性（S-1-16-8192）。按 [ADR 0001](../../docs/adr/0001-track-play-sessions-in-background.md)，用 Debug CLI 启动 Windows PowerShell 模拟游戏。另一个独立 PowerShell 只休眠，用来观察退出顺序。两者均自行退出。无真实游戏、存档或同步配置。这里测的是现有后台计时，未接入工具编排。

| 顺序 | 检查点与预期 | 实测 |
|---|---|---|
| 工具先退 | 2 秒时工具已退，会话仍活跃。5 秒时游戏已退 | 工具 26740 已退，游戏 32604 仍 active，随后 completed，累计 4376 ms |
| 游戏先退 | 5 秒时游戏计时已结束，工具退出后累计不变 | 游戏 31536 已 completed，工具 42156 仍在，退出前后均为 4334 ms |
| 短时启动器 | 登记直接启动的父进程，检查其退出后是否跟踪子进程 | 2 秒时父进程 41240 已 completed，累计 845 ms，子进程 18508 仍在。若子进程才是游戏会少计 |

三个会话各一条，退出码均为 0。应优先配置实际游戏 EXE。短时进程返回成功无法证明表已打开，也无法证明后续窗口归本次会话所有。

### 复现记录

从仓库根目录在独立 PowerShell 7 终端执行下列记录，结束后关闭该终端。每次生成新的本地测试库。按上表核对状态和累计值，PID 和耗时会变化。若系统启动较慢，需延长休眠间隔再观察。

```powershell
$ErrorActionPreference = 'Stop'
$cli = (Resolve-Path target/debug/game-launcher.exe).Path
$ps = "$env:SystemRoot/System32/WindowsPowerShell/v1.0/powershell.exe"
$root = New-Item -ItemType Directory -Path ".local/ce-$([guid]::NewGuid())"
$env:GAME_LAUNCHER_DATA_DIR = $root.FullName
$root.FullName
Set-Content -LiteralPath "$root/测试 A.ct" -Value '<CheatTable><CheatEntries/></CheatTable>' -Encoding utf8
Get-FileHash -LiteralPath "$root/测试 A.ct" | Format-List Hash
foreach ($seconds in 1,8,0) {
    $body = 'Start-Sleep -Seconds 4'
    if ($seconds -eq 0) {
        $body = 'Start-Process powershell.exe -WindowStyle Hidden -ArgumentList "-NoProfile -Command Start-Sleep 6" -PassThru | Select-Object -ExpandProperty Id | Set-Content child.txt'
    }
    $game = & $cli add "Probe $seconds" $ps --cwd $root.FullName --arg=-NoProfile --arg=-Command "--arg=$body" | ConvertFrom-Json
    & $cli launch $game.id
    if ($seconds) {
        $tool = Start-Process $ps -WindowStyle Hidden -ArgumentList "-NoProfile -Command Start-Sleep $seconds" -PassThru
        Start-Sleep -Seconds 2
        "tool $($tool.Id) exited=$($tool.HasExited)"
        & $cli sessions $game.id
        Start-Sleep -Seconds 3
        "tool exited=$($tool.HasExited)"
    } else {
        Start-Sleep -Seconds 2
        Get-Process -Id (Get-Content "$root/child.txt") | Select-Object Id,ProcessName | Format-List
    }
    & $cli sessions $game.id
    & $cli stats $game.id
    if ($seconds -eq 8) { $tool.WaitForExit(); & $cli stats $game.id }
}
```

失败对照可执行 `cargo test --locked --test cli an_unlaunchable_game_creates_no_play_session`，无效游戏路径应启动失败、会话为空、累计为零。该用例在本次全量测试中通过。

## 本机 CE 探测

安装前，Program Files、卸载记录、PATH、HKCR\.ct 和进程列表未命中。用户安装后重新检测，PATH 仍无匹配。以下结果只适用于本机这次安装。

| 检查 | 实测 | 后续处理 |
|---|---|---|
| HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Cheat Engine_is1 | DisplayName 为 Cheat Engine 7.7，InstallLocation 为 `C:\Program Files\Cheat Engine\`，DisplayVersion 未提供 | 同时查 HKCU 和 32 位视图。无候选时提供手选与官网入口 |
| HKCR\.ct → CheatEngine\shell\open\command | `"C:\Program Files\Cheat Engine\Cheat Engine.exe" "%1"` | 仅作路径线索，手选后复核文件，不能直接执行任意关联命令 |
| EXE 文件属性 | 关联入口 6.3.0.0，i386、x86_64、x86_64-SSE4-AVX2 均为 7.7.0.10621 | 区分入口和引擎版本。无法确认引擎时显示未知 |
| 权限 | 上述四个 EXE 清单均为 asInvoker，调用方中等完整性。未测量目标令牌 | 不推断同权、跨权限控制或 UAC 成功 |

### Windows 复测矩阵

使用上面的测试目录。A 为 `测试 A.ct`，B 为同内容的 `Probe B.ct`，UTF-8 无 BOM，CRLF 结尾，A 的 SHA-256 为 `8E874810DDD628D19173F55AC82146BD8249DB081B95DDB13C448AF23494C134`。下表的命令行测试用 Start-Process，将 CT 绝对路径作为单个带引号参数，-PassThru 记录入口 PID，4 秒后比较 Get-Process 和 Win32_Process。首次探测使用 Hidden。请在隔离环境进行窗口复测，不触碰个人实例、进程列表中的游戏或任何存档。

| 场景与操作 | 预期观察 | 实测与限制 |
|---|---|---|
| 无 CE 时通过关联入口传 A | 记录入口与实际引擎，核对打开文件 | 入口 47348 在 4 秒内退出，返回 0，出现 AVX2 引擎 14772，之后未再观察到。退出原因和加载结果未知 |
| 无 CE 时直接给 cheatengine-x86_64.exe 传 A | 新实例收到含空格和中文的完整路径 | 28860 在 10 秒后仍存活，命令行含 A。窗口标题为空，不能证明已加载 |
| 保留 28860，再给同一 EXE 传 B | 比较新旧 PID、窗口和文件名，检查是否复用 | 4 秒时 28860 与 32380 并存，各自命令行含 A、B。未观察到立即复用，不能据此保证两个独立可关闭窗口 |
| 不同权限 | 在隔离机由操作者分别以普通权限和较高权限打开测试实例，普通启动器请求 B，另测取消授权 | 未验证。预期取消后游戏仍可继续，保留系统授权，不能静默提权或关闭高权限实例 |
| 脚本提示 | 按下方对照构造 E.ct，直接传给 x64 引擎。分别选择 Yes 和 No | 用户确认两种选择都能进入 CE 主界面。提示原文未记录 |
| 正常退出 | 仅对明确由测试创建的可见实例修改空表注释，点关闭后先取消，再由操作者决定是否放弃测试修改 | 未验证。预期保留未保存提示，取消后窗口仍在。不得按进程名清理 |
| 手动回退 | 在 CE 主界面通过文件菜单打开 D.ct | 用户确认 D.ct 可正常手动打开。启动器内的失败引导留待后续集成验证 |

### 可见窗口对照

用户同意后，直接启动 x64 版本，改用 Normal。C.ct 在 A 的结束标签前增加 `<LuaScript>-- prompt only</LuaScript>`。首次分别传 A、C，PID 12912 在 4 秒时仍存在，37224 在 4 秒内退出，随后两者均不在进程列表。用户看到短暂报错，疑似包含 buffer，未核实原文和对应文件。

第二轮显式使用 EXE 所在目录为工作目录。D.ct 内容如下（UTF-8 无 BOM，CRLF，含末尾换行，142 字节）。E.ct 在最后一行前增加一行 `  <LuaScript>-- prompt only</LuaScript>`，仅含注释。每次用同一引擎传单个完整路径，无参数组省略参数。

```xml
<?xml version="1.0" encoding="utf-8"?>
<CheatTable CheatEngineTableVersion="45">
  <CheatEntries/>
  <UserdefinedSymbols/>
</CheatTable>
```

| 对照 | 观察结果 |
|---|---|
| 无参数 | 8.5 秒后 PID 30140，标题 Cheat Engine，句柄 396878 |
| 保留上述窗口，传 D | 8.5 秒后 PID 18312，标题 Cheat Engine，句柄 724776。两个窗口并存，未立即复用 |
| 再传 A | 8 秒后 PID 41632 无主窗口句柄 |
| 传 E | 6.5 秒时 PID 47960 无主窗口句柄，30140 和 18312 已退出。用户随后确认 E.ct 正常打开，点击 Yes 后直接进入 CE 主界面 |

用户另行确认拒绝 E.ct 的脚本请求后也能进入主界面。样本仅含注释，未验证任何脚本效果。后续集成应保留提示，由玩家逐次决定，不能根据 PID、窗口句柄或这次选择自动授信。

用户同意以下两项不阻塞阶段 00 结票。跨权限行为留给 [07](issues/07-tools.md) 验证，修改后关闭是否提示保存留给 [08](issues/08-session.md) 验证。两项均未计为通过。

保持工作目录相同时，A 与 D 的初始表现仍不同。文件名、内容、长度都不同，无法判定报错根因。不能把空标题当作已退出，或把通用标题当作已加载。复测优先用 D，保留 A 为异常样本。未强杀进程或关闭用户窗口。

### 后续自动化清单

- [07](issues/07-tools.md) 覆盖未安装、过期路径、手选覆盖、关联入口与实际版本不同、空格和中文路径、拒绝授权。发现路径不授予本机信任。
- [08](issues/08-session.md) 用测试进程复现入口秒退、既有实例、独立实例、启动失败和取消关闭。分开记录请求、文件加载证据和实例归属。归属不明时保留实例，禁止强杀。
- [08](issues/08-session.md) 重跑两种退出顺序，加上 GUI 退出、截图归属、延迟取消和存档同步。短时启动器需要单独验证实际游戏进程，不能用工具寿命代替。
- [10](issues/10-launch.md) 在恢复点和本机信任通过前维持手动路径。不同权限、脚本与未保存对话框保留 Windows 人工验收。
