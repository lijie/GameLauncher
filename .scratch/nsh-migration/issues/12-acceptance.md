# 12 验收

Status: ready-for-human
Type: implementation
Blocked by: 04, 05, 06, 07, 08, 09, 10, 11

[需求规格](../spec.md) · 全部硬约束

## 范围

用假工具/假 Agent 对主窗口、速查悬浮窗、导入、启动、存档、截图、更新等流程做端到端验收，对照旧 Tauri 版功能清单逐项勾选；记录与旧版的已知差异。

## 验收

- [ ] 全部硬约束 1–5 在 Windows 上手工验证通过。
- [x] `nsh test desktop` 与 `cargo test --locked --workspace` 全部通过。
- [x] 现有 `.scratch/*` 规格中的用户流程在新壳上可走通。

## Answer

- 端到端验收测试：新增 `desktop/acceptance.test.tsx`（4 条）与 `desktop/test/acceptance-harness.tsx`。harness 按 `App.tsx` 同时挂载主窗口（共享 `src/main-window.tsx` 的 `MainWindow` + 真实 `Shell` 三页签）与速查悬浮窗（`ReferenceScene`），把页面接到 `test/fake-*.ts` 内存假核心（对应 core 的假工具与假 Agent 输出），并暴露假全局键与各核心调用日志。测试覆盖：① 空库添加游戏（路径选择）→ 在游戏菜单开启「始终使用金手指启动」→ 启动（假工具）→ 时长刷新 → 跟随速查 → 全局键显示速查窗口不抢焦点、表内容与复制秘籍到剪贴板 → 隐藏后从游戏菜单打开并聚焦；② 金手指页导入文件，以及假 Agent 运行（打开代跑面板准备 →「运行」→ 假 Agent 返回校验通过的资源包 →「带入导入预览」→ 确认导入、目录刷新）；③ 游戏菜单存档快照（本机 + 写入 Drive 目录）、设置页保存 SteamGridDB API Key、截图设置（浏览并保存）、详细日志切换、关于与更新手动检查并立即安装；④ 金手指受阻启动 →「修复」跳出启动弹窗并切到金手指页聚焦该游戏。`src/shell.tsx` 为此增加可选的 `apis?: ShellApis` 注入参数（library/cheats/saves/covers 核心接口），生产入口 `App.tsx` 不传，仍用原生 `Desktop`。
- 验收文档：新增 `docs/nsh-acceptance.md`，逐项对照旧 Tauri 命令（`main.rs` 22、`cheats.rs` 28、`reference.rs` 8、`online_covers.rs` 5、`logs.rs` 4、`updates.rs` 5）与旧 UI 能力到新壳位置及自动化证据，列出硬约束 1–5 的自动化证据与 Windows 手工步骤、`.scratch/*` 规格流程覆盖、与旧版的已知差异（视觉基线、hidden 标题栏保留系统边框与 DWM 阴影/圆角、主题首帧闪烁与 nsh debug 警告、速查窗 `restoreBounds`/全局键占用提示、`pick_paths` 原生对话框、`openCheatEngineSite` 改用 rundll32、日志 logger 冲突与 `uiLog` 未全局上报、自动更新忙碌门控近似、17 文件便携布局与旧 0.4.0 需手动解压一次、删除旧验证脚本与 `libraryReady` 未接入新 UI、`tests/*.mjs` 迁移为 `nsh test` 等）。
- 验证：`cargo test --locked --workspace` 全部通过；`nsh test desktop` 197 通过、0 失败（含 `desktop-native` 35 个 Rust 测试与 4 条新验收测试）；`cd desktop/ext/desktop-native && cargo test --locked` 35 通过；`nsh check desktop` 通过；`pwsh -File scripts/test_publish.ps1` 通过；`pwsh -File scripts/test_update.ps1` 通过（`tamper verified`、`rollback verified`、`Upgrade verified`，0.1.0 → 0.2.0 nsh 便携包 17 文件与 `src/update.rs` `FILES` 一致）；`cd desktop && nsh package --target windows` 产出验收包 `desktop/.nsh/out/game-launcher-nsh/game-launcher-nsh.exe`。
- 顺带清理（票据 11 的提交 d47ce10 中已完成）：删除引用已删除 `ui/*.ts` 的旧 Node 测试 `tests/{agent-run,cheat-import,cheat-library,cheat-migration,cheat-prompts,reference}.mjs`（已由 `desktop/src/*.test.ts` 覆盖），并记入票据 11。
- 未完成/人工项：验收项 1「全部硬约束 1–5 在 Windows 上手工验证通过」未勾选，需在 Windows 上按 `docs/nsh-acceptance.md` 的手工步骤验证（真实全局快捷键与速查窗拖拽/置顶/透明度、标题栏拖拽与窗口按钮、各原生文件/文件夹对话框、真实 SteamGridDB Key 的 HTTPS 封面加载、发布版公钥构建的线上更新与签名）。自动化部分已全部完成，状态改为 ready-for-human。
