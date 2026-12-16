# 03 代跑模式提示词与产物定位

Status: ready-for-agent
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
