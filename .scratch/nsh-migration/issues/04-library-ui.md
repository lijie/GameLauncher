# 04 游戏库与详情界面

Status: resolved
Type: implementation
Blocked by: 02, 03

[需求规格](../spec.md) · 决策 2

## 范围

用 TSX 重写 `ui/main.ts` 的游戏库主流程：

- 游戏库网格/列表（虚拟化 `List` + 封面卡片）、选中游戏、详情面板。
- 添加游戏、编辑游戏、归档/取消归档、选择路径。
- 启动游戏（含启动方式选择、启动摘要、游玩记录/时长格式化、游玩历史）。
- 空状态与加载状态、导入本地游戏的入口。

## 验收

- [x] 可浏览游戏库、查看详情、添加/编辑/归档游戏。
- [x] 可启动游戏，并用 `nsh test` 覆盖核心交互（列表、选中、添加）。
- [x] 与 `ui/main.ts` 现有行为对等（不含金手指/存档/截图页签，它们各自票据）。

## Answer

- 页面拆在 `src/`：`library.tsx`（`LibraryPage`：搜索、归档切换、`List` 网格、详情面板、右键/更多菜单、2 秒后台检查、启动与历史弹窗编排）、`library-form.tsx`（添加/配置本机安装的条目选择、添加/编辑/配置本机安装表单）、`library-launch.tsx`（存档接续与金手指受阻的启动选择弹窗、游玩记录弹窗）、`library-api.ts`（`LibraryApi` 接口 + 原生 `Desktop` 包装，惰性打开游戏库）、`format.ts`（游玩时长/日期、参数行、条目搜索、状态与空态文案）、`launch.ts`（启动摘要、工具状态文案、错误文本）、`library-styles.ts`（共享 class）、`library-types.ts`（`GameSummary`）。`shell.tsx` 的游戏库页签接入 `LibraryPage`。
- 对等行为：搜索过滤与状态计数；空态（无条目/无匹配/无归档）与加载态、空库「导入本地游戏」入口；卡片选中、详情（标题、启动按钮与禁用原因、添加时间、最近游玩、累计游玩时长、更多菜单的游玩记录/编辑或配置本机安装/归档或恢复）；添加游戏先经过条目选择（含已归档条目，选中后以「配置本机安装」复用标题）；编辑只提交改动字段；`cover_download_failed` 可重试或保留原封面；表单可分别移除封面；归档后隐藏添加与编辑；启动选择（`needs_choice` 的本机存档/新进度/发布本机进度/版本列表恢复或发布/重新检查）、金手指受阻（`tool_blocked` 的重试/正常启动）、启动摘要（存档提示、使用前恢复点、工具状态）；启动后与后台检查时刷新详情统计与状态计数。`launchGame` 的 `LaunchChoice` 载荷与旧版一致。
- 选择路径：`desktop-native` 新增 `Desktop.choosePath(kind)`（`PathKind`: executable / working_directory / save_directory / cover），用 nsh core 的 `pick_paths(OpenDialog)` 弹原生文件/文件夹对话框并返回路径；标题与过滤器同旧 `desktop/src/main.rs`（`Picker` 只给文件内容、不给路径，所以没走 TSX `Picker`）。
- 未纳入本票据（各自票据）：金手指 / 存档 / 截图 / 速查菜单项与 `tool_blocked` 的「修复」（05/06/07），条目选择中的 Drive 同步提示与关联条目（07），在线封面与卡片真实封面图（08；当前 `has_cover` 卡片以标题占位，`coverUrl` 留待 08 接入），日志/更新（08）。
- 测试：`library.test.tsx` 14 个用例走测试入口 `test/library-harness.tsx` + 内存假库 `test/fake-library.ts`（空态、列表/选中/详情、搜索、添加与路径选择、表单校验、编辑、归档/恢复、选择已归档条目配置本机安装、存档接续与版本恢复、新进度、金手指受阻、启动失败、启动后统计刷新、游玩记录）；`src/format.test.ts` 7 个、`src/launch.test.ts` 4 个；`nsh test` 31 passed（含 2 个 Rust），`nsh check` 通过。
- 已知：启动选择弹窗的版本列表用了 nsh/base 的 `ToggleGroup`，debug 下每次挂载打印两条 nsh 内部的 "a signal was written in a component body" 警告（与 03 的 `Tabs` 同源，不是本应用代码）。
- 人工验收：`nsh run`（在 `desktop-nsh/` 内）或重新打包的 `desktop-nsh/.nsh/out/游戏启动器/游戏启动器.exe`，重点看原生文件/文件夹对话框、真实封面占位与网格自适应列数。
