# 05 金手指界面

Status: resolved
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

- [x] cheats 相关命令全部可从 TSX 调用（nshm 导出）。
- [x] 库、导入/导出、提示词、工具与信任流程可用。
- [x] 可复用的纯 TS 逻辑（`cheat-library.ts` 等）迁入 TSX 侧并有测试。

## Answer

- 原生导出：`ext/desktop-native/src/cheats.rs` 把 `desktop/src/cheats.rs` 的 28 个命令全部移到 `Desktop` 上（`cheatCatalog`、`cheatPrompts`、`changeCheat`、`inspectCheat`、`cheatEngineStatus`、`chooseCheatEngine`、`openCheatEngineSite`、`reviewCheatTrust`、`confirmCheatTrust`、`revokeCheatTrust`、`checkCheatTool`、`cheatPlan`、`setCheatPreference`、`openCheatTool`、`cheatHistory`、`previewCheat`、`importCheat`、`exportCheats`、`importCheatExport`、`agentSettings`、`saveAgentSettings`、`detectAgents`、`agentPrepare`、`agentView`、`agentStart`、`agentCancel`、`agentDiscard`、`agentOpen`）。复杂载荷以 JSON 值跨边界，形状与旧 Tauri 命令一致（含 `compatibility` 的 `verifiedAt`）；`choosePath` 增加 `cheat_file`/`cheat_folder`/`cheat_engine`/`cheat_export`/`cheat_migration`。单元测试覆盖目录/兼容性/预览/导入/导出/变更 JSON 形状与提示词填充。
- 纯 TS 逻辑：`src/cheat-library.ts`、`src/cheat-import.ts`（新增 `fileUriToPath`）、`src/cheat-prompts.ts` 从 `ui/` 迁入；`src/cheat-library.test.ts`、`cheat-import.test.ts`、`cheat-prompts.test.ts` 由 `tests/*.mjs` 改写为 `nsh/test`。
- 界面：`src/cheats.tsx`（`CheatsPage`：搜索/筛选/分组、候选项、版本历史与默认、兼容性标记、文本秘籍查看/编辑、来源与关联、导出/删除、收藏作者、回收站、检查更新、迁移导入/导出）、`src/cheat-import-ui.tsx`（导入器：文件/目录/链接/拖放、入口选择、预览与修订、确认导入；文本编辑器与批量编辑）、`src/cheat-prompts-ui.tsx`（模板字段、预览与复制）、`src/cheat-tools.tsx`（CE 设置、Trainer 启动顺序、信任评审/确认/撤销、运行前检查）、`src/cheat-ui.tsx`/`cheat-clipboard.ts`/`cheats-api.ts`。`shell.tsx` 接入金手指页；库页的「更多」菜单加入管理金手指、本次(正常/金手指)启动、运行中打开、始终使用金手指（本机），详情显示「始终使用」提示（仅在可启动时），游戏卡片显示金手指摘要 `✦` 角标，游玩记录弹窗显示「已打开金手指」，`tool_blocked` 弹窗可「修复」跳到对应游戏的金手指页。`nativeLibraryApi` 与 `cheats-api` 共用 `desktop-client.ts` 的单个 `Desktop`。
- nsh 会在目录刷新时重新调用子组件：折叠区、导入器队列/预览、校验结果、信任评审/检查结果、文本编辑开关都提升到组件外保存（`cheat-ui.tsx` 的 `openSections`、`CheatsPage` 持有的 `ImporterState`，以及 `inspectStatus`/`editingTextIds`/`toolReviews`/`toolStatuses` 信号表）；`StatusLine`、`Pending`、`Candidates` 用 `<If>` 保持响应；回收站保留天数在 1–3650 之外时禁用保存。
- 测试：`nsh test` 72 passed（含 Rust 9、纯 TS 26、`cheats.test.tsx` 10 个用例：目录/筛选/聚焦、版本默认与兼容性、信任/工具检查/启动顺序、导入预览与确认、提示词复制、作者与回收站、CE 设置与导出、迁移包导入、说明编辑与删除、新建文本秘籍；`library.test.tsx` 18 个用例含金手指计划/历史/修复/卡片角标）。`nsh check` 通过；`npm run build`、`cargo build --locked --workspace` 通过（`target/debug/game-launcher-desktop.exe`）。
- 未纳入本票据：`ui/agent-run.ts`、`ui/agent-run-ui.tsx` 的界面（`AgentSettings`、`RunPanel`、`useRun`、代跑面板与提示词「运行…」）留给 09；金手指速查按钮与 `reference_open` 留给 06；旧 `ui/` 与 `desktop/` 仍保留到 11。
- 已知：`cheats.rs` 的 `openCheatEngineSite` 改用 `rundll32 url.dll,FileProtocolHandler` 打开官网，无法感知浏览器启动失败（只在 rundll32 无法启动时报错）；`CheatEngine.site` 字段未暴露给 TSX（旧界面也未使用）。

