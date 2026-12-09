# 01: 跑通 Windows 技术原型

**What to build:** 在 Windows 11 x64 上用 Rust、Tauri 2 和 TypeScript 跑通可操作的封面网格、独立 CLI 和真实游戏的后台计时，用实测结果决定是否采用这套技术栈。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 在用户的 Windows 电脑上用 200 条带封面的游戏条目测试，记录从启动到游戏库可操作的耗时，对照 2 秒目标。
- [ ] GUI 关闭时，CLI 能启动真实游戏，并在确认启动成功后立即返回终端。
- [ ] 关闭 GUI 后继续记录游戏时长，游戏退出后可查询会话结果，负责计时的后台进程也退出。
- [ ] 记录关窗后后台计时进程的 CPU 和内存基线，以及根据测量结果得出的选型结论。

[项目规格](../spec.md)
