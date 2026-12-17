# 08 封面、日志与更新界面

Status: resolved
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

- 在线封面：迁移 `desktop/src/online_covers.rs`（5 个命令）与 `ui/online-covers.ts`；HTTPS 封面图加载、缓存、灯光/模糊（硬约束 4）。
- 日志：`logs.rs`（4 个命令）与日志级别设置、打开日志目录。
- 更新界面：`ui/updates.ts` 的「关于与更新」页（自动检查开关、手动检查、进度、立即安装、打开发布页）；底层更新逻辑见 10。

## 验收

- [x] 可从 SteamGridDB 等域名加载封面图并缓存（硬约束 4）。
- [x] 日志级别可设置，能打开日志。
- [x] 更新界面可检查更新、显示进度并触发安装。

## Answer

- 原生导出：`ext/desktop-native/src/covers.rs` 迁移 `desktop/src/online_covers.rs` 的 5 个命令（`coverConfigured`、`configureCoverKey`、`openCoverKeyPage`（仍用 `ShellExecuteW` 打开固定页面）、`searchCoverGames`、`coverGrids`）：API Key 存 Windows 凭据管理器；查询经 HTTPS、禁止重定向；图片地址仅允许 `*.steamgriddb.com`（子域）与 `s3.amazonaws.com/steamgriddb/`，且必须是竖版；600×900 优先、按评分降序、最多 6 张。查询失败以带 `kind`（`configuration`/`request`）与 `message` 的 JS 错误抛出（`LookupError`/`LookupKind`）。`addGame`/`editGame` 增加 `onlineCover` 参数并经 `resolveSelection` 解析：自动推荐封面下载失败只返回 `cover_warning`，手动选择的失败返回 `cover_download_failed`。新增 `coverImage(id)` 返回本地封面 `data:` URL。`ext/desktop-native/src/logs.rs` 迁移 `desktop/src/logs.rs` 的 4 个命令（`logSettings`、`saveLogLevel`、`openLogs`、`uiLog`）：`logs/desktop.log`、`logs.json`、`GAME_LAUNCHER_LOG` 覆盖、5 MB × 5 轮转与 panic 钩子。nsh 桌面宿主及 headless 测试运行器已占用全局 `log` logger，因此 `logs::init` 先尝试 `game_launcher::logging::install`（无冲突时核心 `log::*` 也写入 `desktop.log` 并随级别过滤），失败时退回 nshm 自己的文件 logger（启动、封面、级别切换、UI 记录仍进 `desktop.log`）。新增 DTO `GameMatch`、`Grid`、`OnlineCover`、`LogSettings`。
- 纯 TS 逻辑：`src/covers.ts`（标题 NFC/空白归一化、唯一精确匹配、`游戏名（年份）` 标签、封面路径/占位/预览/移除、按钮文案、自动搜索提示、错误归类、`onlineCover` 载荷）；`src/updates.ts`（自动更新偏好、启动状态与上次结果、失败 toast 规则、检查更新与 500ms 进度轮询、空闲检测、自动/立即安装共用安装循环、日志级别切换、发布页）；`src/activity.ts`（对话框计数与库加载/启动忙碌标记，`appIsBusy()` 作为安装等待门控）。测试 `covers.test.ts`、`updates.test.ts`、`activity.test.ts`。
- API 包装：`src/covers-api.ts`、`src/logs-api.ts`、`src/updates-api.ts` 及对应 `*-api.test.ts`。更新命令层按票据 10 接入；`nativeUpdatesApi()` 在 `Desktop` 尚无更新方法时回退为「当前构建未启用更新」并用 nsh `openUrl` 打开发布页。
- 界面：`src/library-form.tsx` 接入在线封面——新增模式标题失焦后自动搜索唯一精确匹配并选推荐封面、预览图（加载失败隐藏）、「在线找封面/更多封面/配置在线封面」、移除封面、状态行、封面选择弹窗（搜索、匹配列表、候选网格、切换匹配游戏、配置 API Key、缩略图失败显示「封面 N 预览不可用」）与 `CoverSettingsDialog`（保存/清除 API Key、获取 API Key 页）；`cover_download_failed` 提供「保留原封面并保存/不带封面保存」；编辑模式不自动搜索，移除封面不依赖预览是否加载成功。`src/cover-settings.tsx` 提供设置页「在线封面」区。`src/library.tsx` 在游戏卡片显示封面（无封面或失败时用标题占位），选中游戏封面作为模糊环境光（`Image blurRadius=80`、低透明度），本地封面按游戏与重新载入缓存为 data URL，在线缩略图由 nsh `Image` 下载与缓存；`src/library.tsx`/`src/library-api.ts` 传入 `onlineCover`。`src/about-updates.tsx` + `src/settings.tsx` 增加「关于与更新」区：版本、自动检查并安装更新开关（`Storage` 键 `automatic-updates`）、检查更新、下载进度条与状态行、「立即安装 vX」、「更新日志与下载」、详细日志开关、日志目录、打开日志文件夹；`src/shell.tsx` + `App.tsx` 启动时创建并启动更新控制器，窗口底部显示更新提示条（点击进入设置页），根视图上报鼠标/按键活动；`src/app-dialog.tsx` 为所有应用对话框登记打开/关闭状态，自动安装等待 `appIsBusy()` 结束且 15 秒无操作。
- 测试：`nsh test` 167 passed（Rust 25：封面 URL 白名单、竖版过滤/排序/上限、API Key 校验、日志级别保存/拒绝/过滤/私有 logger；`covers.test.tsx` 7 个用例：自动搜索推荐封面并保存、封面选择器搜索/匹配/切换/手选、缺少 API Key 打开设置并在保存后自动搜索、无效 Key 提示与配置入口、封面下载失败保留原封面保存、编辑模式不自动搜索并可移除封面、卡片封面与环境光；`updates.test.tsx` 11 个用例：版本与日志设置、详细日志保存与失败、自动更新开关持久化、关闭偏好不自动检查、未启用更新的构建、上次更新结果、手动检查进度与立即安装、空闲延迟后自动安装、忙碌时等待、已是最新/失败后按钮可用、在线封面设置保存/清除/错误）；`nsh check` 通过；`npm run build`、`cargo build --locked --workspace` 通过（`target/debug/game-launcher-desktop.exe`）。
- 已知：nsh 桌面宿主占用全局 `log` logger 时，核心 crate 的 `log::*` 记录进入宿主的 `app.log`；launcher 自己在 `desktop.log` 记录启动、封面、日志级别与 UI 记录。自动安装的忙碌门控以对话框挂载与库加载/启动标记近似旧 `isBusy()`；旧壳安装时 `document.body.inert` 的整页禁用效果以禁用安装按钮代替。`uiLog` 已导出，但新 UI 的错误均在界面内显示，尚未全局上报未处理的命令/页面错误。应用未声明 `capabilities`（按 nsh 规则保留无限制 HTTP），服务端下载仍由 Rust 校验 HTTPS 与允许主机（硬约束 4）。
- 人工验收：在 `desktop-nsh/` 内 `nsh run` 或重新打包的 `desktop-nsh/.nsh/out/游戏启动器/游戏启动器.exe`，重点看 SteamGridDB API Key 配置/清除、添加游戏自动推荐封面、封面选择器与缩略图、编辑表单移除封面、卡片封面与模糊环境光、日志级别切换与打开日志文件夹、更新界面的检查/进度/立即安装（真实更新命令在票据 10 后可用）。
