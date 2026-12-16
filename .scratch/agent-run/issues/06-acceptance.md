# 06 假 Agent 端到端与整体验收

Status: ready-for-human
Type: implementation
Blocked by: 05

[需求规格](../spec.md) · 验收

## 范围

在 `tests/` 下提供一个假 Agent（独立测试二进制或脚本，从环境变量切换行为）：写合法 manifest、写非法 manifest、写多个 manifest、不写产物、非零退出、睡眠到超时、忽略取消。用它把 CLI 与桌面两条入口的路径跑全。

## 验收

- [x] 七种行为各自覆盖，断言状态、退出码、运行目录内容与摘要文案。
- [x] 宣称未点击前数据库完全不变：资源、版本、信任、默认、关联逐一断言。
- [x] 取消与超时后无残留进程；运行目录与日志可用于事后诊断。
- [x] 保留期清理与陈旧锁回收在集成测试里各覆盖一次。
- [x] `cargo test --locked --workspace`、`node --test tests/*.mjs`、`tsc --noEmit` 通过；根目录 `npm run build` 与 `cargo build --locked --workspace` 通过。
- [x] 交付 `target/debug/game-launcher-desktop.exe` 供人工验收，并在本票记录证据、限制与人工验收项。

## Comments

### 实现记录（2026-12-16）

假 Agent：`tests/support/fake_agent.rs`（Cargo bin `game-launcher-fake-agent`，不随发布包）。`FAKE_AGENT_MODE` 或 `--mode` 选择七种行为：`valid`（合法 manifest）、`invalid`（含 `"trusted": true`，校验拒绝）、`many`（`a/` 与 `b/` 各一份）、`none`（正常退出不写产物）、`exit`（返回码 3）、`sleep`（睡十分钟，供超时）、`ignore-cancel`（忽略 Ctrl+C/Ctrl+Break，并以 `CREATE_BREAKAWAY_FROM_JOB` 尝试让子进程逃出 Job Object，被拒后在作业内继续睡）。旧的 `echo`/`tree`/`two-manifests` 保留给生命周期测试。

验收测试：`tests/agent_acceptance.rs`，6 条，约 21 秒。

- CLI 入口（`cheats run`，行为由环境变量切换）：五种快速结束逐一断言 `items[0].status`、`exitCode`、首个错误码与进程退出码、运行目录内容（逐个相对路径）、`manifestPath`/`validation` 是否存在；非 JSON 形式的首行摘要（状态、返回码、日志路径）与日志尾部。超时（`--timeout 0.02`）与 Ctrl+Break 取消（对忽略取消的 Agent）各一条。
- 桌面入口（`agent::session`，与金手指页同一份编排，行为由命令模板里的 `--mode` 切换）：七种结束逐一断言摘要状态、返回码、提示文案关键词、日志尾部非空且含启动器结束语、运行目录内容、`canImport` 只在校验通过时为真；预览命令行与实际执行一致。
- 数据库：先种好一款游戏的资源、版本、本机信任、共享默认与游戏关联，每次运行后对「资源/版本/信任/默认/关联」五张快照逐一比对。最后模拟玩家点击导入（选定游戏后 `import_cheat`），断言资源与版本确实变化、信任与默认仍不变，证明快照能看出变化。
- 无残留：超时与取消后用 `tasklist` 核对运行目录里记下的全部 PID 已退出；忽略取消的 Agent 断言日志里有 `breakaway refused` 且无 `escaped` 标记。运行目录保留 `prompt.md`（含代跑模式一节）与 `agent.log`（含 Agent 输出与启动器结束语）供事后诊断。
- 保留期：预置 12 个近期运行目录（逐个设定创建时间）、1 个 8 天前的目录、1 个非运行目录 `notes`；一次运行后只剩最新 10 个（含本次），超期与超量的被删，`notes` 不动，保留的目录内容未被改动。
- 陈旧锁：真实 CLI 运行中被 `TerminateProcess` 杀掉，留下 `active.json`；Agent 随作业句柄关闭而退出（`KILL_ON_JOB_CLOSE`），下一次运行接管锁并成功，结束后释放。

顺带修复：桌面摘要在资源包未通过校验（`rejected`）时落到「Agent 返回非零」的提示，与返回码 0 矛盾；新增 `rejected` 专用提示。`agent::session::prepare_within` 让桌面编排接受超时参数（`prepare` 仍用默认 20 分钟），供测试走同一条代码路径，页面行为不变。

证据：`cargo test --locked --workspace`、`node --test tests/*.mjs`（34 通过）、`npx tsc --noEmit` 全部通过；根目录 `npm run build` 与 `cargo build --locked --workspace` 通过，Debug 启动器已重建：`target/debug/game-launcher-desktop.exe`。

限制：

- 桌面入口的测试直接驱动 `agent::session`，没有经过 Tauri 命令与 WebView；Tauri 层只是转发，界面行为由 `tests/agent-run.mjs` 的纯函数覆盖。
- 保留期清理在「准备运行」时执行，不是在启动器启动时；没有运行就不清理。
- 没有用真实 codex 跑过；随附模板仍标注「示例，未验证」。

人工验收项：

1. 设置里把命令模板改为假 Agent（`"G:\p\GameLauncher\target\debug\game-launcher-fake-agent.exe" --file {prompt} --mode valid`），在单款游戏的「Agent 提示词」面板点「运行」：预览命令行与日志首行一致，摘要显示校验通过，「带入导入预览」后仍需在导入面板确认。
2. 依次把 `--mode` 换成 `invalid`、`many`、`none`、`exit`：摘要各有可读提示，「复制」仍可用，库里没有新增资源。
3. `--mode ignore-cancel` 运行后点「取消」：数秒内回到可运行状态，任务管理器里没有残留的 `game-launcher-fake-agent.exe`。
4. 运行期间切到其他游戏与页面，确认只有该游戏的导入入口置灰。
5. 「打开目录」能打开运行目录，里面有 `prompt.md` 与 `agent.log`。
