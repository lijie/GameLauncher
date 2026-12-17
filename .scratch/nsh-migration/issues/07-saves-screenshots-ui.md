# 07 存档与截图界面

Status: resolved
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

迁移 `desktop/src/main.rs` 中存档/截图相关命令与 `ui/screenshots.ts`：

- 存档状态、云目录配置与同步、关联游戏、版本列表、快照/恢复并启动、旧版文件夹导入。
- 截图设置、打开截图文件夹。
- 存档弹窗与截图页签的 TSX 重写。

## 验收

- [x] 存档相关命令（`save_*`、`drive_*`、`link_game`）全部可从 TSX 调用。
- [x] 存档弹窗与截图设置界面可用，行为与 Tauri 版一致。

## Answer

- 原生导出：`ext/desktop-native` 的 `choosePath` 补齐 `PathKind`：`screenshots`（选择截图保存位置）、`drive_root`（选择「我的云端硬盘」）、`legacy_save_directory`（选择旧版 Drive 存档目录），标题与旧 `desktop/src/main.rs` 一致；存档/云同步/截图命令（`saveStatus`/`saveSnapshot`/`saveVersions`/`saveRestoreLaunch`/`saveLegacyFolder`/`driveSettings`/`driveConfigure`/`driveSync`/`linkGame`/`screenshotSettings`/`saveScreenshotSettings`/`openScreenshots`）此前已在 `lib.rs` 导出，本票据由 TSX 侧统一接入。新增 Rust 单测 2 个：截图设置与 core 互转并拒绝非法按键（`key > 255`）、存档状态与 Drive 设置的路径映射。
- 纯 TS 逻辑：`src/screenshots.ts`（F1–F24 与字母/数字键码、Ctrl/Alt 门控、无修饰键时非功能键回退 F12、保存前裁剪路径）、`src/saves.ts`（存档状态文案与提示、各按钮可用性、版本列表标题/空提示、Drive 对话框初始状态与按钮文案、关联条目文案与安装选项、`checkDrive` 警告封装）；对应 `src/screenshots.test.ts` 5 个、`src/saves.test.ts` 7 个。
- API 包装：`src/saves-api.ts` 的 `SavesApi` 把 13 个命令映射到原生 `Desktop` 同名方法，`src/saves-api.test.ts` 验证全部调用的参数与返回值。
- 界面：`src/save-dialog.tsx`（云端存档弹窗：读取状态、立即保存版本、重试写入 Drive、选择旧版存档目录并同步、云端/本机/备份版本列表、选择版本恢复并启动（关闭弹窗、速查跟随、状态行「已恢复存档并启动 …」）、操作期间禁用、失败提示）；`src/drive-settings.tsx`（Google Drive 设置弹窗：路径输入/浏览/确认、首次设置不可取消且关闭即停用、跳过/停用与取消按钮、保存与浏览错误）；`src/screenshot-settings.tsx` 与设置页（`src/settings.tsx` 新增「截图」「云同步」区：启用/快捷键/修饰键/保存位置/提示音、恢复默认、浏览、保存与反馈/错误；读取时把无 Ctrl/Alt 的字母/数字键回退为 F12，与旧 `refresh()` 一致；Drive 设置入口与状态行）。
- 游戏库接入：`src/library.tsx` 的「…」菜单新增「打开截图文件夹」「存档」（未归档且有本机安装）与「关联条目」（有本机安装）；工具栏新增「刷新」（重新同步 Drive 并重载库）；启动时读取 Drive 设置：未确认则弹首次设置，已确认且有根目录则同步并重载。`src/library-form.tsx` 的条目选择器加入关联模式（标题「关联游戏条目 · …」、排除源条目、选择目标、两边都有本机安装时选择保留哪份（`gameDetails` 的 executable）、「关联到所选条目」、成功后按目标归档状态重载；加载/关联进行中禁用取消并阻止关闭，不清除 Drive 同步警告），并在打开时先同步 Drive 显示警告。同时修复 `List` 复用单元格导致的旧卡片残留：`GameCard` 改为通过 `item()` 访问器读取游戏、选中与摘要。
- 测试：`nsh test` 124 passed（Rust 17、纯 TS 49、UI 58：`saves.test.tsx` 14 个用例覆盖存档弹窗状态/快照、旧版目录/重试/版本列表/恢复启动、读取失败、截图菜单与失败提示、首次 Drive 设置与浏览确认、启动/刷新同步与失败、条目选择器同步警告、关联条目（安装选择/归档重载、无安装与搜索清除目标）、截图设置（按键门控/回退/重置/浏览/保存、无修饰键字母键读取回退）、截图读取与保存失败、设置页 Drive 取消/停用/错误）；`nsh check` 通过；`npm run build`、`cargo build --locked --workspace` 通过（`target/debug/game-launcher-desktop.exe`）。
- 已知：设置页的 `ToggleGroup` 在 debug 下仍打印 nsh 内部的 "a signal was written in a component body" 警告（与 03/04 已知同源）；`ScreenshotSettings` 的 `key` 为 u16 而 core 为 u8，超出 u8 的值由 `saveScreenshotSettings` 反序列化报错拒绝。
- 人工验收：`nsh run`（在 `desktop-nsh/` 内）或重新打包的 `desktop-nsh/.nsh/out/游戏启动器/游戏启动器.exe`，重点看真实 Drive 目录选择/首次设置、旧版存档目录导入、真实截图设置保存与快捷键冲突校验、恢复存档并启动。
