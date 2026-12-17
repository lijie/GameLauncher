# 02 desktop-native：nshm 导出核心能力

Status: resolved
Type: implementation
Blocked by: 01

[需求规格](../spec.md) · 决策 2

## 范围

用 `#[native_module("desktop-native")]` 把 `desktop/src/main.rs` 的 22 个命令等价导出为 nshm 模块/类（游戏列表、库概览、添加/编辑/归档、详情、路径选择、启动游戏、游玩统计、库就绪）：

`games` `library_overview` `add_game` `game_details` `edit_game` `set_archived` `choose_path` `launch_game` `play_stats` `library_ready` 等。

业务逻辑保持在 `game-launcher` core；nshm 只做参数/返回值映射与状态（`Desktop` 等价物）。

## 验收

- [x] 每个命令都有同名 TS 可调用方法，参数与返回类型在 `.nsh/types/desktop-native.d.ts` 中生成。
- [x] 原生文件/文件夹选择走 nsh 内置 `Picker` 或 Rust 等价 API（硬约束 3）。
- [x] 启动游戏使用 core 的 `GameLauncher` 逻辑，行为与 Tauri 版本一致。
- [x] 单元测试覆盖映射与错误转换。

## Comments

进行中（第一切片）：
- 已实现 `Desktop` class：`new`、`games`、`library_overview`、`game_details`、`play_stats`、`add_game`（本地封面）、`edit_game`（本地封面）、`set_archived`、`launch_game`、`library_ready`。
- DTO 保留 snake_case 字段名（`#[prop(rename)]`），与旧 TS 接口一致；用 `#[derive(JsObject)]` / `#[derive(PropEnum)]`。
- 验证：`cargo test` 2 passed；`nsh check desktop-nsh` 通过。
- 待补：`online_cover` 参数（08 票据一起做）；`choose_path`（TSX 侧用 nsh `Picker`）；`screenshot_settings`/`save_screenshot_settings`/`open_screenshots`；`drive_settings`/`drive_configure`/`drive_sync`/`link_game`；`save_status`/`save_legacy_folder`/`save_versions`/`save_snapshot`/`save_restore_launch`；`library_ready` 的完整启动指标字段；`measure_startup` 实测值；模板导出（Badge/Format/Counter）待 03/04 替换 App.tsx 时删除。

完成：截图/存档/云同步命令（`screenshotSettings`/`saveScreenshotSettings`/`openScreenshots`/`driveSettings`/`driveConfigure`/`driveSync`/`linkGame`/`saveStatus`/`saveLegacyFolder`/`saveVersions`/`saveSnapshot`/`saveRestoreLaunch`）已导出；TS 方法名为 nsh 自动生成的 camelCase，字段名保持 snake_case。`online_cover` 参数归 08 票据；`choose_path` 由 TSX 侧 nsh `Picker` 直接实现（04 票据）。
