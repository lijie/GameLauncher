# 13 提供 Agent CLI 契约

Status: resolved
Type: implementation
Blocked by: 12

阶段 06 · [需求规格](../spec.md) · [公共验收要求](../map.md#公共验收要求)

## 范围

实现规格全部 cheats 子命令、JSON 模式、按项错误、幂等更新及导出。

## 验收

- [x] 通过契约测试验证 stdout、stderr、退出码、部分失败、未知模式版本和重复导入。
- [x] 校验无写入，清单无法授信、执行、删除或切换已验证默认版本。
- [x] 满足公共验收要求，在下方记录证据与限制。

## Comments
2026-12-15 15:50 · 实现、审查修正与自动化证据。Windows 隔离临时库与临时资源包目录，无害样本（两版 CT、含配置文件的 Trainer 目录、文本秘籍、仅链接），未读写个人存档或真实 Drive。

- [CLI](../../../src/main.rs) 新增 `game-launcher cheats list | info ID | missing | outdated | validate --manifest PATH… | import --manifest PATH… | update ID --manifest PATH | export ID --output DIR [--version V]`，均支持 `--json`：stdout 只有一个对象 `{"schemaVersion":1,"items":[],"errors":[]}`，错误含 `code`、`message`、`item`（清单路径或 ID），同时逐条写到 stderr。有任一错误退出码为 1，参数错误为 2。不带 `--json` 时每项一行。
- [契约](../../../src/agent.rs)：`--manifest` 接受 manifest.json、含它的资源包目录或 ZIP。逐项状态 `new`、`duplicate`、`candidate`（追加版本，默认不变）、`needs_match`（库里有同名游戏但清单没给 gameId，不写入并列出候选；无同名游戏则作为未关联收藏导入）。错误码：`unsupported_schema_version`、`invalid_manifest`、`invalid_package`（越界路径、包内验证等）、`missing_manifest`、`not_found`、`game_not_found`、`resource_not_found`、`version_not_found`、`rejected`、`output_exists`、`export_failed`、`library_error`。每份清单单独原子导入，部分失败时成功项保留。
- [校验](../../../src/library/packages.rs) 与导入走同一事务步骤后回滚，结论一致且库文件逐字节不变。重复导入返回 `duplicate` 和原 ID；仅链接资源改过来源有效性后再导入仍判为重复。
- `update`：作者、主页、来源链接、来源有效性取清单给出的值，标签取并集，名称与个人备注不动。内容相同时只更新版本说明（只采纳与收藏原值不同的字段，重发原清单不覆盖玩家修改的快捷键），功能数量不同则拒绝，发布号等版本字段不同列入 `ignored`。内容不同则追加为候选版本。原件、共享与本机默认、本机信任都不变。
- 新增同步字段「来源有效性」（`source_status`：unknown、reachable、login_required、unreachable、dead），未知时不写出，旧记录字节不变；版本快照不带它。术语已加入词汇表，待裁决标签已加。`outdated` 报告 `source_dead`、`source_unreachable` 和默认版本之后的 `newer_candidate`；`missing` 区分 `uncollected`（游戏无资源）与 `missing_files`（仅链接），另有 `not_downloaded`（同步中或损坏）与 `missing_fields`。
- 清单无从授信、执行、删除或切换默认：含 `trusted`、`deleted`、`default`、`run` 的清单因未知字段被拒（`invalid_manifest`），`compatibility` 非 `unverified` 被拒（`invalid_package`），CLI 无删除、授信、执行或设默认命令。
- `cargo test --locked --test cheats_cli` 6 项通过：①校验不写库（数据目录文件逐字节比对）、导入幂等、list/info 字段；②五份清单部分失败（未知模式版本、越界路径、路径不存在、非清单文件）逐项报告、退出码 1、stderr 含代码与路径，成功项入库；纯文本模式；未知资源与未知子命令；缺 schemaVersion 报 `invalid_manifest`；③各类越权字段被拒，候选更新后共享默认与本机信任、原件不变，说明翻译、来源失效、重发原清单保留玩家修改、版本字段 `ignored`、功能数不同被拒，`outdated` 结果；④missing 分类及仅链接改来源后重复导入；⑤同名游戏需人工匹配；⑥导出 Trainer 目录、拒绝覆盖已有目录、在另一台空库离线导入。已用临时改动确认①能发现校验写库。
- `cargo test --locked --workspace` 全部通过（cheats_cli 6、cheat_sync 16 等）；`tests/restore_point.rs` 的 `without_drive_the_restore_point_is_kept_locally…` 在重新编译后的首次运行中两次于第 430 行失败，随后改动前后各 6 次全部通过，该断言与游戏立即退出后的存档写入存在竞态，与本票改动无关。`node --test tests/*.mjs` 12 项、`tsc --noEmit`、`node scripts/validate-window-drag.mjs`、clippy（新代码无警告）通过。
- 根目录依次执行 `npm run build`、`cargo build --locked --workspace` 成功。Debug [启动器](../../../target/debug/game-launcher-desktop.exe) 重建于 2026-12-15 15:50:32，26,251,264 字节；CLI 15:50:29，11,789,824 字节。
- 代码审查修正：新建资源的 `similar` 不再包含自身且在提交前计算；重发原清单不再抹掉玩家编辑的说明；改来源有效性后仅链接再导入不再重复建资源；批量导入只读一次目录，提交后不再有可失败步骤；同内容不同功能数不再追加相同原件的候选版本；整体失败改用 `library_error`；缺 schemaVersion 不再报成不支持的版本。

限制：

- CLI 写入后不主动同步 Drive，下次 GUI 或 `game-launcher drive sync` 时发布。
- 兼容性固定报告 `unverified`；玩家验证、游戏 EXE 变化与「游戏已更新」原因属 16。导出仅单个资源的一个版本，按游戏与全库导出属 19。
- 同一次 `import` 中，后一份清单无法用 `resourceId` 追加到前一份刚新建的资源，需分两次调用。
- GUI 尚未显示或编辑来源有效性，只在待裁决中有标签。
- 本票无桌面交互，无人工步骤。
