# 02: 手动添加并查看游戏条目

**What to build:** 可以在 GUI 或独立 CLI 中手动添加游戏条目并配置本机安装，打开任一入口都能看到同一份本机游戏库。

**Blocked by:** [01 · 跑通 Windows 技术原型](01-validate-windows-prototype.md)

**Status:** ready-for-agent

- [ ] GUI 和 CLI 都能添加条目，选择用于直接启动的 `.exe`，并可选填启动参数和工作目录。
- [ ] 从 CLI 添加的条目在 GUI 可见，从 GUI 添加的条目也能通过 CLI 查询。重开应用后仍可查看这些条目。
- [ ] 在断网且未授权 Google 的情况下，两个入口都能添加并查看保存于本机 SQLite 的条目。
- [ ] 缺少封面时，GUI 仍以游戏名显示该条目。

[项目规格](../spec.md)
