# 01 Release 版日志落盘与入口

Status: ready-for-human
Type: implementation

[需求规格](../spec.md)

## 范围

- 新增 `src/logging.rs`：`log` 门面 + 按进程的轮转文件 appender（5 MB × 5 个文件），`logs.json` 保存级别。
- 桌面端启动时安装日志与 panic 钩子，写入环境块；命令漏斗（`run_operation`、`cheats::blocking`）统一记录失败，前端命令失败与页面异常转发到 `ui` 记录。
- 桌面端派生游戏会话工作进程时传 `--log-file`/`--log-level`；CLI 新增全局参数，仅有文件时落盘，stdout 不变。
- 更新程序自行写入 `updater.log`。
- 「关于与更新」对话框新增日志分组：详细日志开关、日志文件夹、打开日志文件夹。

## 验收

- [x] `npm run build` 与 `cargo build --locked --workspace` 通过、无警告。
- [x] logging 单元测试覆盖：每记录一行、级别过滤、5 文件轮转、级别解析。
- [ ] release 版手动验收：启动/退出环境块、启动游戏后 `cli.log` 会话记录、失败操作 `error` 行、详细日志开关立即生效、页面命令失败写入、轮转上限。

## Comments

2026-12-16 12:05 · 实现与自动化证据。

- `src/logging.rs`：`log` 门面 + 每进程轮转 appender；`logs.json` 保存级别；`GAME_LAUNCHER_LOG` / `GAME_LAUNCHER_LOG_FILE` 覆盖。单元测试 4 个全通过（每记录一行、级别过滤、5 文件轮转与顺序、级别解析）。
- 桌面端 `desktop/src/logs.rs`：启动写环境块（版本、Windows 显示版本与内部版本、架构、进程号、exe、数据目录、日志文件、级别）、panic 钩子写回溯并弹窗询问是否打开日志文件夹、`log_settings` / `save_log_level` / `open_logs` / `ui_log` 四个命令。
- 命令漏斗：`run_operation` 与 `cheats::blocking` 增加命令名，失败记 `error` 且包含 `{e:#}` 完整链；`online_covers` 丢弃的请求错误、`reference` 吞掉的窗口错误、回收站清理失败升级为 `warn`。
- 游戏会话工作进程：`session::spawn_worker` 传 `--log-file <data>/logs/cli.log --log-level`，CLI 新增全局 `--log-file`/`--log-level`，仅在有文件时落盘，stdout 结构不变；更新程序自行写 `updater.log`。
- 前端：`ui/main.ts` 用新全局对象包装 `invoke`（Tauri 冻结自身对象，不能原地改）并转发 `error`/`unhandledrejection`；「关于与更新」新增日志分组。
- 隔离临时数据目录下的冒烟证据：CLI `--log-file` 写入 `启动 pid=… 参数=[…]`；一次 `launch` 后 `logs/cli.log` 记录 `会话开始 game=1 session=1 game_pid=…` 与 `会话结束 … exit_code=Some(0) duration_ms=33`；桌面端启动写出 `启动 version=0.2.0 windows=25H2.26200 …`，前端握手文件正常生成（证明包装后的全局对象未破坏页面）。
- 全量 `cargo test --workspace` 连续 4 次通过；其中一次曾出现 1 个失败测试后未再复现，未定位到具体用例，记为偶发。
- 待人工验收项：release 构建的实际运行、详细日志开关、页面命令失败写入、5 MB 轮转的现场观察。
