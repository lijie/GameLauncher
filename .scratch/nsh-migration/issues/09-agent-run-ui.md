# 09 Agent 代跑界面

Status: needs-triage
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

迁移 `desktop/src/agent_run` 相关 8 个命令与 `ui/agent-run.ts`、`ui/agent-run-ui.tsx`：

- 设置/保存命令模板、探测 Agent、准备运行、查看运行摘要面板、开始/取消/丢弃、打开运行目录。
- 复用 core 的 `game_launcher::agent_run` 逻辑。

## 验收

- [ ] 可配置并探测 Agent 命令模板。
- [ ] 可发起、取消一次运行并查看摘要（返回码、耗时、日志尾部）。
