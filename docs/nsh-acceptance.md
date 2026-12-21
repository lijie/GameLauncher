# nsh 新壳验收清单

本文档对照旧 Tauri 桌面壳的功能清单，记录 nsh 新壳的自动化验收证据、与旧版的已知差异，以及仍需在 Windows 上手工确认的项目。旧的 Tauri 壳与 `ui/` 已在票据 11 删除，旧代码可在 git 历史（`ac5bd67` 及之前）查看。

环境：Windows 11 x64，nsh 0.10.0，`desktop/` 为 nsh app（`ext/desktop-native` 为 nshm crate）。

## 自动化验证

| 命令 | 结果 |
| --- | --- |
| `cargo test --locked --workspace` | 全部通过（core、CLI、fake tool / fake Agent、更新器与发布布局） |
| `nsh test desktop` | 197 通过，0 失败（含 `desktop-native` 35 个 Rust 测试） |
| `cd desktop/ext/desktop-native && cargo test --locked` | 35 通过（`nsh test desktop` 也会运行） |
| `pwsh -File scripts/test_publish.ps1` | 通过（版本同步、nsh 查找、模拟 GitHub 发布、旧 PATH） |
| `pwsh -File scripts/test_update.ps1` | 通过（`tamper verified`、`rollback verified`、`Upgrade verified`） |
| `cd desktop && nsh package --target windows` | 产出 `desktop/.nsh/out/game-launcher-nsh/game-launcher-nsh.exe` |

端到端验收测试在 `desktop/acceptance.test.tsx`，用 `desktop/test/acceptance-harness.tsx` 按 `App.tsx` 的方式同时挂载主窗口（`Shell` 三个页签）与速查悬浮窗（`ReferenceScene`），把各页面接到内存假核心（`test/fake-*.ts`，对应 core 中的假工具与假 Agent 输出）：

1. 添加游戏（路径选择假实现）→ 经游戏菜单进入「管理金手指」勾选「启用金手指」并返回游戏库 → 启动（假工具）→ 游玩时长刷新 → 启动跟随 → 全局切换键显示速查窗口（不抢焦点）→ 速查表内容与复制秘籍 → 经「管理金手指」内「速查」按钮打开并聚焦。
2. 金手指页导入文件（预览、修订、确认）与假 Agent 运行流程（打开代跑面板准备 →「运行」→ 假 Agent 返回校验通过的资源包 →「带入导入预览」→ 确认导入）。
3. 存档弹窗快照（本机 + 写入 Drive 目录）、设置页保存 SteamGridDB API Key、截图设置（浏览目录并保存）、日志级别切换、关于与更新手动检查并立即安装。
4. 金手指受阻启动 →「修复」跳到金手指页并聚焦该游戏。

## 硬约束 1–5

| # | 硬约束 | 自动化证据 | Windows 手工验收 |
| --- | --- | --- | --- |
| 1 | 金手指速查悬浮窗：置顶、透明度、全局快捷键、拖拽定位 | `desktop/reference.test.tsx`（独立窗口 420×640、切换游戏、置顶开关切换保存的 `on_top`（窗口 `level` 由它决定为 `floating`/`normal`）与透明度滑块 30–100 及取消恢复、全局键不抢焦点/启动器聚焦、占用提示与改键、截图键冲突、全屏提示与读取失败、跟随更新、慢速 state 不覆盖）；`acceptance.test.tsx` 第 1 条；`ext/desktop-native/src/reference.rs` 6 个单测、core `tests/reference.rs` 6 个 | 用真实全局键在游戏前/中切换显示速查窗且不抢焦点；置顶压在游戏窗口上；透明度观感；拖拽移动、跨启动位置/尺寸记忆、多显示器；独占全屏提示 |
| 2 | 无边框自绘标题栏 + 拖拽区域 | `desktop/App.test.tsx` 4 条（外壳、页签切换、浅/深切换与持久化、启动恢复主题）；`App.tsx` 声明 `titleBar: hidden, controls: app` 与 `TitleBar`（`HTCAPTION` 拖拽）；`nsh check desktop` 通过 | 拖动标题栏、双击最大化、最小化/最大化/关闭按钮、四边/底边调整大小、Win11 圆角与 DWM 阴影（Win10 为系统方角 + 阴影） |
| 3 | 原生文件/文件夹选择对话框 | `ext/desktop-native/src/lib.rs` 的 `choosePath` 经 nsh `pick_paths(OpenDialog)`，标题与过滤器同旧 `desktop/src/main.rs`；`desktop/library.test.tsx`、`saves.test.tsx`、`cheats.test.tsx` 覆盖全部 `PathKind`（游戏程序、工作目录、存档位置、封面、截图目录、Drive 根、旧版存档目录、金手指文件/目录/CE/导出/迁移） | 逐个打开真实系统对话框：选择/取消都生效，过滤器只显示对应类型 |
| 4 | 在线封面图 HTTPS 加载 | `ext/desktop-native/src/covers.rs` 3 个单测（仅允许 `*.steamgriddb.com` 子域与 `s3.amazonaws.com/steamgriddb/`、竖版过滤/600×900 优先/评分降序/最多 6 张、API Key 校验与清除）；`desktop/covers.test.tsx` 7 条（自动搜索推荐、选择器搜索/匹配/切换/手选、缺少 Key 打开设置、无效 Key、下载失败保留原封面、编辑移除封面、卡片封面与环境光）；`desktop/src/covers.test.ts`、`covers-api.test.ts` | 配置真实 SteamGridDB Key，添加游戏自动推荐并下载，选择器缩略图加载，卡片封面与模糊环境光，清除 Key 后的错误提示 |
| 5 | 自更新 + 便携版 | `scripts/test_update.ps1` 在临时副本构建 0.1.0/0.2.0 两个 nsh 便携包并驱动 updater：篡改包拒绝并保留旧文件/库、新版启动失败整包回滚、完整 0.1.0→0.2.0 升级后文件哈希一致且库保留、新增文件随压缩包一并安装；`src/update.rs` 的 `entries` 单测（不限文件数量、拒绝缺失必需程序/越界路径/重复路径）；`src/bin/game-launcher-updater.rs` 的 `unpack` 单测；`ext/desktop-native/src/updates.rs` 10 个状态机单测；`desktop/updates.test.tsx` 11 条（设置、自动检查开关、进度、立即安装、空闲延迟、忙碌等待、日志级别、上次结果、在线封面设置）；`desktop/src/updates.test.ts` | 发布版公钥构建 + 线上 `latest.json` 的检查/下载/签名/重启未在本地联网联调（需维护者密钥与已发布版本）；0.4.0 旧 Tauri 壳与 0.5.0 的内置更新器按固定文件清单校验，无法安装新布局，需手动完整解压一次 0.5.1；从 0.5.1 起更新器按压缩包内容整体替换，可自动更新 |

手工步骤（在 `desktop/` 内 `nsh run`，或完整解压 `desktop/.nsh/out/game-launcher-nsh.zip` 后双击 `game-launcher-nsh.exe`；同目录需有 `game-launcher.exe`、`game-launcher-updater.exe` 与 `nsh/` 等随包文件）：

- 硬约束 1：启动游戏后按全局键（默认 Ctrl+Alt+F1）显示/隐藏速查窗口；从「管理金手指」内的「速查」打开时聚焦；切换置顶与透明度后重启确认保留；拖动标题栏后重启确认位置。
- 硬约束 2：拖动自绘标题栏、双击标题栏最大化、三个窗口按钮、边缘调整大小。
- 硬约束 3：添加/编辑游戏、截图层、云同步、金手指导入/导出分别点「浏览…」验证系统对话框。
- 硬约束 4：在设置 → 在线封面填入 SteamGridDB Key，添加同名游戏观察自动推荐与卡片封面。
- 硬约束 5：见上表；本地可运行 `pwsh -File scripts/test_update.ps1` 复核便携更新链路。

## 旧 Tauri 功能清单对照

旧 `desktop/src/main.rs`（22 个命令）：

| 旧命令 | 新壳 | 自动化证据 |
| --- | --- | --- |
| `games` / `library_overview` / `game_details` / `play_stats` | `Desktop.games` / `libraryOverview` / `gameDetails` / `playStats`；`src/library.tsx` | `library.test.tsx` 20 条、`format.test.ts`、`acceptance.test.tsx` 1 |
| `add_game` / `edit_game` / `set_archived` | `Desktop.addGame` / `editGame` / `setArchived`；添加/编辑/归档/恢复 | `library.test.tsx`（添加、校验、编辑、归档、归档条目配置本机安装）、`covers.test.tsx` |
| `choose_path` | `Desktop.choosePath(kind)`（12 种 `PathKind`） | `library.test.tsx`、`saves.test.tsx`、`cheats.test.tsx` 中的假路径选择 |
| `launch_game` | `Desktop.launchGame`；启动选择（本机/新进度/发布/恢复版本/重新检查）、`tool_blocked` 重试或正常启动、启动摘要 | `library.test.tsx`（存档接续、新进度、受阻、失败、统计刷新、速查跟随）、`launch.test.ts`、`acceptance.test.tsx` 1/4 |
| `screenshot_settings` / `save_screenshot_settings` / `open_screenshots` | `Desktop.screenshotSettings` / `saveScreenshotSettings` / `openScreenshots`；设置页「截图」区 | `saves.test.tsx`（按键门控、回退 F12、重置、浏览、保存、失败）、`screenshots.test.ts`、`acceptance.test.tsx` 3 |
| `drive_settings` / `drive_configure` / `drive_sync` / `link_game` | 同名 camelCase 命令；首次 Drive 设置、工具栏刷新、关联条目 | `saves.test.tsx`（首次设置、确认后同步、刷新、失败、关联安装选择/搜索清除）、`saves.test.ts`、`linkGame` 参数测试 |
| `save_status` / `save_legacy_folder` / `save_versions` / `save_snapshot` / `save_restore_launch` | 同名 camelCase 命令；存档弹窗 | `saves.test.tsx`（状态/快照/旧版目录/重试/版本列表/恢复启动/读取失败）、`saves-api.test.ts`、`saves.test.ts`、`acceptance.test.tsx` 3 |
| `library_ready` | `Desktop.libraryReady`（仅当设置 `GAME_LAUNCHER_READY_FILE` 时写指标） | 未接入新 UI（见已知差异） |

旧 `desktop/src/cheats.rs`（28 个命令）与金手指 UI：

| 旧能力 | 新壳 | 自动化证据 |
| --- | --- | --- |
| 目录/版本/资源查看、检查、编辑、默认版本、兼容性、候选更新 | `Desktop.cheatCatalog` / `inspectCheat` / `changeCheat` / `cheatPrompts`；`src/cheats.tsx`、`src/cheat-library.ts` | `cheats.test.tsx` 15 条、`cheat-library.test.ts` 10 条、`ext/desktop-native/src/cheats.rs` 7 个单测 |
| 导入/导出（文件、目录、链接、拖放、批量文本、迁移包） | `previewCheat` / `importCheat` / `exportCheats` / `importCheatExport`；`src/cheat-import-ui.tsx`、`src/cheat-import.ts` | `cheats.test.tsx`（导入预览与确认、CE 设置与导出、迁移包）、`cheat-import.test.ts` 7 条、`acceptance.test.tsx` 2 |
| 本机信任评审/确认/撤销、检查工具、Trainer 顺序、CE 设置 | `reviewCheatTrust` / `confirmCheatTrust` / `revokeCheatTrust` / `checkCheatTool` / `cheatEngineStatus` / `chooseCheatEngine` / `openCheatEngineSite` / `cheatPlan` / `setCheatPreference` / `openCheatTool` / `cheatHistory`；`src/cheat-tools.tsx` | `cheats.test.tsx`（启用金手指开关、信任/检查/顺序、CE 设置）、`library.test.tsx`（金手指计划/运行中打开/历史/修复/角标） |
| 提示词模板生成与复制 | `cheatPrompts`；`src/cheat-prompts.ts`、`src/cheat-prompts-ui.tsx` | `cheat-prompts.test.ts` 3 条、`cheats.test.tsx`（字段、预览、复制、运行…） |
| 收藏作者、回收站、迁移 | `changeCheat`；`src/cheats.tsx` | `cheats.test.tsx`（作者/回收站/迁移/说明编辑/删除/新建文本秘籍）、`cheat-library.test.ts` |
| Agent 代跑（设置、探测、准备、运行、取消、丢弃、打开目录） | `agentSettings` / `saveAgentSettings` / `detectAgents` / `agentPrepare` / `agentView` / `agentStart` / `agentCancel` / `agentDiscard` / `agentOpen`；`src/agent-run.ts`、`src/agent-run-ui.tsx` | core `tests/agent_acceptance.rs`（假 Agent 七种行为经 CLI 与桌面 `agent::session`）、`agent_run.rs`、`agent_session.rs`、`agent_run_output.rs`、`tests/cheats_cli.rs`；`cheats.test.tsx` 4 条 Agent 用例、`agent-run.test.ts` 12 条、`acceptance.test.tsx` 2（假 Agent 校验通过的包带入导入预览） |

旧 `desktop/src/reference.rs`（8 个命令）与 `ui/reference-window.tsx`：

| 旧能力 | 新壳 | 自动化证据 |
| --- | --- | --- |
| 独立速查窗、置顶、透明度、全局快捷键、拖拽、按游戏跟随/选择、位置尺寸持久化、全屏提示 | `ReferenceScene` 第二窗口；`referenceState` / `referenceSheet` / `referenceGames` / `referenceChoose` / `referenceFollow` / `referenceCheckShortcut` / `referenceConfigure` / `referenceFullscreen`；`src/reference-controller.ts`、`src/reference-window.tsx`、`src/reference.ts` | `reference.test.tsx` 9 条、`reference.test.ts` 5 条、`reference.rs` 6 个单测、core `tests/reference.rs` 6 条、`acceptance.test.tsx` 1 |

旧 `desktop/src/online_covers.rs`（5 个命令）：

| 旧能力 | 新壳 | 自动化证据 |
| --- | --- | --- |
| API Key 存储/清除/打开官网、标题搜索、封面列表、HTTPS 下载与缓存、封面显示 | `coverConfigured` / `configureCoverKey` / `openCoverKeyPage` / `searchCoverGames` / `coverGrids` / `coverImage`；`src/covers.ts`、`src/cover-settings.tsx`、`src/library-form.tsx` | `covers.rs` 3 个单测、`covers.test.tsx` 7 条、`covers.test.ts` 10 条、`covers-api.test.ts` |

旧 `desktop/src/logs.rs`（4 个命令）：

| 旧能力 | 新壳 | 自动化证据 |
| --- | --- | --- |
| 5 MB × 5 轮转日志、级别设置/保存、打开日志目录、UI 记录 | `logSettings` / `saveLogLevel` / `openLogs` / `uiLog`；设置页「关于与更新」 | `logs.rs` 5 个单测、`logs-api.test.ts`、`updates.test.tsx`（详细日志保存与失败）、`updates.test.ts`、`acceptance.test.tsx` 3 |

旧 `desktop/src/updates.rs`（5 个命令）：

| 旧能力 | 新壳 | 自动化证据 |
| --- | --- | --- |
| 启动状态/`--update-trial`、检查更新、进度、立即安装、发布页 | `updateStart` / `checkUpdate` / `updateProgress` / `installUpdate` / `releasePage`；`src/updates.ts`、`src/about-updates.tsx`；便携布局 17 文件 | `updates.rs` 10 个单测、`updates.test.tsx` 11 条、`updates.test.ts` 3 条、`updates-api.test.ts`、core `update` 布局测试、`scripts/test_update.ps1` |

旧壳外壳与主题：

| 旧能力 | 新壳 | 自动化证据 |
| --- | --- | --- |
| 无边框标题栏、拖拽区、最小化/最大化/关闭、窗口尺寸与位置恢复 | nsh `Window titleBar: hidden, controls: app`、`TitleBar`、`restoreBounds`；`App.tsx`、`src/shell.tsx` | `App.test.tsx` 4 条；硬约束 2 手工项 |
| 浅色/深色外观（旧 `ui/appearance.ts` + `liquid-glass.css`） | nsh/shadcn design tokens，浅色/深色/跟随系统，`Storage` 键 `game-launcher-theme`；`src/theme.ts`、`src/settings.tsx` | `App.test.tsx`（切换、持久化、启动恢复） |
| 旧主界面工具栏「更多」菜单 | 页签（游戏库/金手指/设置）+ 设置页分区；`src/shell.tsx`、`src/settings.tsx` | `App.test.tsx`、`acceptance.test.tsx` 1–4 |

## `.scratch/*` 规格中的用户流程

| 规格 | 新壳可走通的流程 | 自动化证据 |
| --- | --- | --- |
| `.scratch/game-launcher`（库管理、启动、会话、封面、存档/Drive、便携发布） | 游戏库/详情/添加/编辑/归档/搜索/启动/统计/历史/截图/Drive/存档接力/关联条目 | `desktop/library.test.tsx`、`saves.test.tsx`、`covers.test.tsx`、`acceptance.test.tsx` 1/3；core `tests/launch.rs`、`session_tools.rs`、`restore_point.rs`、`library_sync.rs`、`copies.rs`、`migration.rs`、`cli.rs`、`import.rs` |
| `.scratch/cheats`（金手指全流程） | 目录/导入/信任/工具/提示词/作者/回收站/同步/迁移/兼容性 | `desktop/cheats.test.tsx`、`cheat-*.test.ts`、`acceptance.test.tsx` 2/4；core `tests/cheats_cli.rs`、`catalog.rs`、`packages.rs`、`compatibility.rs`、`authors.rs`、`cheat_trash.rs`、`cheat_sync.rs`、`migration.rs`、`cheats_prompts.rs` |
| `.scratch/agent-run` | 配置模板/探测/准备/运行/取消/摘要/带入导入预览；假 Agent 七种行为 | `desktop/cheats.test.tsx` Agent 用例、`agent-run.test.ts`、`acceptance.test.tsx` 2；core `tests/agent_acceptance.rs`、`agent_run.rs`、`agent_session.rs`、`agent_run_output.rs` |
| `.scratch/game-screenshots` | 截图设置（快捷键/修饰键/保存位置/提示音）与打开截图目录 | `desktop/saves.test.tsx`、`screenshots.test.ts`、`acceptance.test.tsx` 3；core `src/screenshots/tests.rs` |
| `.scratch/local-game-import` | 条目选择、添加/配置本机安装、导入本地游戏流程与提示词 | `desktop/library.test.tsx`（添加、复用、归档条目）、`acceptance.test.tsx` 1；core `tests/import.rs`、`import_preview.rs`、`cheats_prompts.rs` |
| `.scratch/portable-update` | 打包（17 文件）、签名、tamper/rollback/升级、启动检查与安装界面 | `scripts/test_publish.ps1`、`scripts/test_update.ps1`、`desktop/updates.test.tsx`、`acceptance.test.tsx` 3 |
| `.scratch/support-logs` | 日志级别、轮转、打开日志目录 | `ext/desktop-native/src/logs.rs` 单测、`logs-api.test.ts`、`updates.test.tsx`、`acceptance.test.tsx` 3；core `src/logging.rs` 4 个单测 |

真实 Drive、真实 Cheat Engine、真实游戏窗口和两机同步仍需按各自票据的人工步骤验证；新壳的界面与命令层路径由上述自动化覆盖。

## 与旧版的已知差异

- **视觉基线**：不再逐像素复刻旧 `liquid-glass.css`；采用 nsh/shadcn design tokens（`bg-background`/`text-foreground`/`border-border`/`bg-card` 等）。旧 `ui/vendor/liquid-glass` 已删除。
- **标题栏与窗口外观**：nsh 0.10 的 hidden 标题栏保留系统边框，仅去掉标题区（`WM_NCCALCSIZE`），因此 DWM 阴影、Win11 圆角、侧/底调整大小与顶边调整命中测试为系统原生；Win10 为系统方角 + DWM 阴影。旧 `set_window_corner_preference` 命令不再需要（Win 圆角由系统处理）。
- **主题首帧**：主题读取是异步的，保存为深色时启动首帧可能闪一下浅色。nsh debug 下 `Tabs`/`ToggleGroup` 会打印内部 "a signal was written in a component body" 警告（不是本应用代码）。
- **速查窗**：窗口位置/尺寸与多显示器回位改由 nsh `restoreBounds` 的 placement 适配，替代旧 `recover` 逻辑；`GlobalShortcut.register` 只返回成功与否，注册失败统一提示「已被其他程序占用」；独占全屏检测仍用 `SHQueryUserNotificationState`。
- **原生对话框**：改用 nsh `pick_paths(OpenDialog)`（原生文件/文件夹对话框，标题与过滤器同旧版）；旧版 `tauri-plugin-dialog` 移除。
- **封面打开官网**：`openCoverKeyPage` 仍用 `ShellExecuteW`；打开 Cheat Engine 官网改用 `rundll32 url.dll,FileProtocolHandler`，无法感知浏览器启动失败（只在 rundll32 无法启动时报错）。`CheatEngine.site` 未暴露给 TSX（旧界面也未使用）。
- **日志**：nsh 桌面宿主与 headless 测试运行器占用全局 `log` logger，因此 `logs::init` 先尝试 core 的 logger 安装，失败时退回 nshm 自己的文件 logger；host 占用时 core 的 `log::*` 进入宿主 `app.log`，启动、封面、级别切换、UI 记录仍写入 `logs/desktop.log`。`uiLog` 已导出，但新 UI 的错误在界面内显示，尚未全局上报未处理的命令/页面错误。
- **自动更新的忙碌门控**：以对话框挂载与库加载/启动标记近似旧 `isBusy()`；旧壳安装时 `document.body.inert` 的整页禁用改为禁用安装按钮。`nsh/` 子目录的备份、替换、回滚与清理由更新器支持。
- **便携包布局**：从旧 11 文件变为 17 文件以上（`game-launcher-nsh.exe`、`game-launcher.exe`、`game-launcher-updater.exe`、`dxcompiler.dll` 及三份许可、`README.txt`、7 份提示词），外加 `nsh` 文件夹的全部产物：`nsh/app.json`、`nsh/bundle.nshc` 与运行期图标资源 `nsh/assets/**`。0.5.0/0.5.1 发布包漏掉了 `nsh/assets`，导致图标不显示且按钮文字偏移，后续版本随 ZIP 一并安装恢复。旧 0.4.0 更新器按旧清单校验并拒绝新布局，因此旧壳到新壳需手动完整解压一次，之后恢复自动更新。
- **旧验证脚本**：`scripts/validate-windows.ps1`、`validate-reference.mjs`、`validate-window-drag.mjs` 依赖旧 Tauri exe / WebView CDP，已随旧壳删除；对应启动指标 `GAME_LAUNCHER_READY_FILE` 仍由 `Desktop.libraryReady` 支持，但新 UI 未调用 `libraryReady`，因此不再自动写启动耗时文件。
- **测试入口**：旧 `tests/*.mjs`（Node 的纯 TS 测试）改为 `desktop/src/*.test.ts` 由 `nsh test desktop` 运行；旧 `npm ci`/`npm run build` 构建步骤移除，桌面端由 `nsh` 构建与打包。
- **发布脚本**：`scripts/sync_version.ps1` 同步根 `Cargo.toml`/`Cargo.lock` 与 `desktop/nsh.json`、`desktop/nsh.lock`、`desktop/ext/desktop-native/Cargo.toml`/`Cargo.lock`；`scripts/build_release.ps1` 校验三处版本后调用 `nsh package --target windows`；`scripts/update_nsh.ps1` 用于升级 nsh CLI 与 nshm 依赖。
