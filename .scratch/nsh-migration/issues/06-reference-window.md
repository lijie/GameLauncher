# 06 金手指速查悬浮窗

Status: resolved
Type: implementation
Blocked by: 02, 03, 05

[需求规格](../spec.md) · 硬约束 1

## 范围

迁移 `desktop/src/reference.rs`（8 个命令）与 `ui/reference-window.tsx`、`ui/reference.ts`：

- 独立第二窗口（`<Window id="reference">`），内容为「金手指速查」。
- 悬浮窗能力：置顶（`level: "floating"`，可持久化开关）、透明度（view 级 opacity，范围 0.3–1）、全局快捷键（`GlobalShortcut`）、拖拽定位、按游戏跟随/选择/隐藏。
- 窗口位置/尺寸持久化与多显示器适配。

## 验收

- [x] 速查窗可作为独立窗口打开，能置顶、调透明度、拖拽定位（硬约束 1）。
- [x] 全局快捷键可在切换/退出游戏后依然打开速查窗。
- [x] 设置持久化，主窗口与速查窗可互相触发更新。

## Answer

- 原生导出：`ext/desktop-native/src/reference.rs` 把旧的 8 个命令的责任迁到 `Desktop`：`referenceState`（布局）、`referenceSheet`、`referenceGames`（未归档条目）、`referenceChoose`、`referenceFollow`、`referenceCheckShortcut`、`referenceConfigure`、`referenceFullscreen`；`reference_open`/`reference_hide`/`reference_state` 里的窗口与运行时状态改由 TSX 通过 nsh 驱动。布局用 core `game_launcher::reference::Layout` 读写 `reference.json`（默认 0.92 / 置顶 / Ctrl+Alt+F1）；校验透明度 0.30–1、快捷键格式及与截图快捷键冲突；`referenceFullscreen` 用 `SHQueryUserNotificationState` 识别 Direct3D 独占全屏。新增 `ReferenceShortcut` DTO；Rust 单测 6 个覆盖默认/损坏回退、配置持久化与校验、截图键冲突、跟随游戏、过滤归档、按游戏/默认版本生成速查表。
- 纯 TS 逻辑：`src/reference.ts` 从 `ui/reference.ts` 迁入（`shortcutLabel`、`keyOptions`、`collisions`、`latestOnly`、`minOpacity`、类型），新增 `keystrokeOf`（生成 `GlobalShortcut` 键串如 `ctrl+alt+f1`）；`src/reference.test.ts` 5 个用例。
- 控制器与窗口：`src/reference-controller.ts` 是主窗与速查窗共享信号的单一控制器（打开/激活、布局、游戏、全屏、切换键错误 `toggleKeyError`；`start`/`follow`/`openFor`/`hide`/`toggle`/`choose`/`configure`），`src/reference-api.ts` 包装原生方法；`start()` 读取的持久化状态不会覆盖读取期间已发生的跟随/选择/配置。`src/reference-window.tsx` 的 `ReferenceScene` 声明第二窗口 `<Window id="reference">`：420×640、最小 260×160、隐藏标题栏 + 自绘控件、`level` 随 `on_top` 在 `floating`/`normal` 间切换、透明 + `restoreBounds`、`closeOnPress=false`、`activate` 区分全局键显示（不抢焦点）与启动器打开（聚焦）；内容移植旧速查窗（游戏切换、置顶、设置、隐藏、全屏/切换键错误/快捷键冲突提示、资源/功能/文本秘籍与复制、设置面板的透明度滑块 30–100、切换键开关 + 修饰键 + 按键选择）。根视图 `style.opacity` 承载 view 级透明度（0.3–1），设置面板拖动滑块时即时预览、取消恢复已保存值；标题栏 `desktop={{ windowDrag: true }}` 拖动窗口；位置/尺寸与多显示器回位由 nsh `restoreBounds` 的 placement 适配（替代旧 `recover` 逻辑）。
- 全局快捷键：启动时恢复保存的键；校验或注册失败显示「切换键未生效：…」；保存时先校验再注册新键、成功后释放旧键，被占用/失败保留旧键；关闭开关释放按键。
- 主窗口接入：`App.tsx` 同时声明主窗口与 `ReferenceScene` 并调用 `reference.start()`，关闭主窗口时 `Application.quit()`。`Shell` 向游戏库与金手指页注入 `onOpenReference`/`onFollowReference`：游戏库「…」菜单新增「金手指速查」、启动成功后 `follow` 当前游戏；金手指页聚焦游戏时显示「速查」按钮；失败按旧文案显示。
- 测试：`nsh test` 95 passed（Rust 15、纯 TS 36、UI 44：`reference.test.tsx` 9 个用例覆盖独立窗口（含 420×640 初始尺寸）/切换游戏/置顶与透明度滑块（含拖动预览与取消恢复）/全局键不抢焦点与启动器聚焦/切换键更改与占用/截图键冲突/冲突标记与复制/全屏与读取失败/主窗 follow 更新已开速查窗/慢速 saved state 不覆盖已打开的游戏；`library.test.tsx` 20 个、`cheats.test.tsx` 11 个含速查菜单与按钮）；`nsh check` 通过；`npm run build`、`cargo build --locked --workspace` 通过（`target/debug/game-launcher-desktop.exe`）。
- 已知：headless 环境不派发 `GlobalShortcut.register` 的答案，单测用假注册表覆盖键位注册/释放/占用失败，真实全局键需人工验收；headless 驱动滑块须拖拽 thumb（`label:透明度`），按 track 不触发 change；位置/尺寸恢复与多显示器回位走 nsh `restoreBounds`，单测只验证声明的初始尺寸，跨启动恢复需人工验收；`GlobalShortcut.register` 只返回成功与否，注册失败统一提示「已被其他程序占用」。
- 人工验收：`nsh run`（在 `desktop-nsh/` 内）或重新打包的 `desktop-nsh/.nsh/out/游戏启动器/游戏启动器.exe`，重点看：全局键在游戏切换/启动后仍能显示速查窗且不抢焦点、置顶开关、透明度观感、标题栏拖拽与多显示器位置记忆、独占全屏提示。
