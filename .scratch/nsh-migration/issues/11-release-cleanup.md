# 11 发布脚本与旧壳清理

Status: needs-triage
Type: implementation
Blocked by: 03, 04, 05, 06, 07, 08, 09, 10

[需求规格](../spec.md) · 决策 6、7

## 范围

- 版本同步脚本覆盖 `desktop-nsh/nsh.json`（及 nshm crate 版本）。
- 发布脚本构建 nsh 产物（`nsh package`/发布 ZIP）并替换旧 Tauri 构建步骤。
- 删除 `desktop/`、`ui/`、`package.json`/`node_modules` 相关前端依赖及 Tauri 配置；`desktop-nsh/` 改名为 `desktop/`。
- 清理 `Cargo.toml` workspace 成员、`CLAUDE.md` 中的构建说明。

## 验收

- [ ] `scripts/publish.ps1` 能构建并产出新的便携 ZIP 与签名。
- [ ] 仓库中不再有 Tauri/React 残留依赖，构建测试全部通过。
- [ ] 新目录名为 `desktop/`。
