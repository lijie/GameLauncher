# 02 运行目录、全局锁与进程生命周期

Status: ready-for-agent
Type: implementation
Blocked by: 01

[需求规格](../spec.md) · 决策 4、8、10、11

## 范围

每次运行建 `data_dir()/agent-runs/<时间戳>-<游戏id>/`，写入 `prompt.md`，把子进程 stdout 与 stderr 落到 `agent.log`。用 Job Object 管住整棵进程树，取消与超时时整棵杀掉；`CREATE_NO_WINDOW`；默认超时 20 分钟、可配；运行目录锁文件保证全局一次一个（CLI 与 GUI 共用），并能在上次进程异常退出后回收陈旧锁。

运行期间不打开数据库连接。启动时清理超过 10 次或 7 天的旧运行目录。

## 验收

- [ ] 成功、失败、取消、超时四种结束路径都留下完整的运行目录与日志。
- [ ] 取消后 Job Object 内的子孙进程全部退出，`tasklist` 无残留。
- [ ] 第二次运行在第一次未结束时被拒绝，给出可读原因；陈旧锁可回收。
- [ ] 超过 10 次或 7 天的目录在启动时删除，保留期内一个不动。
- [ ] 运行全程不持有 `Library` 连接；并发读库命令不受影响。
- [ ] 用假 Agent（见 06）验证超时与取消的耗时与返回码。

## Comments

- 来自 01：`agent_run::invocation` 按 2008 年后 MSVC C 运行库规则拆分，`&`、`|`、`>`、`%VAR%` 保持原样，但这只对 `.exe` 成立。「检测安装位置」会建议 npm 的 `codex.cmd` 等 `.cmd` 垫片，Windows 会经 `cmd.exe` 运行它们：Rust `Command` 会转义参数（无法安全转义时报错），但 `%VAR%` 展开等 cmd 语义仍然生效。拉起进程时请决定：优先提示 `.exe`、对 `.cmd` 目标在运行前的命令行预览里标明，或拒绝含 `%` 的参数。
