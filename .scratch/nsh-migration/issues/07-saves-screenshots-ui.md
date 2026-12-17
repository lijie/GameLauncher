# 07 存档与截图界面

Status: needs-triage
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

迁移 `desktop/src/main.rs` 中存档/截图相关命令与 `ui/screenshots.ts`：

- 存档状态、云目录配置与同步、关联游戏、版本列表、快照/恢复并启动、旧版文件夹导入。
- 截图设置、打开截图文件夹。
- 存档弹窗与截图页签的 TSX 重写。

## 验收

- [ ] 存档相关命令（`save_*`、`drive_*`、`link_game`）全部可从 TSX 调用。
- [ ] 存档弹窗与截图设置界面可用，行为与 Tauri 版一致。
