# 10 自更新命令层迁入 nshm

Status: needs-triage
Type: implementation
Blocked by: 01, 08

[需求规格](../spec.md) · 决策 4

## 范围

复用现有 `game_launcher::update` 与 `game-launcher-updater.exe`（不改签名/校验/回滚协议），把 `desktop/src/updates.rs` 的 5 个命令（`update_start`、`check_update`、`update_progress`、`install_update`、`release_page`）迁到 nshm，并把 `--update-trial` 启动路径接入新壳。

## 验收

- [ ] 检查更新、下载、安装、重启可用，trial/commit 回滚逻辑与现版本一致（硬约束 5）。
- [ ] 便携 ZIP 布局中的文件清单 `FILES` 更新为新壳产物。
- [ ] 从上一版本升级到新壳的路径有测试或手工验证记录。
