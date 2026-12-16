# 04 `cheats run` 子命令

Status: resolved
Type: implementation
Blocked by: 01, 02, 03

[需求规格](../spec.md) · 决策 6

## 范围

`game-launcher cheats run --template find-game-cheats --game ID [--command "…"] [--timeout 分钟] [--json]`：建运行目录、填提示词、拉起 Agent、等结束、定位产物并校验，输出与其他 `cheats` 子命令同形状的一份报告。非 JSON 模式打印一行摘要与日志尾部。

`--command` 覆盖本机设置里的模板，便于脚本与测试。取消由 Ctrl+C 触发，等同 Job Object 杀掉整棵树。

## 验收

- [x] 成功、超时、取消、无产物、多产物、Agent 不存在、manifest 非法各自得到稳定状态与退出码。
- [x] 报告字段与规格「报告」一节一致；`--json` 时 stdout 只有一个 JSON 对象。
- [x] `--command` 不写入 `agent.json`。
- [x] 只有 `find-game-cheats` 可代跑；其他模板报 `unsupported_template`。
- [x] 运行不改变库：`cheats list` 与数据库文件在运行前后一致。
- [x] 用假 Agent 的集成测试覆盖上述路径，参照 `tests/cheats_cli.rs` 的写法。

## Answer

实现：`src/agent.rs::run`（新）、`src/agent.rs::run_report`（新）、`src/agent.rs::locate_run_manifest`（从 `validate_run` 拆出），`src/agent_run/run.rs`（`RunRequest.headless`、`RunRequest.cancel`、`Canceller::shared`、`install_ctrl_c`），`src/main.rs`（`cheats run` 子命令、`--timeout` 小数分钟、非 JSON 摘要与日志尾部）。测试：`tests/cheats_cli.rs` 新增 13 条集成测试，假 Agent `tests/support/fake_agent.rs` 增加 `--manifest <file>`、`--mode` 与 `two-manifests` 模式。

- 报告：`items[0]` 含 `template`、`game`、`status`（`succeeded`/`failed`/`cancelled`/`timeout`/`no_manifest`/`ambiguous_manifest`）、`exitCode`、`durationMs`、`runDir`、`logPath`、`manifestPath`、`validation`（与 `cheats validate` 同形的校验报告，无产物时为 `null`）。每条失败路径在 `errors` 里留一条稳定 code（`agent_failed`/`agent_not_started`/`cancelled`/`timeout`/`no_manifest`/`ambiguous_manifest`/`unreadable_run_dir`/`unsupported_template`/`unknown_template`/`busy`），因此退出码非零；运行目录本身读不了时 status 记 `failed`，不冒充 `no_manifest`。校验只在有产物时打开库，校验错误也复制进 `errors` 让退出码非零，`items[0].status` 仍是 Agent 的结束状态；校验时库打不开同样进 `errors`，不静默留空。
- 库：填提示词时短暂打开 `Library`，`start` 前释放；运行期间不持有连接；校验在结束后另开一次。运行前后 `cheats list` 与数据目录文件快照一致（测试断言）。
- 提示词与环境：`RunRequest.headless` 为真时 `agent_run::start` 在建好运行目录后调用 `headless::plan`，把「代跑模式」一节写进 `prompt.md`，并把 `GAME_LAUNCHER_DATA_DIR` 与「启动器目录在前」的 `PATH` 并入子进程环境。`plan()` 的路径参数依赖运行目录，所以放在 `start` 内而不是调用方。
- `--command` 只用于本次运行，不写 `agent.json`；省略时读 `agent.json`（缺失/损坏退回示例模板）。`agent.json` 原样保留（测试断言）。
- 取消：`Canceller::shared()` + `install_ctrl_c()` 用 `SetConsoleCtrlHandler` 接住 Ctrl+C / Ctrl+Break，置位取消标志让 `Run::wait` 用 Job Object 结束整棵树、写日志并输出 `cancelled` 报告（退出码 1）；集成测试用 `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT)` 对独立进程组的 CLI 触发。
- 全局锁：第二次运行返回错误码 `busy`，不建运行目录（测试断言只有一个目录）。
- 非 JSON 模式：一行摘要（状态、游戏、返回码、耗时、日志路径）后跟日志最后 20 行（`agent::run_line`、`agent::log_tail`）。
- 假 Agent 用 `--manifest <file>` 读取清单内容后写入运行目录，避免并行测试共享进程环境。

留给后续：

- 05 桌面界面可复用 `agent::RunOptions`、`agent::run_line`、`agent::log_tail`、`validate_run` 与 `agent_run::Canceller::shared`；`RunRequest.headless` 由 05 决定是否置真。
- 已知限制：`agent_run::plan` 用 `std::env::var_os("PATH")` 取继承的 PATH，不是 `RunRequest.env` 里的值；二者当前一致，若 05 需要覆盖 PATH 再调整。
