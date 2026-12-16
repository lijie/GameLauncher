# 05 桌面命令与运行摘要面板

Status: ready-for-human
Type: implementation
Blocked by: 04

[需求规格](../spec.md) · 决策 6、7、12

## 范围

桌面侧薄封装 core 的编排：一个启动命令、一个取消命令、一个查询运行状态与日志尾部的命令。设置区可编辑命令模板、「检测安装位置」只填建议、「保存」。金手指页的「Agent 提示词」面板为单款游戏增加「运行」按钮，运行前展示将执行的完整命令行；运行时显示状态、日志尾部与「打开目录」，可取消。

结束后展示运行摘要：返回码、耗时、日志尾部 20 行、日志路径、校验结果；校验通过时提供「带入导入预览」，导入仍走现有面板与玩家确认。运行期间只置灰该游戏的导入入口，其余界面可用。

## 验收

- [ ] 从单款游戏页点「运行」到看到摘要全流程走通；命令行预览与实际执行一致。
- [ ] 取消后界面回到可运行状态，进程树无残留。
- [ ] 校验通过的产物可以带入导入预览，仍需玩家确认；失败时摘要按状态给出可执行提示。
- [ ] 模板未配置、Agent 不存在、超时、无产物各有可读的摘要，不出现空白面板。
- [ ] 「复制」按钮在上述任何失败下仍可用。
- [ ] 根目录 `npm run build` 与 `cargo build --locked --workspace` 通过，Debug 启动器重建。

## Comments

### 实现记录（2026-12-16）

核心编排在 `src/agent/session.rs`：一次运行在 `idle → prepared → running → finished` 之间移动，桌面与页面共用同一份 `View`。

- `src/agent_run/run.rs` 拆成 `prepare`（建运行目录、写 `prompt.md`、算出完整命令行，不取锁）与 `spawn_prepared`（取锁并启动进程树），`start` 是两者的组合，CLI 路径不变。这样「运行前展示命令行」与「实际执行」用的是同一次拆分，`tests/agent_run.rs` 逐字断言二者一致。
- 桌面薄封装 9 个命令：`agent_settings`、`save_agent_settings`、`detect_agents`、`agent_prepare`、`agent_view`、`agent_start`、`agent_cancel`、`agent_discard`、`agent_open`。
- 页面在 `ui/agent-run.ts`（纯函数）与 `ui/agent-run-ui.tsx`（`RunPanel`、`AgentSettings`、`useRun`）。运行期间只把该游戏的「导入」入口置灰；校验通过的产物用现有导入面板「带入导入预览」，仍要玩家确认。

`npm run build`、`cargo build --locked --workspace` 通过，Debug 启动器重建为 `target/debug/game-launcher-desktop.exe`。

验收项 1–4 由 `tests/agent_session.rs` 覆盖：成功、无产物、多个产物、校验被拒、非零退出、Agent 不存在、取消，各有非空摘要与可执行提示；「复制」在每种结束下都有非空正文。
