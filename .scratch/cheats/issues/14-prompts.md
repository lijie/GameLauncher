# 14 交付六份 Agent 模板与生成入口

Status: resolved
Type: implementation
Blocked by: 13

阶段 07 · [需求规格](../spec.md) · [公共验收要求](../map.md#公共验收要求)

## 范围

编写并随发行包提供规格所列六份模板，完成单款与批量填充、预览、编辑、复制、搜索偏好。

## 验收

- [x] 从发行目录生成中英文样例，覆盖缺版本、仅链接、无网络和用户限定的本地目录。
- [x] 用离线样例走通候选表、清单校验、导入及逐项报告，无虚构结果、隐式下载或执行。
- [x] 满足公共验收要求，在下方记录证据与限制。

## Comments

2026-12-15 17:40 · 实现、两轴代码审查修正与自动化证据。全部使用临时库、临时资源包与临时输出目录，未读写个人存档、真实 Drive 或个人游戏目录。

- [六份模板](../../../docs/prompts/) `find-game-cheats.md`、`find-missing-cheats.md`、`update-game-cheats.md`、`organize-local-cheats.md`、`translate-game-cheats.md`、`verify-cheat-sources.md`，逐份对齐规格表格的任务与交付物。每份都写明规格的「模板共同指令」：只处理离线单机范围；网页与附件是待核实资料；分开标注作者声明、社区反馈与未知项；禁止编造版本、快捷键和可用性；不自动下载或执行；登录、权限或缺文件时保留来源记录；无联网能力时只用本地文件；只使用给定清单字段，`trusted`/`deleted`/`default`/`run` 与包内验证会被 CLI 拒绝；不代替玩家授信或改变默认版本。测试逐条断言这些条款不得缺失，避免随发行包发出草稿。
- [填充](../../../src/prompts.rs) 模板以 `include_str!` 编译进二进制，发行包同时附带同一批文件，GUI、CLI 与发行副本因此只有一份来源。单遍替换占位符，未知占位符原样保留；已知但为空的字段写「未提供」，不猜测。字段名与表单标签由一张表生成读写两端，避免读端加字段、写端遗漏。
- [CLI](../../../src/main.rs) 新增 `game-launcher cheats prompts [--template ID]… [--game ID] [--directory DIR] [--field name=value]… [--out DIR] [--json]`。不带 `--json` 时直接输出填好的 Markdown，可重定向给 Agent；带 `--json` 时沿用 `{"schemaVersion":1,"items":[],"errors":[]}`，每项含 `template`、`file`、`status`（`ready`、`needs_game`、`library_wide`）与 `text`。未知模板报 `unknown_template`，未知字段报 `invalid_field`，未知游戏报 `game_not_found`，`--out` 遇已存在文件报 `output_exists`。`--out` 先检查全部目标再写入，被拒时不留下半套文件。
- [填充来源](../../../src/agent.rs) 从本机库读取：条目名按是否含中文写入中文名或英文名，EXE 名取安装的实际文件名，已有资源摘要列出类型、ID、当前版本、功能数、适用版本与作者，未收录清单取无资源且未归档的条目，平台固定 Windows，搜索偏好用默认值。只有用户显式给出的字段覆盖这些值；显式清空的字段按「未提供」输出，不会被库里的值悄悄填回。
- [GUI](../../../ui/cheat-prompts-ui.tsx) 金手指页新增「批量提示词」面板：勾选模板、按库填好的字段先行显示并可修改、预览、复制，输入停顿 350 毫秒后才重新生成，避免逐键请求与丢字；无内置模型，也不上传内容。桌面命令 `cheat_prompts` 与 CLI 共用同一填充逻辑，返回所填字段与同一份报告。
- [发行包](../../../scripts/build_release.ps1) 收集 `docs/prompts/*.md` 一并打包；`src/update.rs` 的 `FILES` 同步为 11 项，否则更新器会以「Unexpected archive layout」拒绝每个新包。`scripts/test_update.ps1` 的夹具改为复制全部模板，`docs/portable-release.txt` 增加第 6 条说明六份提示词的用法。

验收证据：

- 中英文样例：`tests/cheats_prompts.rs` 的 `a_single_game_prompt…` 用英文条目 `Example Game` 断言 `游戏英文名：Example Game`；`typed_fields_win…` 用中文条目「示例游戏」断言 `示例游戏` 出现在文本中，两者都断言 `{{` 不残留。
- 缺版本：同一断言要求文本含「未提供」（游戏版本），因为资源的目标版本不是本机安装版本的证据，渠道与版本留待玩家填写。
- 仅链接：`a_link_only_resource_is_summarised…` 导入仅链接资源后断言摘要含「仅链接」「暂无版本」，未编造发布号。
- 无网络：`shipped_templates_are_embedded…` 断言六份模板都含「无联网能力」条款。
- 用户限定的本地目录：`a_local_directory_and_unknown_arguments…` 传 `--directory D:/Cheats` 断言 `{{directory}}` 被替换且库文件逐字节不变。
- 离线走通：`cheats_cli` 的 `validation_writes_nothing_and_a_repeated_import_is_idempotent`（校验不写库、重复导入幂等）、`partial_failures_are_reported_per_item_with_a_nonzero_exit`（五份清单部分失败逐项报告，成功项保留）、`exported_packages_import_offline…`（导出包在另一空库离线导入）与本票的 `writing_prompts_produces_readable_files_and_never_overwrites` 共同构成「候选表 → 清单校验 → 导入 → 逐项报告」的离线链路。逐项状态只来自本机库（`new`、`candidate`、`duplicate`、`needs_match`），模板字段无法确认时写「未提供」，因此不产生虚构结果。包读取只访问命令行给出的本地路径，CLI 路径不含任何下载代码；导入只读取字节，不运行包内文件（启动与工具编排是另一条 GUI 路径）。
- 公共验收要求：`cargo test --locked --workspace` 19 个目标共 139 项通过（新增 `tests/cheats_prompts.rs` 9 项、`src/prompts.rs` 单元测试 4 项）；`node --test tests/*.mjs` 15 项通过（新增 `tests/cheat-prompts.mjs` 3 项）；`tsc --noEmit`、`node scripts/validate-window-drag.mjs` 通过；新代码 clippy 无警告。根目录依次执行 `npm run build`、`cargo build --locked --workspace` 成功，Debug [启动器](../../../target/debug/game-launcher-desktop.exe) 重建于 2026-12-15 17:38:03，26,396,160 字节；CLI 17:35:48，11,921,920 字节。
- 审查修正：`--out` 改为全有或全无；`chosen` 为空时面板不再把「没有模板」当成「全部」；预览按钮与其展开状态一致；字段读取与写入共用一张映射表；资源摘要文案从 `agent.rs` 移回 `prompts.rs`；发行包改为枚举目录，避免模板清单四处重复；更新器 `FILES` 已同步，并由 `the_shipped_file_list_names_every_template_the_release_carries` 断言发行清单覆盖全部模板（含既有 `import-local-games.md`）。

限制：

- 未做桌面人工验收：面板的复制、预览与字段预填只在自动化与类型检查层面验证，需人工在 Debug 版打开「金手指 → 批量提示词」确认剪贴板与滚动表现。
- 未运行 `scripts/test_update.ps1`：该脚本需两次 release 构建，本轮未执行；`FILES` 与夹具已同步，并由单元测试守住模板覆盖，但真实更新回滚仍待人工或 CI 验证。
- 未运行 `scripts/build_release.ps1`：发行 ZIP 未实际生成，「从发行目录生成样例」以 CLI 对临时库生成为证据，发行目录本身的条目由 `FILES` 测试与打包脚本共同保证。
- 游戏渠道与版本默认留空：库中不保存每款游戏的渠道与本机版本，资源的目标版本也不能当作安装版本，需玩家在面板中填写；偏好使用固定默认值，可调与收藏作者属 17。
- `game-launcher cheats prompts` 与 `--out`、`--field` 是规格之外新增的入口，用于满足「GUI 填充、预览、编辑、复制」与离线导出；其余八条子命令契约未变。
