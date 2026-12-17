# 12 验收

Status: needs-triage
Type: implementation
Blocked by: 04, 05, 06, 07, 08, 09, 10, 11

[需求规格](../spec.md) · 全部硬约束

## 范围

用假工具/假 Agent 对主窗口、速查悬浮窗、导入、启动、存档、截图、更新等流程做端到端验收，对照旧 Tauri 版功能清单逐项勾选；记录与旧版的已知差异。

## 验收

- [ ] 全部硬约束 1–5 在 Windows 上手工验证通过。
- [ ] `nsh test desktop-nsh` 与 `cargo test --locked --workspace` 全部通过。
- [ ] 现有 `.scratch/*` 规格中的用户流程在新壳上可走通。
