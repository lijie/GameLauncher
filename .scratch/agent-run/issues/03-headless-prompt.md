# 03 代跑模式提示词与产物定位

Status: resolved
Type: implementation
Blocked by: 02

[需求规格](../spec.md) · 决策 5、13、14

## 范围

填充单款找金手指模板时（`find-game-cheats`），在末尾追加「代跑模式」一节：本模板由启动器代跑、无人在场；与上文冲突时以本节为准；资源包写到 `run_dir/manifest.json`；在最后一行打印该路径；不得执行 `cheats import`，导入由玩家在启动器里完成。复制路径不追加这一节。

向 Agent 注入可用的只读命令：`game-launcher cheats list/info/missing/outdated/validate` 与 `prompts`，以及 `GAME_LAUNCHER_DATA_DIR` 与启动器目录。不注入任何写命令。

产物定位：先 `run_dir/manifest.json`；否则在运行目录深度 ≤ 2 扫描 `manifest.json`；零个记 `no_manifest`，多于一个记 `ambiguous_manifest`，都进失败摘要并说明预期位置与实际所见。

## 验收

- [ ] 代跑提示词包含代跑模式一节，且复制路径的文本逐字节不变。
- [ ] 代跑节明确覆盖「不写入清单文件」「等待用户授权」两条原文，并禁止 `cheats import`。
- [ ] 位于根目录、下一层、两层下的 `manifest.json` 都能定位；深层无关目录不会误认。
- [ ] 零个与多个产物分别得到 `no_manifest` 与 `ambiguous_manifest`，报告列出实际候选。
- [ ] 定位到的清单接现有校验逻辑，校验失败时原样透出逐项错误。

## Answer

实现：`src/agent_run/headless.rs`（新），`src/agent.rs::validate_run`（新）。测试：`headless.rs` 内的单测与 `tests/agent_run_output.rs`。

- `agent_run::plan(filled, &RunContext, inherited_path) -> RunPlan { prompt, env }`：一次调用同时产出提示词与注入的环境，免得出现「提示词说 PATH 里有 `game-launcher`、实际没给」的分裂。提示词 = 填好的模板逐字节不变 + `## 代跑模式` 一节：启动器代跑、无人在场、冲突以本节为准、资源包写成 `run_dir/manifest.json`、最后一行打印该绝对路径、不得执行 `cheats import`。两条原文「不写入任何清单文件」「等待用户明确授权」按原话引用后覆盖；测试同时断言这两句仍存在于 `docs/prompts/find-game-cheats.md`，改模板会让测试变红。
- 环境只加 `GAME_LAUNCHER_DATA_DIR` 与「启动器目录在前」的 `PATH`（`join_paths`，含 `;` 的目录保持一项；继承的 PATH 原样接在后面）。三处路径一律绝对化：Agent 的工作目录就是运行目录，相对路径会在那里解析错。提示词里只出现 `cheats list/info/missing/outdated/validate/prompts`，写命令一个都没有。
- `locate_manifest`：根目录 `manifest.json` 优先；否则深度 ≤ 2 找唯一的那个，大小写不敏感，不跟链接，`manifest.json.bak` 与名为 `manifest.json` 的目录都不算。零个 `no_manifest`、多个 `ambiguous_manifest`、运行目录本身读不了 `unreadable_run_dir`，message 都写明预期位置与实际所见；扫描只到两层、且跳过启动器自己的 `prompt.md`/`agent.log`，措辞如实这么说。
- `agent::validate_run(library, run_dir) -> (Option<PathBuf>, Report)`：定位到的清单原样交给现有 `agent::import(..., write = false)`，报告与 `cheats validate` 逐字一致（测试直接比对两份 JSON），逐项错误原样透出；定位到的路径单独返回，04/05 的摘要不必再从 JSON 里刮。`Problem::item` 一律是「预期清单路径」字符串，与其它 `cheats` 错误同形。

留给后续：

- 04 拉起运行时应把 `plan().env` 直接作为 `RunRequest.env`，`plan().prompt` 作为 `prompt.md`。
- 已知遗留（既有行为，非本票）：`packages::input::check_disk` 拒绝路径上的任何重解析点。用 `mklink /J` 把数据目录搬到别的盘时，所有导入（含本功能）都会 `invalid_package`。这里没有改成 canonicalize，因为那会让报告里的路径变成 `\\?\` 形式、与 `cheats validate` 的输出不一致；建议单开一票放宽 `check_disk`。
