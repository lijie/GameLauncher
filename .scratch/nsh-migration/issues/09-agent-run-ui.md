# 09 Agent 代跑界面

Status: resolved
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

迁移 `desktop/src/agent_run` 相关 8 个命令与 `ui/agent-run.ts`、`ui/agent-run-ui.tsx`：

- 设置/保存命令模板、探测 Agent、准备运行、查看运行摘要面板、开始/取消/丢弃、打开运行目录。
- 复用 core 的 `game_launcher::agent_run` 逻辑。

## 验收

- [x] 可配置并探测 Agent 命令模板。
- [x] 可发起、取消一次运行并查看摘要（返回码、耗时、日志尾部）。

## Answer

- 纯 TS：`src/agent-run.ts` 从 `ui/agent-run.ts` 迁入（`phaseLabel`、`busyGame`、`importSource`、`viewForGame`、`canRun`/`canPrepare`/`canCancel`/`canOpen`、`summaryText`、`hasBody`、`duration`）；`tests/agent-run.mjs` 改写为 `src/agent-run.test.ts`（11 个 `nsh/test` 用例）。
- 原生接口：`cheats-api.ts` 的 `CheatsApi` 增加 `agentSettings`、`saveAgentSettings`、`detectAgents`、`agentPrepare`、`agentView`、`agentStart`、`agentCancel`、`agentDiscard`、`agentOpen`，转发到 `Desktop` 上已有的 nshm 导出（05 已迁入，复用 `game_launcher::agent_run` 与 `agent::session`）。
- 界面：`src/agent-run-ui.tsx` 提供 `AgentSettings`（模板输入/保存/示例提示/检测安装位置/填入建议）、`createRunState`（读取与运行中 700ms 轮询、页面持有以便运行期间禁用该游戏导入）、`RunPanel`（准备/运行/取消/打开目录/复制摘要/带入导入预览/清除摘要、命令行、结果、校验错误、日志尾部）。
- 接入 `src/cheats.tsx`：全部游戏视图显示 Agent 模板设置；聚焦游戏显示「代跑」按钮与面板，打开面板时自动准备；运行中的游戏禁用「导入」；提示词面板「运行…」打开代跑面板；校验通过的资源包通过 `Importer` 的 `initial` 直接进入导入预览。
- nsh 反应式注意点：`If` 的函数子节点只调用一次、访问器保持最新，面板内容不再缓存视图快照；带 `>> text:` 断言的文本使用 `View testID` 包裹。
- 测试：`test/fake-cheats.ts` 增加内存版 Agent 状态（模板、建议、准备/运行/取消/丢弃/打开）；`cheats.test.tsx` 新增 4 个用例（模板保存与探测填入、准备→运行→取消→复制摘要→丢弃、运行中仅禁用本游戏导入、校验通过的资源包带入导入预览），并在提示词用例验证「运行…」入口。`nsh test` 183 passed；`nsh check` 通过；`nsh package --target windows` 生成验收包。
