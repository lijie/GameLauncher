# 05 金手指界面

Status: needs-triage
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

迁移 `desktop/src/cheats.rs`（28 个命令）与 `ui/cheats.tsx`、`cheat-import*.tsx`、`cheat-prompts*`、`cheat-tools.tsx`、`cheat-library.ts`：

- 金手指目录/版本/资源查看、检查与编辑。
- 导入/导出、信任评审（本机信任的确认/撤销）、检查工具、偏好设置。
- 金手指启动计划、历史、打开工具。
- 提示词模板生成与复制（`docs/prompts/`）。

## 验收

- [ ] cheats 相关命令全部可从 TSX 调用（nshm 导出）。
- [ ] 库、导入/导出、提示词、工具与信任流程可用。
- [ ] 可复用的纯 TS 逻辑（`cheat-library.ts` 等）迁入 TSX 侧并有测试。
