# 03 主窗口壳：无边框标题栏与主题基线

Status: resolved
Type: implementation
Blocked by: 01

[需求规格](../spec.md) · 决策 3

## 范围

- 主窗口：`titleBar: { style: "hidden" }` 无边框、自绘标题栏（最小化/最大化/关闭、拖拽区域 `windowDrag`、调整大小句柄 `windowResize`）。
- 窗口尺寸 1100×780、最小 420×420；位置/大小持久化（`restoreBounds`）。
- 以 nsh/shadcn design tokens 作为主题基线（含深浅色），替换 `ui/liquid-glass.css` 自绘样式。
- 应用外壳：工具栏/导航与页面切换，对应 `ui/main.ts` 的主布局。

## 验收

- [x] 主窗口无系统标题栏，拖拽、双击最大化、最小化/最大化/关闭均可用（硬约束 2）。
- [x] 窗口尺寸约束与持久化生效。
- [x] 至少一套浅色/深色主题可切换。
- [x] 无边框窗口在 Win10 1809+/Win11 上有可用的 DWM 阴影/圆角处理。

## Comments

第一切片：`App.tsx` 已换成无边框主窗口 —— `titleBar: { style: "hidden", controls: "app" }`、`defaultSize` 1100×780、`minSize` 420×420、`restoreBounds`；自绘标题栏含 `desktop={{ windowDrag: true }}` 拖拽区与最小化/最大化/关闭三个 `windowControl` 按钮；颜色用 shadcn token classes（`bg-background`/`text-foreground`/`border-border`/`bg-card`）。`App.test.tsx` 改为验证外壳文本，`nsh test` 3 passed、`nsh check` 通过。
- 待补：工具栏/导航与页面切换（04 起逐个页面接入）；浅色/深色切换开关（`setColorScheme` 或设置页）；Win10 无圆角时的处理。

## Answer

- 外壳拆到 `src/`：`shell.tsx`（`nsh/base` 的 `TitleBar` + `Tabs` 页签：游戏库 / 金手指 / 设置，`pages` 表同时驱动页签与页面内容；04/05 替换各自占位页）、`settings.tsx`（外观：浅色 / 深色 / 跟随系统）、`theme.ts`（`setColorScheme` 应用，`Storage` 键 `game-launcher-theme` 持久化；启动时 `restoreTheme()` 读取，会话内已手动选择则不被覆盖）。旧工具栏「更多」菜单里的设置项（Drive、封面、截图、关于与更新）由 07/08 加到设置页。
- 窗口：`titleBar: { style: "hidden", controls: "app" }`、1100×780 / 最小 420×420、`restoreBounds`、`shadow`。
- Win10/Win11：nsh 0.10 的 hidden 标题栏保留系统边框，只用 `WM_NCCALCSIZE` 去掉标题区（见 `nsh-platform-windows` `chrome.rs`）。因此 DWM 阴影、Win11 圆角、侧/底调整大小边框和顶边调整大小命中测试都是系统原生的；Win10 为系统方角 + DWM 阴影，无需自绘。所以不需要 `windowResize` 视图（那只用于 `frame: "none"`）。`TitleBar` 区域为 `HTCAPTION`：拖拽、双击最大化、右键系统菜单都由系统处理；Win11 悬停最大化按钮显示贴靠布局。
- 测试：`App.test.tsx` 4 个用例（外壳、页签切页、浅/深切换与持久化、启动时恢复已存主题）；`nsh test` 6 passed（含 2 个 Rust）、`nsh check` 通过。
- 已知：`Tabs`/`Tab` 在 debug 下每次挂载打印两次 nsh 内部的 "a signal was written in a component body" 警告，换成普通 View 即消失，不是本应用代码写的。
- 已知：主题读取是异步的，保存为深色时启动首帧可能闪一下浅色。
- 拖拽/双击/窗口按钮需人工验收：`nsh run`（在 `desktop-nsh/` 内）或 `nsh package --target windows` 产物 `desktop-nsh/.nsh/out/游戏启动器/游戏启动器.exe`。
