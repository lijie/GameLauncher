# 08 封面、日志与更新界面

Status: needs-triage
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

- 在线封面：迁移 `desktop/src/online_covers.rs`（5 个命令）与 `ui/online-covers.ts`；HTTPS 封面图加载、缓存、灯光/模糊（硬约束 4）。
- 日志：`logs.rs`（4 个命令）与日志级别设置、打开日志目录。
- 更新界面：`ui/updates.ts` 的「关于与更新」页（自动检查开关、手动检查、进度、立即安装、打开发布页）；底层更新逻辑见 10。

## 验收

- [ ] 可从 SteamGridDB 等域名加载封面图并缓存（硬约束 4）。
- [ ] 日志级别可设置，能打开日志。
- [ ] 更新界面可检查更新、显示进度并触发安装。
