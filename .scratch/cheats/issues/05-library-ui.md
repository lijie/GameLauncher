# 05 全局金手指页与游戏入口

Status: resolved
Type: implementation
Blocked by: 02, 03

阶段 02 · [需求规格](../spec.md) · [公共验收要求](../map.md#公共验收要求)

## 范围

实现覆盖率、资源筛选、全文搜索、游戏标识、右键和详情管理。后续能力就绪前显示可解释的禁用状态。

## 验收

- [x] 用一款多资源、一款未收录及一个孤立资源核对计数、筛选与搜索。
- [x] 可切换默认、查历史、补链接、关联与解除关联，重启后保留选择。
- [x] 满足公共验收要求，在下方记录证据与限制。

## Comments

2026-12-14 · Windows 隔离临时库和 WebView2 配置目录，无害链接、文本及 CT 样本。未读写个人游戏存档。执行 node --test tests/cheat-library.mjs（3 项）、cargo test --locked -p game-launcher-desktop cheats::（2 项）、cargo test --locked --test copies（6 项）和 cargo test --locked --workspace（共 57 项）均通过。[视图测试](../../../tests/cheat-library.mjs)覆盖空库、覆盖率、多关键词、中文历史功能、未关联、待整理及本机覆盖与筛选一致性。[桌面测试](../../../desktop/src/cheats.rs)覆盖无效链接保留原值、重开库、取消本机覆盖、解除关联清除默认、拒绝跨关联选择、原件缺件和信任复核。

根目录依次执行 npm run build、cargo build --locked --workspace 成功，含 TypeScript 检查。Vite 忽略已有依赖的 use client 指令。Debug [启动器](../../../target/debug/game-launcher-desktop.exe) 从 18:41:48 经 18:56:12 重建至本机时间 19:00:12，22,969,344 字节。node scripts/validate-window-drag.mjs 通过。

Windows 人工复核步骤与预期（未人工执行）：

1. 指定隔离的 GAME_LAUNCHER_DATA_DIR，建立两款游戏。在其中一款详情添加两份链接，从全局页收藏一个未关联链接。预计覆盖 1/2，3 份资源，1 份未关联。未收录仅显示另一款，待下载显示 3 份。按名称及作者搜索，核对游戏卡片悬停摘要和右键管理。
2. 在编辑来源与关联中补链接、解除关联、再选目标 ID 关联。用预置两版文本资源的测试库查历史，设 v2 为共享默认、v1 为本机覆盖。重启应显示 v1 星标，取消覆盖后显示 v2。无效来源应被拒绝。检查工具操作保持禁用。
3. 自动桌面实测：通过隔离 WebView2 操作上述链接，覆盖数与预期一致，解除一份关联后未关联变为 2，卡片只剩另一份。另用预置文本库打开两版历史，依次设置共享与本机默认，重新打开详情和悬停摘要均显示 v1。数据库重开由 Rust 测试验证。未人工重启桌面，公共验收复选框保留。

2026-12-14 20:43 · 结票前复核。两次桌面自动化脚本重跑通过：`node .local/cheat-page-05.mjs` 建库后从全局页添加两份链接，收藏一份孤立链接，核对覆盖与分组；`node .local/cheat-versions-05.mjs` 在隔离库里设 v1 共享默认、v2 本机覆盖，重开详情与悬停摘要均显示 v1。两者分别在自身 finally 中清理临时目录，未触个人数据。回归：`node --test tests/cheat-library.mjs`（3 项）、`cargo test --locked -p game-launcher-desktop cheats::`（2 项）、`cargo test --locked --test copies`（6 项）与 `cargo test --locked --workspace`（共 57 项）全部通过。`npm run build` 成功；`cargo build --locked --workspace` 之后 Debug 启动器重建时间为本机 20:43:46，22,969,344 字节。

限制：`可能失效` 仍为禁用选项，不加说明不可选；`待验证` 只按已有版本判定，未含本机信任结果。所有禁用按钮共用底部一句说明，未逐项解释原因。两段桌面脚本位于 `.local`，未纳入仓库，重跑需手工保留。第 1、2 条人工步骤仍待人工执行，未标为已通过。

## Answer

覆盖率分母含已归档游戏，分子含仅链接收藏，按稳定条目 ID 去重。待整理指未关联或缺作者、来源。校验原件按需读取本机内容，不执行或授信。兼容性检测、来源有效性、同步中状态及受保护启动尚未接入，可能失效筛选禁用。导入和文本编辑由 06 接续。
