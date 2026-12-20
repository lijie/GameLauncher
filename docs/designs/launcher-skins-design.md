# 内置皮肤架构与首套动态皮肤「青瑶素月」技术设计

*   **Author:** andrewli
*   **Status:** Draft (Resolved after Goldfish Review)
*   **Date:** 2026-12-20

--------------------------------------------------------------------------------

## Overview

本设计文档定义 Windows 桌面端游戏启动器（`desktop/`，基于 `nsh` 框架）的**内置皮肤架构**与首套内置动态皮肤**「青瑶素月」**。现有外观系统仅通过 [theme.ts](../../desktop/src/theme.ts) 切换 Material 3 的浅色、深色或跟随系统三种静态配色，无法支撑自定义材质表面、动态背景、局部装饰纹样或交互微动效。

本方案将外观能力升级为“内置皮肤注册表 + 三层轻量化皮肤契约（全量双套 Token、语义表面配方、有限无状态装饰槽位）”，在保持现有核心布局与多窗口稳定性的前提下，随版本内置发布「青瑶素月」，为后续新增内置风格皮肤建立无需改动业务页面的统一基础。

### 上下文与术语说明

*   **`nsh` 桌面框架**：编译为 `bundle.nshc` 并绑定本地 Rust 扩展 `desktop-native`；提供细粒度信号响应式、原生 `<Shader>`（WGSL）、`setTheme()` 运行时 Token 替换、`StateStyleProps`（`hoverStyle`/`activeStyle` 等）、`Animated` 原生线程动画与 headless 测试驱动 `nsh test desktop`。
*   **「青瑶素月」参考原型**：视觉目标来自作者提供的 Gemini HTML5 Canvas 网页原型与设计规范（月白宣纸、青瑶渐变、砂金细边、流云丝带、月环与浮游金尘），本文将其适配到当前完整多页面/多窗口桌面应用布局，不沿用旧原型布局。
*   **启动与更新握手**：`App.tsx` 同步调用 `nativeDesktop()`（取得单实例锁并执行更新器初始化），随后异步启动 `reference.start()`（注册全局快捷键与置顶「速查窗口」）与 `updates.start()`（在 `--update-trial` 试运行模式下完成健康检查并写出 `ready` 标志）。
*   **`chosen` 并发保护标志**：[theme.ts](../../desktop/src/theme.ts) 既有模块级标志；若用户在异步 `Storage.getItem()` 返回前已手动切换外观，`restoreTheme()` 不覆盖当前会话选择。
*   **双滚动条并存**：主页面横向轮播 `<Scroll scrollbar={false}>` 隐藏原生滚动条并显式挂载定制 `<Scrollbar>` 组件；其余纵向列表使用 `Scrollbar.setTheme()` 配置的全局内置滚动条样式。
*   **日志封装与工具链**：共享日志通道复用 [logs-api.ts](../../desktop/src/logs-api.ts) 的 `LogsApi.uiLog`（底层调用 `Desktop.uiLog`）；本地构建、测试与打包工具链约定见 [AGENTS.md](../../AGENTS.md)。

## The Problem

当前桌面端界面在尝试引入类似「青瑶素月」（水墨云雾/月环/丝带/金尘动态背景、毛玻璃玉牌表面、多层内外阴影、砂金描边与衬线标题）这类富表现力皮肤时，存在五类具体阻碍：

1. **现有主题层过于单薄且存在跨窗口耦合**：[theme.ts](../../desktop/src/theme.ts) 仅调用 `setColorScheme("light" | "dark" | "system")` 切换 [nsh.json](../../desktop/nsh.json) 中 39 个静态颜色键（外加 `cssVars.theme.radius: "1rem"`）。`nsh` 的 `setTheme()` 虽然支持运行时替换全局 `cssVars`，但会同时作用于主窗口、`ReferenceScene`（透明置顶「速查窗口」，叠加用户可调 30%–100% 整窗透明度）与 `GuideScene`（无动态背景的独立「攻略窗口」）。如果直接把低不透明度毛玻璃色写进全局面板 Token，会破坏置顶速查窗口和模态弹窗的可读性；而在 Windows 深色模式下选择浅色调皮肤若不同步 `setColorScheme`，原生弹窗与系统标题栏会出现明暗撕裂。
2. **样式高度碎片化且混用两套 Token**：全仓 TSX 同时依赖 `md-sys-color-*` 与 shadcn Token（`nsh.json` 39 个颜色键加框架自动补齐的 `chart-1..5` 与 `sidebar*` 13 个键，在 [tokens.d.ts](../../desktop/.nsh/types/nsh/tokens.d.ts) 中共 52 个颜色键 + `radius: number`）；共享样式文件（[library-styles.ts](../../desktop/src/library-styles.ts)、[cheat-ui.tsx](../../desktop/src/cheat-ui.tsx)）主要导出静态字符串常量，无法按皮肤动态表达渐变背景、多层阴影、毛玻璃滤镜或有限装饰槽位。同时 `nsh` 没有 CSS `::after` 伪元素、`borderImage` 与自定义 `@keyframes`，`ViewStyle` 也不支持 `fontFamily` 继承；直接往业务页面塞 `if (skin === ...)` 会导致 `O(皮肤数 × 页面数)` 的维护失控。
3. **既有页面图层与盒模型冲突**：[library.tsx](../../desktop/src/library.tsx) 当前在页面内渲染全屏模糊封面光晕 `cover-light`（`blurRadius={80}`），会直接盖在 `Shell` 级动态背景上染污画面；`GameCard` 的 `overflow-hidden` 与轮播顶部 `pt-1` 会裁切卡片上浮和金光外框，且 `library-list` 纵向仅余约 10px 空间（受 [library.test.tsx](../../desktop/library.test.tsx) 在 `1100×600` / `1100×780` 下的几何断言约束）。
4. **Windows 端动效与毛玻璃性能及停帧边界未确立**：在 144Hz–240Hz 显示器上，直接读 `nsh.time` 的全分辨率 `<Shader>` 以及叠加多层 `backdropFilter` 存在显著 GPU 填充开销风险；同时 Windows 上无边框窗口化游戏或双屏场景不会触发系统遮挡停止渲染，应用级 `lifecycle()` 在操作副窗口时也不会切出 `active` 状态，必须基于 `Window.get("main")?.state()` 主动停帧。
5. **可读性与自更新试运行稳定性缺位**：砂金 `#BC9B6C`（对比度 2.40:1）与青瑶 `#7A9493`（对比度 2.98:1）在月白底 `#F3F6F5` 上均低于 WCAG AA 正文对比度（4.5:1）；自更新器 [game-launcher-updater.rs](../../src/bin/game-launcher-updater.rs) 依赖 `--update-trial` 握手，如果皮肤初始化或 Shader 错误未妥善捕获并阻塞 `updates.start()` 写出 `ready`，新版会被回滚。

**解决方向**：在不引入外部插件沙箱和零 Rust 改动的前提下，通过「全局实色底座 Token + 主窗口玻璃表面配方 + 4 个受限无状态装饰槽位 + 单一核心主按钮扫光包装组件」解耦皮肤与业务页面，用主窗口级暂停控制器停止提交背景渲染帧，先通过 4 项 Windows 真机 Spike 验证渲染与性能底线，再落地架构重构与「青瑶素月」。

## Goals

*   **可扩展的内置皮肤契约**：建立类型安全的内置皮肤注册表与三层皮肤契约，使得新增下一套内置皮肤仅需新增独立皮肤模块并在注册表登记，对游戏库、金手指、设置、攻略与速查页面的业务逻辑改动为 0。
*   **平滑共存与本机持久化**：新皮肤在「设置 → 外观」中与「浅色 / 深色 / 跟随系统」平级共存，仅保存在本机 `Storage`（不同步云端），未知或已下线皮肤 ID 无异常回退至 `"system"`，切回默认外观完整恢复 `nsh.json` 原始主题与系统滚动条。
*   **完整交付首套动态皮肤「青瑶素月」**：适配当前多页面完整功能布局（游戏库、金手指、设置、弹窗/菜单/提示条及双副窗口），保留 4 层缓慢动态背景（青瑶水墨雾气、呼吸月环、流云丝带、金箔星尘）、4 个无状态局部装饰槽位（背景、顶栏云纹、选中卡片金角与发光、详情卡水印与内框）、核心主按钮悬停扫光及毛玻璃目标态，并具备确定性静态兜底。
*   **跨窗口视觉一致且可读性不退化**：主窗口内所有页面共享 `Shell` 底层单一动态背景与统一材质；独立副窗口（「攻略窗口」与置顶「速查窗口」）实时同步配色与高可读实色底座，绝不运行第二份背景动画，且不破坏「速查窗口」既有的用户透明度控制。
*   **低开销与确定性自动停帧（零 Rust 改动）**：在主窗口失焦、最小化、不可见、系统开启 `reduceMotion()` 或用户在「设置 → 外观」手动暂停时，停止提交背景 Shader 渲染帧，空闲 GPU 占用回落至静态默认主题基线；临时自动暂停不覆盖用户手动偏好。
*   **无障碍对比度与容错降级**：所有正文与关键标签满足 WCAG AA 对比度（≥ 4.5:1，大号文字/关键图标 ≥ 3:1），高危语义沿用 `destructive` token（深绛红 `#A62C2B` / `#FFFFFF`）；任何 `setTheme` 异常、无 GPU（`!shadersAvailable()`）或 `<Shader onError>` 均静默降级、经 `LogsApi.uiLog` 记录边沿日志，且永不阻塞 `--update-trial` 更新握手。
*   **零包体字体策略与前置真机验证**：v1 不捆绑中文字体文件（便携版包体零字体增量），衬线标题使用系统字体回退栈；进入正式实现前完成 4 项 Windows 真机技术 Spike 并给出量化 Pass/Fail 验收记录。

## Non-Goals

*   **外部皮肤插件系统**：不支持第三方或用户以运行时脚本/外部压缩包形式导入自定义皮肤，不建设插件沙箱、加载器或皮肤商店。
*   **皮肤偏好云同步**：皮肤选择与动效暂停状态不写入 SQLite 或 Google Drive 同步目录，保持仅本机生效。
*   **单皮肤明暗双变体**：不要求每套内置皮肤同时提供浅色与深色两套配色，每套皮肤声明固定基准极性（`baseColorScheme`）。
*   **跨进程游戏运行态轮询**：不在 `ext/desktop-native` 或核心 Rust 库中新增活跃游戏会话查询/轮询接口（接受“双屏模式下副屏运行游戏且主屏主动聚焦启动器时需手动暂停”的已知边界）。
*   **独立 warning/success 语义 Token 扩充**：v1 不向 `nsh.json` 或业务页新增独立琥珀棕/竹青语义徽章 Token（相关页面目前仅使用 `destructive` 与 `primary`，扩充移入 Future Improvements）。
*   **v1 捆绑中文字体**：首期不打包 Noto Serif SC 等大体积 CJK 字体文件，也不引入第三方开源字体许可证打包流程。
*   **顶栏常驻动效开关**：不在 `AppTopBar` 顶栏新增动效暂停图标按钮，开关统一收口在「设置 → 外观」。
*   **变更业务信息架构或引入音视频背景**：皮肤不修改页面导航、业务表单、交互流程，不引入视频背景或交互音效。
*   **子页面/副窗口逐页定制特效**：金手指页、设置页、攻略窗口与速查窗口不定制专属插画特效，也不挂载独立动态背景。

## Open Questions

以下技术决策均已在 `Technical Plan (Architecture)` 中锁定，仅保留 Stage 0 Windows 真机 Spike 实测门禁待实现编码前完成：

*   **Spike 1 门禁**：4 层「青瑶素月」WGSL `<Shader renderScale={0.5}>` 在 1080p/150% 与 1440p 下的相对 GPU 增幅、`perfStats().dropped`、冷启动 `paused={true}` 是否渲染完整静止首帧、暂停/恢复相位连续性，以及原生 `Popover`/`Select` 弹出时 `Window.get("main")?.state().focused` 的实际变化。
*   **Spike 2 门禁**：动态 `<Shader>` 上多层 `backdropFilter: blur(12-16px)` 的圆角裁剪与横向轮播滚动掉帧率（一次性决定「青瑶素月」`"glass"` 配方默认采用 `blur` 还是 `translucent-solid`）。
*   **Spike 3 门禁**：Windows 100%/150% DPI 下多层 `inset boxShadow`、`backgroundImage` 渐变、`<Canvas>` + `Path2D` 纹饰清晰度与 `Scrollbar.setTheme()` 的真实表现。
*   **Spike 4 门禁**：DirectWrite 下系统衬线回退栈的中英日混排标题观感、暗色游戏上方浅底「速查窗口」可读性，以及同步 `mount()` 冷启动异步恢复主题时是否出现肉眼可感知的首帧闪烁（FOUC）。

## Critical User Journeys (CUJs)

### CUJ 1: 切换内置皮肤「青瑶素月」并跨页、跨窗口持久化生效

*   **Given**: 启动器运行在 Windows 系统（包含 Windows 系统本身处于深色模式的场景），当前外观为「跟随系统」，用户已打开主窗口及可选的「攻略窗口」/「速查窗口」。
*   **When**: 用户进入「设置 → 外观」，查看各外观选项（含色板预览、明暗/动效标识及「仅保存在本机，不同步」提示），选择「青瑶素月」，随后在游戏库、金手指、设置页之间切换，打开任意弹窗，并重启启动器。
*   **Then**:
    1. 全局配色在 `setTheme()` 成功后于同一 `batch()` 内原子切换为「青瑶素月」浅色极性（`setColorScheme("light")` + `Scrollbar.setTheme(...)`），系统原生弹窗与攻略窗口标题栏不再呈现黑底割裂。
    2. 主窗口三页共享 `Shell` 底层同一份连续运行的动态背景，切页动画不重置；游戏库展示选中卡片金边发光、详情卡水印与内框、`play-game`/`add-game` 悬停扫光及主题滚动条；金手指与设置页继承一致的配色、玉牌材质与 WCAG AA 文字对比度，高危操作色清晰可辨。
    3. 已打开的「攻略窗口」与「速查窗口」实时同步青瑶静态高可读实色表面，且不启动第二套背景动画。
    4. 重启后异步恢复「青瑶素月」及本机动效偏好；切回「浅色 / 深色 / 跟随系统」时完整恢复 `nsh.json` 原始主题、系统滚动条并卸载背景动效。

### CUJ 2: 动效自动停帧与「设置 → 外观」手动暂停控制

*   **Given**: 主窗口当前启用「青瑶素月」，背景动效正常运行。
*   **When**:
    *   场景 A：用户点击其他程序（如启动全屏/无边框游戏）、最小化主窗口，或将焦点切换到「攻略窗口」/「速查窗口」；随后切回主窗口。
    *   场景 B：用户在「设置 → 外观」取消勾选「启用背景动效」复选框，重启后再次打开。
    *   场景 C：Windows 系统开启“减弱动态效果”（`reduceMotion() === true`）。
*   **Then**:
    1. 场景 A 中，主窗口失焦或最小化后立即停止提交背景 Shader 渲染帧（空闲 GPU 占用回落至静态默认主题基线），用户保存的手动动效开关状态保持不变；切回主窗口聚焦后，动效从暂停时记录的 `u_time` 相位平滑续播，无明显跳变。
    2. 场景 B 中，背景立即冻结在构图完整的静止帧，该偏好持久化到独立本机存储键 `"game-launcher-skin-motion-paused"`，重启后仍以完整静止首帧呈现；切换到「浅色 / 深色 / 跟随系统」时，设置页自动隐藏该复选框。
    3. 场景 C 中，无论手动开关原状态如何，动效保持静止，复选框显示禁用未选中态并在「设置 → 外观」显示内联说明（“已随系统减弱动态效果暂停”），不出现点击无反应的静默失效。

### CUJ 3: 游玩期间呼出置顶「速查窗口」与「攻略窗口」

*   **Given**: 启动器启用「青瑶素月」，用户已配置游戏金手指与攻略，并将「速查窗口」透明度设为自定义值（例如 80%）。
*   **When**: 用户从游戏库启动游戏，进入游戏后通过全局切换键呼出置顶「速查窗口」，或打开「攻略窗口」查看流程节点。
*   **Then**:
    1. 游戏启动后主窗口失焦，主窗口背景动效自动停帧，不与游戏争夺 GPU。
    2. 「速查窗口」渲染在高可读实色青瓷底座上，窗口整体透明度严格保持用户设置的 80%（不叠加低不透明度毛玻璃导致双重透明发糊），快捷键与文本清晰可读。
    3. 「攻略窗口」保持青瑶静态实色配色与清晰的 `destructive`/`primary` 语义提示，无额外动态背景开销。

### CUJ 4: 异常硬件、配置损坏与版本回滚的容错降级与自更新安全

*   **Given**: 启动器运行在无 GPU / 远程桌面环境（`shadersAvailable() === false`），或遇到 WGSL 运行时报错（`<Shader onError>`），或自更新后首次进入 `--update-trial` 试运行，或从新版回滚到旧版 / 存储中存在未知皮肤 ID。
*   **When**: 启动器启动或切换至「青瑶素月」。
*   **Then**:
    1. 无 GPU 或 `<Shader onError>` 时不抛出未捕获异常、不阻塞 `updates.start()` 写出 `ready`，背景静默降级为青瑶静态渐变底色，`Shell` 自动将 `SurfaceContext` 切至 `"solid"` 实色玉白面板，并在 `LogsApi.uiLog` 记录一次 `warn`/`error` 边沿日志。
    2. `setTheme()` 若遇非法值抛出异常，在提交任何信号/颜色方案/滚动条前即捕获并回退默认状态（确保不留半应用分裂态），记录错误日志，界面保持完全可用。
    3. 存储中存在未知或已移除皮肤 ID 时，静默回退至 `"system"`，确保版本回滚与升级零白屏。

## Technical Plan (Architecture)

本架构采用“**内置皮肤注册表 + 三层轻量化契约 + 双层窗口材质隔离 + 单一 `Window.get("main")?.state()` 动效暂停控制器**”，零 Rust 改动，所有代码落在 `desktop/` 内。

### 1. 整体分层与数据流

```text
  Storage ("game-launcher-theme", "game-launcher-skin-motion-paused")
                 │
                 ▼ (App.tsx: 同步 nativeDesktop() → bindThemeLogger(nativeLogsApi().uiLog)
                    → 异步发起 reference.start() / updates.start() / restoreTheme()
                       / restoreMotionPreference() → 同步 mount())
       ┌──────────────────────────────────────────────────────────────────┐
       │  Skin Registry & Appearance Controller (desktop/src/theme.ts)    │
       │  - AppearanceId = "system" | "light" | "dark" | "qingyaosuyue"   │
       │  - applyAppearance: 先 try { setTheme(skin.theme) } 成功后再     │
       │    batch(): setColorScheme + Scrollbar.setTheme + signal         │
       └───────────────────┬─────────────────────────────┬────────────────┘
                           │ (nsh 全局生效)               │ (Reactive Signals)
        ┌──────────────────┴──────────┐                  ▼
        │                             │   ┌──────────────────────────────────┐
        ▼                             ▼   │ BackdropMotionController         │
  MainWindow (零改动)           Secondary │ Inputs: skinHasAnimatedBackdrop, │
  Window.get("main")?.state()   Windows   │   Window.get("main")?.state(),   │
  (focused/minimized/visible)   (Guide,   │   reduceMotion(), userPaused,    │
        │                       Reference)│   shadersAvailable(),            │
        ▼                       零代码改动│   shaderFailed                   │
  Shell                         (默认     │ Outputs: shouldAnimate(),        │
  ├─ SurfaceContext.Provider    "solid",  │   renderMode ("none"|"shader"|   │
  │  value = renderMode ===     无 Shader)│   "static"), pauseReasons[]      │
  │    "shader" ? "glass" : "solid"       │   (边沿经 LogsApi.uiLog 输出)    │
  ├─ 底层 zIndex=0（互斥替换原有双色渐变） └──────────────────────────────────┘
  │  ├─ activeSkin() === null → 原双色渐变 View
  │  └─ activeSkin() !== null → skin.ornaments.backdrop({
  │       paused: () => !motion.shouldAnimate(),
  │       renderMode: () => motion.renderMode() === "shader" ? "shader" : "static",
  │       onShaderError })
  ├─ LibraryPage (cover-light 受 allowCoverAmbientLight 仲裁;
  │               play-game / add-game 使用 <SkinPrimaryButton>)
  ├─ CheatsPage  (共享 Shell 背景与 SurfaceContext)
  ├─ AppDialog   (统一注入 dialogRecipe())
  └─ SettingsPage (AppearanceSection: ToggleGroup + Checkbox)
```

### 2. 三层皮肤契约（`SkinDefinition`）

皮肤契约定义在 `desktop/src/skins/types.ts`，单文件注册表合并在 `desktop/src/skins/index.ts`（首期仅含 1 套皮肤，不另拆 `registry.ts`），不创建镜像复制默认 Material 3 class 的 `default-skin.ts`（`activeSkin() === null` 时直接使用既有默认样式）。禁止任何业务页面按 `skinId` 写条件分支。

```ts
export type BuiltinSkinId = "qingyaosuyue";
export type AppearanceId = "system" | "light" | "dark" | BuiltinSkinId;
export type SurfaceMode = "glass" | "solid";
export type PauseReason =
  | "reduce_motion"
  | "user_paused"
  | "window_unfocused"
  | "window_minimized"
  | "window_hidden";

export interface SkinRecipe extends StateStyleProps<ViewStyle> {
  /** 与现有 Tailwind class 组合的静态/语义类字符串。 */
  class: string;
  /** nsh ViewStyle（渐变、纯色 borderColor、多层 boxShadow、backdropFilter 等）。 */
  style?: ViewStyle;
}

export interface TextRecipe {
  class: string;
  style?: TextStyle;
}

export interface DialogRecipe extends SkinRecipe {
  backdropClass: string;
}

export interface ScrollbarRecipe {
  trackClass: string;
  trackStyle?: ViewStyle;
  thumbClass: string;
  thumbStyle?: ViewStyle;
}

export interface PrimaryButtonSheenConfig {
  /** 悬停斜向扫光高亮色，如 rgba(229, 209, 168, 0.28)。 */
  color: string;
  /** 扫光过渡时长（ms），默认 550。 */
  durationMs: number;
}

export interface SkinDefinition {
  id: BuiltinSkinId;
  label: string;
  subtitle: string;
  /** 预览色板（Settings 选项渲染用）。 */
  previewColors: readonly [string, string, string];
  /** 固定基准极性，用于 setColorScheme()，消除系统深浅割裂。 */
  baseColorScheme: "light" | "dark";
  hasAnimatedBackdrop: boolean;
  /** 控制 LibraryPage 是否允许渲染原有封面漫反射 blurRadius=80 光晕。 */
  allowCoverAmbientLight: boolean;
  /** Tier 1: 全量覆写 Tokens（由 compileSkinTheme 生成，light/dark 键集对称且为实色底座）。 */
  theme: Theme;
  /** 全局 Scrollbar.setTheme() 配方；null 表示恢复系统默认。 */
  scrollbarTheme: ScrollbarTheme | null;
  /** 可选的核心主按钮悬停扫光配置（仅由 <SkinPrimaryButton> 消费）。 */
  primaryButtonSheen?: PrimaryButtonSheenConfig;
  /** Tier 2: 10 项需要 style/TextStyle 的核心语义表面与排版配方。 */
  recipes: SkinRecipes;
  /** Tier 3: 4 个有限、可空、无状态、pointerEvents="none" 且不改布局的装饰槽位。 */
  ornaments: SkinOrnaments;
}

export interface SkinRecipes {
  topBar(mode: SurfaceMode): SkinRecipe;
  plaque(mode: SurfaceMode): SkinRecipe;        // 详情面板 / SettingsCard / cheat card
  card(mode: SurfaceMode): SkinRecipe;          // 未选中 GameCard
  cardSelected(mode: SurfaceMode): SkinRecipe;  // 选中 GameCard（2px 金边 + 光晕 + 抬升）
  primaryButton(): SkinRecipe;                  // 含 hoverStyle/activeStyle/disabledStyle
  dialog(): DialogRecipe;                       // 弹窗主体（恒实色底座）+ backdropClass
  divider(): SkinRecipe;                        // 渐变细分割线
  carouselScrollbar(): ScrollbarRecipe;         // 横向轮播显式 <Scrollbar>
  carouselContentClass(): string;               // 轮播容器内边距（默认主题 pt-1 pb-2）
  displayTitle(): TextRecipe;                   // 仅语义化大标题 Text
}

export interface SkinOrnaments {
  /** Shell 最底层 zIndex=0 背景（接收响应式 accessor，防止失焦/回焦重建 Shader）。 */
  backdrop?: (props: {
    paused: () => boolean;
    renderMode: () => "shader" | "static";
    onShaderError: (msg: string) => void;
  }) => JSX.Element;
  /** 顶栏内部绝对定位云纹装饰（<Canvas> + Path2D，零外部文件）。 */
  topBarOrnament?: () => JSX.Element;
  /** 选中 GameCard 四角鎏金折角（<Canvas> + Path2D，不改尺寸与点击区域）。 */
  selectedCardOverlay?: () => JSX.Element;
  /** 详情面板内细线暗框 + 右下角月轮云纹水印（<View> 细框 + <Canvas> + Path2D）。 */
  detailPanelWatermark?: () => JSX.Element;
}
```

### 3. Tier 1 全局实色底座、全量 Token 编译与 WCAG AA 对比度

*   **Token 数量与编译期校验**：[nsh.json](../../desktop/nsh.json) 定义 39 个颜色键（20 个 `md-sys-color-*` + 19 个 shadcn 基础键）+ `cssVars.theme.radius: "1rem"`；[tokens.d.ts](../../desktop/.nsh/types/nsh/tokens.d.ts) 另包含框架自动补齐的 13 个键（`chart-1..5`、`sidebar`、`sidebar-foreground`、`sidebar-primary`、`sidebar-primary-foreground`、`sidebar-accent`、`sidebar-accent-foreground`、`sidebar-border`、`sidebar-ring`），共 **52 个字符串颜色键 + `radius: number`（合计 53 键）**。新增纯 TS 模块 `desktop/src/skins/theme-compiler.ts` 提供 `compileSkinTheme(palette)`，返回 `{ cssVars: { theme: { radius: "1rem" }, light, dark } }`，其中 `light` 与 `dark` 均经 `satisfies Record<Exclude<keyof Tokens, "radius">, string>` 校验（单极性皮肤 `dark` 复用 `light` 实色表以保证对称同类型）。
*   **双层材质隔离**：全局 `md-sys-color-panel`、`md-sys-color-card`、`popover`、`background` 均保持不透明实色（`alpha = 1`），确保 `GuideScene`、`Popover`/`Select` 弹出菜单、模态弹窗主体与透明置顶 `ReferenceScene`（叠乘用户 30%–100% 透明度）绝不出现双重透明发糊；半透明毛玻璃背景与 `backdropFilter` 仅由 `recipes.*("glass")` 在 `Shell` 主窗口内部施加。
*   **「青瑶素月」完整 Tier 1 色表（全部实色，`alpha = 1`）**：

| Token 分组 | 精确键与色值 | 用途与备注 |
| :--- | :--- | :--- |
| 背景与表面 | `background` / `md-sys-color-background`: `#EDF2F1`<br>`md-sys-color-background-start`: `#F3F6F5`<br>`md-sys-color-background-end`: `#CFE0DD`<br>`card` / `md-sys-color-panel` / `md-sys-color-surface-container-lowest`: `#F6F9F8`<br>`md-sys-color-card` / `md-sys-color-surface-container-low`: `#F3F6F5`<br>`md-sys-color-surface-container`: `#ECF1F0`<br>`md-sys-color-surface-container-high`: `#E3ECEA`<br>`popover` / `md-sys-color-card-selected` / `md-sys-color-surface-container-highest`: `#FFFFFF`<br>`muted`: `#E3ECEA` | 高可读宣纸月白实色底座；副窗口与弹窗菜单直接复用 |
| 主色与辅色 | `primary` / `md-sys-color-primary`: `#3B5F5C`<br>`primary-foreground` / `md-sys-color-on-primary`: `#F3F6F5`<br>`secondary` / `accent` / `md-sys-color-secondary-container`: `#DCE6E5`<br>`secondary-foreground` / `accent-foreground` / `md-sys-color-on-secondary-container`: `#2D4D4A` | `#F3F6F5` on `#3B5F5C` 为 **6.49:1**；`#2D4D4A` on `#DCE6E5` 为 **7.26:1** |
| 文本色 | `foreground` / `card-foreground` / `popover-foreground` / `md-sys-color-on-surface`: `#2A3131`<br>`muted-foreground` / `md-sys-color-on-surface-variant`: `#5B6463` | 主文字 `#2A3131` on `#F3F6F5` **12.21:1**；次级标签 `#5B6463` on `#F3F6F5` **5.60:1**（on `#E3ECEA` **5.06:1**） |
| 描边与焦点 | `border` / `input` / `md-sys-color-outline-variant`: `#C9BDB0`（浅暖砂灰）<br>`md-sys-color-outline`: `#7A8A89`<br>`ring`: `#3B5F5C`<br>`md-sys-color-scrim`: `#1F3331` | 非文本描边与遮罩；砂金 `#BC9B6C`（2.40:1）与浅青 `#7A9493`（2.98:1）禁止用作常规正文文字色 |
| 危险语义色 | `destructive`: `#A62C2B`<br>`destructive-foreground`: `#FFFFFF` | v1 唯一领域告警色：`#A62C2B` on `#F3F6F5` **6.40:1**，`#FFFFFF` on `#A62C2B` **6.96:1** |
| 其余 13 键 | `chart-1..5`: `#3B5F5C`、`#5D7E7C`、`#BC9B6C`、`#7A9493`、`#9A7B4F`<br>`sidebar` / `sidebar-accent`: `#ECF1F0` / `#DCE6E5`<br>`sidebar-foreground` / `sidebar-accent-foreground`: `#2A3131` / `#2D4D4A`<br>`sidebar-primary` / `sidebar-primary-foreground`: `#3B5F5C` / `#F3F6F5`<br>`sidebar-border` / `sidebar-ring`: `#C9BDB0` / `#3B5F5C` | 补齐 `tokens.d.ts` 全量 52 个颜色键，通过编译期 `satisfies` 校验 |

*   **零包体字体策略**：`displayTitle()` 指定 `"Noto Serif SC", "Source Han Serif SC", "STSong", "SimSun", serif`，仅应用于语义化大标题（顶栏标题、详情面板游戏全称、设置分组标题），不侵入表格、快捷键、日志与路径等高密度文本。

### 4. Tier 2 承载机制：`SurfaceContext`、纯 Token 静态保留与原生状态样式

*   **动态 `SurfaceContext` 联动**：创建 `SurfaceContext = context<SurfaceMode>("solid")`。`Shell` 根节点根据运行时动效控制器提供：
    ```tsx
    <SurfaceContext.Provider value={motion.renderMode() === "shader" ? "glass" : "solid"}>
    ```
    当动态背景正常播放/暂停在 Shader 态时，主窗口使用 `"glass"` 配方（由 Spike 2 一次性决定 `"glass"` 内部采用 `blur` 或 `translucent-solid`）；当 `!shadersAvailable()` 或 `<Shader onError>` 切换为 `"static"`（或默认主题 `"none"`）时，`Shell` 自动将 `SurfaceContext` 切为 `"solid"`，零额外 `GlassTier` 状态机。`ReferenceScene` 与 `GuideScene` 不包 Provider，默认取得 `"solid"`。
*   **纯 Token 控件保持静态导出**：[library-styles.ts](../../desktop/src/library-styles.ts) 中仅依赖 Tier 1 Token 的导出（`primaryButton`、`secondaryButton`、`tonalButton`、`iconButton`、`iconButtonLarge`、`inputClass`、`popupClass`、`dialogClass`、`menuItemClass`、`menuItemDisabledClass`、`menuItemHintDisabledClass`、`menuItemTextClass`）以及 [cheat-ui.tsx](../../desktop/src/cheat-ui.tsx) 中的 `cardClass`、`smallButton`、`multiInput` 保持既有静态 `string` 导出不变，随 `setTheme()` 自动换色。仅新增 3 个响应式配方函数（无 `"或"` 分叉）：
    *   `library-styles.ts`：`primaryButtonRecipe(extra?: string): SkinRecipe`、`dialogRecipe(): DialogRecipe`
    *   `cheat-ui.tsx`：`cardRecipe(extra?: string): SkinRecipe`
*   **标准配方消费模式（保留 `StateStyleProps`）**：因为 `nsh` 中内联 `style` 会覆盖 `class` 且 `backgroundImage` 绘于 `backgroundColor` 之上，消费方必须同时展开 `hoverStyle`/`activeStyle`/`focusStyle`/`disabledStyle`：
    ```tsx
    const r = primaryButtonRecipe("h-11 px-6");
    <Button
      class={r.class}
      style={r.style}
      hoverStyle={r.hoverStyle}
      activeStyle={r.activeStyle}
      focusStyle={r.focusStyle}
      disabledStyle={r.disabledStyle}
    />
    ```
*   **「青瑶素月」材质与装饰数值表（无 `borderImage`，纯色半透明边框 + 多层 `inset boxShadow`）**：

| 表面 / 控件 | `"glass"` — Spike 2 通过 `blur` | `"glass"` — Spike 2 回落 `translucent-solid` | `"solid"`（副窗口 / 弹窗 / Shader 失效） |
| :--- | :--- | :--- | :--- |
| `topBar` / `plaque` | `backgroundColor: rgba(243, 246, 245, 0.76)`，`backdropFilter: "blur(16px)"`，`borderColor: rgba(188, 155, 108, 0.52)`（1px），`boxShadow`: 外投影 `0 10px 28px rgba(45,77,74,0.08)` + 内高光 `inset 0 1px 0 rgba(255,255,255,0.85)` + 内金晕 `inset 0 -1px 0 rgba(188,155,108,0.16)` | 取消 `backdropFilter`；`backgroundColor: rgba(243, 246, 245, 0.94)`（`alpha >= 0.92`），边框与多层 `boxShadow` 同左 | 不透明实色 `#F6F9F8` + `borderColor: rgba(188, 155, 108, 0.45)` + 轻外阴影 `0 4px 14px rgba(45,77,74,0.06)` |
| `card` / `cardSelected` | 未选：`rgba(243, 246, 245, 0.80)` + `blur(12px)` + `1px rgba(188,155,108,0.34)`；选中：`rgba(250, 252, 251, 0.94)` + `2px #BC9B6C` + `transform: translateY(-3px)` + `boxShadow: 0 4px 12px rgba(188,155,108,0.28)` | 未选：`rgba(243, 246, 245, 0.94)`；选中：`#FAFCFB` + `2px #BC9B6C` + `translateY(-3px)` + `0 4px 12px rgba(188,155,108,0.28)` | 未选：`#F6F9F8` + `1px rgba(188,155,108,0.34)`；选中：`#FFFFFF` + `2px #BC9B6C` + `translateY(-3px)` |
| `dialog()` / `Popover` / `Select` | 模态弹窗主体与下拉菜单**恒使用实色高可读底座**（`#F6F9F8` / `#FFFFFF` + `1px rgba(188,155,108,0.52)`）；`backdropClass: "bg-[#1F3331]/35"` | 同左 | 同左 |
| `primaryButton()` | `backgroundImage: linear-gradient(135deg, #4D6F6D 0%, #3B5F5C 60%, #2D4D4A 100%)`（浅端 `#F3F6F5` 对比度 **5.07:1**），`borderColor: rgba(229,209,168,0.65)`（1px），`hoverStyle`: 提亮/微上浮 `-1px` + 外光晕 `0 4px 12px rgba(188,155,108,0.35)`，`activeStyle`: `scale(0.985)` | 同左 | 同左（默认主题保留纯 `bg-md-sys-color-primary`） |
| `ScrollbarTheme` | `mode: "scrolling"`，`minThumbLength: 48`；轨道 `bg-[#7A9493]/20 rounded-full`，滑块 `linear-gradient(90deg, #7A9493 0%, #9EB5B3 50%, #BC9B6C 100%)`（纵向改为 `180deg`）；`carouselScrollbar()` 对应横向显式 `<Scrollbar>` | 同左 | 同左 |

*   **3 个静态装饰槽位原语**：`topBarOrnament`、`selectedCardOverlay`、`detailPanelWatermark` 统一使用 `nsh` 原生 `<Canvas>` + `Path2D`（零外部 `.svg` 文件）与绝对定位 `<View>` 细框绘制，均为 `pointerEvents: "none"` 且不改变宿主盒模型。
*   **核心主按钮悬停扫光封装**：新增薄组件 `desktop/src/skins/skin-primary-button.tsx`（`<SkinPrimaryButton>`），**仅**用于 [library.tsx](../../desktop/src/library.tsx) 的 `play-game` 与 `add-game` 两个核心主按钮。默认主题（`activeSkin() === null`）直接渲染标准 `<Button>`（零额外节点）；动态皮肤启用时由组件内部自治 `hovered` 信号（`disabled === true` 或 `Window.get("main")?.state()?.focused === false` 时立即复位）、内层 `overflow: "hidden"` 裁切容器、`550ms` `ease` 斜向高亮 `rgba(229, 209, 168, 0.28)`（`reduceMotion() === true` 时跳过扫光）。`library.tsx` 不持有任何悬停状态。
*   **既有布局冲突与像素预算**：
    *   [library.tsx](../../desktop/src/library.tsx) 的 `cover-light` 渲染条件增加 `&& (activeSkin()?.allowCoverAmbientLight ?? true)`（`"qingyaosuyue"` 为 `false`）。
    *   `GameCard` 将封面 `overflow-hidden` 下移至封面图片容器，外层卡片不裁切金角与柔光。
    *   默认主题保持轮播 `contentClass` 为 `pt-1 pb-2`（零回归风险）；「青瑶素月」经 `carouselContentClass()` 返回 `flex flex-row items-start gap-4 px-1 pt-2 pb-2`（仅 +4px，严格落在约 10px 纵向预算内），选中卡片上浮收窄至 `-3px`、发光阴影扩散半径 ≤ `12px`，确保不击穿 [library.test.tsx](../../desktop/library.test.tsx) 在 `1100×600` / `1100×780` 下的几何断言。
    *   `DetailPanel` 两处分割线（[library.tsx:473](../../desktop/src/library.tsx#L473) 的 `h-px` 与 [library.tsx:480](../../desktop/src/library.tsx#L480) 的 `border-t`）均改为消费 `recipes.divider()`。
    *   [app-dialog.tsx](../../desktop/src/app-dialog.tsx) 单点注入 `dialogRecipe()`（`class`、`style`、`backdropClass`），保留调用方显式传参覆盖能力；移除 5 个弹窗文件内冗余的 `backdropClass="bg-black/40"`。
    *   [app-top-bar.tsx](../../desktop/src/app-top-bar.tsx) 插入 `ornaments.topBarOrnament?.()`，不拦截 `TitleBar` 拖拽和点击。

### 5. 「青瑶素月」4 层动态背景（单一 WGSL `<Shader>` + 统一 30fps `u_time`）

*   在 `desktop/src/skins/qingyaosuyue-backdrop.wgsl.ts` 导出 WGSL 源字符串，定义 `struct Uniforms { u_time: f32 }` 与 `fn shade(uv: vec2f) -> vec4f`（不读 `nsh.time`）：
    1. **底色层**：月白 `#F6F9F8` → 淡青 `#E7F0EE` → 青瑶雾 `#CFE0DD` / `#A8C0BE` 径向渐变 + 右上暖月晕。
    2. **青瑶水墨雾气**：柔和径向高斯雾团（Spike 1 初始基准参数 5–6 组），周期取 `120s` 约数（`20s / 24s / 30s / 40s`）。
    3. **素月金轮**：右上角大半径圆弧 + 低透明度砂金呼吸描边（周期 `24s`）。
    4. **素白鎏金丝带与浮游金箔星尘**：解析波浪丝带（初始基准 2–3 条，周期 `20s / 30s / 40s`）与哈希伪随机闪烁金尘粒子（初始基准 24–36 颗，闪烁周期 `6s / 10s / 12s`，漂移循环周期 `30s / 40s / 60s`）。
*   **单一时钟路径（30fps 原生线程驱动 + 公倍谐波无缝循环）**：
    *   所有运动周期均整除主周期 `T = 120s`，保证 `u_time` 在 `120 → 0` 回卷时零跳变。
    *   `qingyaosuyue.tsx` 使用 `Animated.loop(Animated.timing(uTime, { toValue: 120, duration: 120_000, easing: "linear", frameRate: 30 }))`（`frameRate` 位于 `TimingConfig` 内）驱动 `uniforms={{ u_time: uTime }}`，彻底解耦 144Hz–360Hz 高刷屏功耗。
    *   **暂停与续播**：暂停时调用 `uTime.stop()` 并通过异步 `await uTime.getValue()`（`nsh` 中 `AnimatedValue.getValue()` 返回 `Promise<number>`）记录当前相位 `t`（以递增 generation 令牌防止快速切换竞态）；恢复时先执行一次性 `Animated.timing` 从 `t` 补跑 `(120 - t) * 1000` ms 至 `120`，归零后再重启 `Animated.loop`。同时保留 `<Shader testID="skin-backdrop-shader" renderScale={0.5} paused={props.paused()} onError={(e) => props.onShaderError(e.message)} />` 作为双保险。
*   **静态兜底**：当 `props.renderMode() === "static"`（`!shadersAvailable()` 或 `<Shader onError>` 触发）时，卸载 `<Shader>`，渲染纯 CSS 径向/线性静态青瓷渐变 `<View testID="skin-backdrop-static">`，并由 `Shell` 同步把 `SurfaceContext` 切换至 `"solid"` 实色玉白面板。

### 6. 主窗口级动效暂停控制器（`BackdropMotionController`）

独立纯响应式模块 `desktop/src/skins/motion-controller.ts`（不导入 `"nsh"` UI 组件，便于纯 TS 单测），零 Rust 改动：

*   **输入信号**：
    *   `skinHasAnimatedBackdrop: () => boolean`
    *   `windowState: () => { focused: boolean; minimized: boolean; visible: boolean } | null`（运行时统一读取单一响应式源 `Window.get("main")?.state()`；为 `null` 时如 headless 测试按 `{ focused: true, minimized: false, visible: true }` 兜底，**无需改动 `main-window.tsx`**）
    *   `reduceMotion: () => boolean`（来自 `nsh` 的 `reduceMotion()`）
    *   `userPaused: () => boolean`（持久化至本机 `Storage` 键 `"game-launcher-skin-motion-paused"`）
    *   `shadersAvailable: () => boolean`（来自 `nsh` 的 `shadersAvailable()`）
    *   `shaderFailed: () => boolean`（`<Shader onError>` 置位；切换皮肤或重启时复位）
*   **纯函数真值表 `evaluateBackdropMotion(snapshot)`**：
    *   `renderMode`: `!skinHasAnimatedBackdrop` → `"none"`；`!shadersAvailable || shaderFailed` → `"static"`；否则 `"shader"`。
    *   `pauseReasons`: 收集当前命中项 `["reduce_motion", "user_paused", "window_unfocused", "window_minimized", "window_hidden"]`。
    *   `shouldAnimate`: 仅当 `renderMode === "shader" && pauseReasons.length === 0` 时为 `true`。
    *   **语义保证**：临时窗口暂停（失焦/最小化/不可见）**绝不**改写 `userPaused`；`reduceMotion() === true` 时强制遵循系统暂停，设置页禁用手动复选框并显示内联说明。
*   **依赖注入日志**：接受可选 `logger?: Pick<LogsApi, "uiLog">`（默认 no-op，**严禁隐式调用 `nativeDesktop()`** 防止 headless 测试抢占 `launcher.lock` 强退）；仅由 `App.tsx` 在 `nativeDesktop()` 完成后显式注入 `nativeLogsApi().uiLog`。日志仅在 `renderMode` 或 `pauseReasons` 变化边沿输出（严禁逐帧日志）。

### 7. 本地存储契约、启动行为与自更新安全

*   **Storage Schema（仅本机，不同步）**：
    *   `"game-launcher-theme"`：沿用现有键名，合法值为 `"light" | "dark" | "qingyaosuyue"`；`"system"` 时删除键。读取到未知/已下线 ID 时静默回退 `"system"` 并记录 `warn` 日志。
    *   `"game-launcher-skin-motion-paused"`：独立键，`"1"` 表示用户手动暂停，删除/缺省表示允许播放。
*   **原子切换与防半应用回滚**：`applyAppearance(next)` 在更改任何信号、`setColorScheme` 或 `Scrollbar.setTheme` **之前**：
    1. 若 `next` 为 `"system" | "light" | "dark"`：先 `setTheme(null)`，再在 `batch()` 内执行 `setColorScheme(next)`、`Scrollbar.setTheme(null)` 与更新 `choice` 信号。
    2. 若 `next` 为内置皮肤：先在 `try { setTheme(skin.theme) }` 中尝试应用主题（`nsh` 保证 `setTheme()` 抛错时不改动当前主题）；仅在成功后才在 `batch()` 内提交 `setColorScheme(skin.baseColorScheme)`、`Scrollbar.setTheme(skin.scrollbarTheme)` 与更新 `choice` 信号。若 `setTheme()` 抛错，直接记录 `error` 日志并回退保持/恢复默认主题，绝不出现“色 scheme 与信号已变而 Tokens 仍是旧值”的半应用分裂态。
*   **`App.tsx` 保持同步 `mount()`**：
    1. 同步调用 `nativeDesktop()`（单实例锁与更新器初始化）。
    2. 绑定 `bindThemeLogger(nativeLogsApi().uiLog)`。
    3. 立即异步触发 `void reference.start()`、`void updates.start()`、`void restoreTheme()` 与 `void restoreMotionPreference()`（绝不阻塞 `mount()` 与 `--update-trial` 握手，遵守既有 `chosen` 保护标志，完全兼容 [App.test.tsx](../../desktop/App.test.tsx) 的同步挂载断言且避免顶层 `await` 打包兼容性风险）。冷启动异步恢复主题时是否出现肉眼可感知闪烁由 Spike 4 真机观测。

### 8. Settings 外观区域与交互原语

*   重构 [settings.tsx](../../desktop/src/settings.tsx) 的 `AppearanceSection`：
    *   标题保持「外观」，副文案明确说明：`选择浅色、深色、跟随系统或内置皮肤；此设置仅保存在本机，不同步。`
    *   保留 `ToggleGroup` + `Toggle` 原语（改为 `flex-wrap` 自动换行以适配 `420px` 最小窗宽，保持 `pressed` 无障碍语义），保留既有 `testID`（`theme-light`、`theme-dark`、`theme-system`），新增 `theme-qingyaosuyue`；每个选项内展示小型色板预览条、名称与极性/动效标识（如「浅色 · 动态背景」）。
    *   仅当 `activeSkin()?.hasAnimatedBackdrop === true` 时，在下方显示 `Checkbox`（`testID="skin-motion-toggle"`，标签 `"启用背景动效"`，`checked={!motionPaused() && !reduceMotion()}`，`disabled={reduceMotion()}`）；当 `reduceMotion()` 生效时展示内联说明 `已随系统「减弱动态效果」设置暂停`。

### 9. 强制前置 Windows 真机 Spike 门禁（实现编码前完成）

> `perfStats().dropped` 定义：`nsh` `PerfStats` 报告的丢帧率（`0..1` 比例，如 `0.02` 表示 2% 丢帧）。

| Spike | 验证内容 | 量化通过标准（Pass）与回落（Fail） |
| :--- | :--- | :--- |
| **Spike 1** | 4 层青瑶素月 WGSL `<Shader renderScale={0.5}>` + `Animated.loop(Animated.timing(..., { frameRate: 30 }))` 在 1080p/150% 与 1440p 下的性能、冷启动 `paused={true}` 首帧、暂停/恢复相位连续性、`onError` 降级，以及 `Popover`/`Select` 弹出时主窗口 `focused` 信号表现 | 相对静态默认主题 GPU 占用增幅 **≤ 8%（独显）/ ≤ 15%（核显）** 且 `perfStats().dropped < 0.02`；冷启动 `paused={true}` 渲染完整静止首帧且恢复无跳变；报错干净退回 `skin-backdrop-static` 与 `"solid"`。记录 `Popover`/`Select` 打开时的 `focused` 状态供后续核对。 |
| **Spike 2** | 动态 `<Shader>` 上多层 `backdropFilter: blur(12-16px)` 的圆角裁剪与横向轮播滚动流畅度 | 无边框溢出/黑边且滚动 `perfStats().dropped < 0.05` → 一次性锁定「青瑶素月」`"glass"` 配方采用 `blur`；否则锁定采用 `translucent-solid`（`alpha >= 0.92`，零模糊）。 |
| **Spike 3** | Windows 100%/150% DPI 下多层 `inset boxShadow`、`backgroundImage` 渐变、`<Canvas>` + `Path2D` 纹饰清晰度与 `Scrollbar.setTheme()` 表现 | 各项正常显示；不支持项记录并在配方中改用等效描边或既有 `<Scrollbar>` 类名。 |
| **Spike 4** | DirectWrite 下系统衬线回退栈（中/英/日混排标题无缺字/无裁切）、暗色游戏上方浅底「速查窗口」文字可辨识度，及同步 `mount()` 冷启动异步恢复主题的 FOUC 观测 | 标题混排无缺字或截断且暗底游戏上快捷键与正文清晰可辨；记录冷启动闪烁帧数，若显著影响体验再单列任务评估预加载优化。 |

## Alternatives Considered

以下方案在头脑风暴（[launcher-skins.md](./launcher-skins.md)）及本设计评审阶段被评估并否决：

### Alternative A: 外部插件形式导入自定义皮肤（代码插件或第三方皮肤包）

*   **Pros**: 支持用户在不重编译、不发版的前提下安装新皮肤，扩展灵活性最高。
*   **Cons**: `nsh` 应用编译为 `bundle.nshc` 并直接绑定具备文件读写、启动进程和拉起外部 Agent 权限的 `desktop-native`，缺乏安全沙箱；声明式皮肤包仍需长期维护向后兼容协议，每次 UI 改版都可能破坏旧插件。
*   **Reason for Rejection**: 当前所有皮肤均由单一维护者制作并随版本发布，构建插件加载器、校验与长期 UI API 兼容层的复杂度与维护成本远超收益。

### Alternative B: 首期将「青瑶素月」裁剪为极简换色 + 双层雾气月环

*   **Pros**: 实现面最小，无需处理流云丝带、金箔粒子、局部纹饰槽位与毛玻璃叠加性能风险。
*   **Cons**: 削弱「青瑶素月」原型辨识度，也无法验证皮肤架构对后续带动画与特效皮肤的承载能力。
*   **Reason for Rejection**: 保留完整 4 层背景、4 个有限装饰槽位、核心按钮扫光与毛玻璃目标态，改用前置 Windows 真机 Spike 门禁控制性能与兼容性风险。

### Alternative C: 照搬 Web 原型用 JS `requestAnimationFrame` 每帧重绘全屏 `<Canvas>`

*   **Pros**: 与 Gemini HTML5 Canvas 原型代码结构接近，前期迁移快。
*   **Cons**: `nsh` 的 `<Canvas>` 采用命令录制与原生回放模型，每帧从 JS 触发全屏重录会产生持续跨桥接 CPU/内存开销。
*   **Reason for Rejection**: 与 `nsh` 原生渲染模型冲突，持续开销远高于 GPU `<Shader>`。

### Alternative D: 低分辨 WGSL `<Shader>` + 原生动画 `<Canvas>` 分层混合背景

*   **Pros**: 低频雾气可用极低分辨率 Shader 省像素量，曲线和微粒在 2D Canvas 路径模型中更直观。
*   **Cons**: 背景拆分为两层合成需同步两套色彩参数，且 Windows 上 `<Canvas>` 的 `AnimatedNode` 若不支持直接驱动贝塞尔控制点形变，流云丝带摆动会退化为整体平移。
*   **Reason for Rejection**: 单一降采样 WGSL `<Shader>` 背景层在合成、暂停控制与参数一致性上更简洁。

### Alternative E: 纯原生 `<View>` 渐变图层 + `Animated` 变换（不使用 `<Shader>`）

*   **Pros**: 不依赖 GPU Shader 编译与 `shadersAvailable()`，在远程桌面/无 GPU 环境下也能维持动态。
*   **Cons**: 水墨融合、贝塞尔流云形变与粒子闪烁表现力受限，未来引入波纹或折射特效仍须二次引入 `<Shader>`。
*   **Reason for Rejection**: 无法满足后续皮肤的像素级特效扩展需求。

### Alternative F: 在 `desktop-native` 新增跨进程活跃游戏会话查询接口

*   **Pros**: 可覆盖“双屏模式下副屏运行游戏、同时用户主动聚焦主屏启动器”的边缘场景。
*   **Cons**: 需修改核心 Rust 库与 `desktop-native` FFI 契约并在 UI 侧增加低频轮询；无法复用 [desktop/ext/desktop-native/src/updates.rs](../../desktop/ext/desktop-native/src/updates.rs) 中存在竞态风险的 `launcher.lock` 抢占逻辑。
*   **Reason for Rejection**: 为低频双屏边缘场景扩大跨 Rust/TS 维护面收益不足，改用零 Rust 改动的主窗口 `Window.get("main")?.state()` 自动暂停与手动开关。

### Alternative G: 通过临时释放并争抢 `launcher.lock` 检测游戏运行

*   **Pros**: 可复用 [desktop/ext/desktop-native/src/updates.rs](../../desktop/ext/desktop-native/src/updates.rs) 的现有代码思路。
*   **Cons**: 会制造与多开保护及自更新器的排他锁竞态窗口，引发稳定性故障。
*   **Reason for Rejection**: 并发竞态风险不可接受，严禁用于 UI 状态探测。

### Alternative H: 在「攻略窗口」与置顶「速查窗口」运行第二份实时动态背景

*   **Pros**: 独立副窗口与主窗口视觉动效完全一致。
*   **Cons**: 每个 `<Window>` 拥有独立渲染表面，多份实时背景成倍增加 GPU 开销；置顶「速查窗口」覆盖在游戏画面上且支持透明度调节，叠加动态背景和毛玻璃会显著损害游玩期间文字可读性。
*   **Reason for Rejection**: 性能开销翻倍且破坏置顶速查窗口的核心实用性。

### Alternative I: 仅靠 OS 窗口遮挡剔除保证游戏期间不消耗 GPU

*   **Pros**: 无需维护应用层主窗口聚焦/最小化状态机。
*   **Cons**: Windows 上无边框窗口化游戏与双屏场景不会触发最小化，OS 不会自动停止未暂停的 `<Shader>` 渲染。
*   **Reason for Rejection**: 不符合 Windows 实际渲染行为，必须在应用层显式停帧。

### Alternative J: 去模糊但保留低不透明度毛玻璃作为性能降级

*   **Pros**: 只需删除 `backdropFilter` 属性，样式改动最小。
*   **Cons**: 保留低透明度底色会让底层流动雾气与丝带直接穿透卡片，严重干扰文字阅读。
*   **Reason for Rejection**: 产生不可读的破损中间态；`translucent-solid` 回落必须使用高不透明度（`alpha >= 0.92`）玉白面板。

### Alternative K: 保留运行时 `GlassTier` 状态机并区分静止容器与滚动卡片材质

*   **Pros**: 理论上可针对弱核显/WARP 提供运行期细粒度材质降级，并避免滚动列表卡片触发毛玻璃重采样。
*   **Cons**: 引入额外 `GlassTier` 枚举、偏好/有效档位双重状态与跨组件分叉，增加配置和回归测试面。
*   **Reason for Rejection**: 先采用更精简的单一模型：由 Spike 2 一次性决定「青瑶素月」`"glass"` 配方实现（`blur` 或 `translucent-solid`），运行期仅在 Shader 失效时通过 `SurfaceContext` 整窗切至 `"solid"`；若后续实测确有滚动瓶颈再针对 `GameCard` 单独调整。

### Alternative L: WGSL 默认直读 `nsh.time` 并并存 `Animated.loop` 备选双轨时钟

*   **Pros**: `nsh.time` 初始接线代码略短。
*   **Cons**: 高刷屏（144Hz–360Hz）下无内置 30fps 限帧，且双轨时钟增加了代码路径与 Spike 分支复杂度。
*   **Reason for Rejection**: 默认统一收敛为单一原生线程 30fps `Animated.loop(Animated.timing(uTime, { frameRate: 30 }))` + 主周期 `T = 120s` 谐波约束 + 异步 `getValue()` 相位续播，从架构层面消除刷新率耦合与双轨维护成本。

### Alternative M: v1 打包单字重 WOFF2 中文字体子集（1–4 MB）

*   **Pros**: 在未安装思源宋体的纯原生 Windows 机器上也能保证统一的衬线标题质感。
*   **Cons**: 增加便携版与自动更新包体积（[src/update.rs](../../src/update.rs) 上限 `128 MiB`、下载超时 `120s`）、需引入构建期子集化流程与 SIL OFL 1.1 许可证打包，且生僻游戏名汉字仍可能回退混排。
*   **Reason for Rejection**: v1 保持零包体体积增量，先使用系统字体回退栈并在 Spike 4 实测效果。

### Alternative N: 在 `AppTopBar` 顶栏常驻「暂停/恢复动效」快捷图标按钮

*   **Pros**: 用户无需进入设置页即可一键冻结背景动效。
*   **Cons**: `AppTopBar` 在 `420px` 最小窗宽下已承载双行标题、3 页导航、页面操作和窗口控制按钮，且跨三页分别挂载（含 `LibraryPage` 常驻 `display: none` 实例）。
*   **Reason for Rejection**: 动效暂停开关统一收口至「设置 → 外观」，仅在动态皮肤选中时展示。

### Alternative O: `App.tsx` 在 `mount()` 前等待 `Promise.race([restoreTheme(), 50ms])` 或扩展 Rust 同步读主题

*   **Pros**: 前者可降低冷启动 FOUC 概率；后者理论零闪烁且零等待。
*   **Cons**: 异步等待打破 `mount()` 同步不变量，与现有 [App.test.tsx](../../desktop/App.test.tsx) 立即同步断言冲突，且依赖打包器顶层 `await` 行为并引入超时定时器竞态；Rust 同步读标记违反零 Rust 改动边界并引入双源存储漂移。
*   **Reason for Rejection**: 保持 `App.tsx` 同步 `mount()`（异步 `void restoreTheme()`），先通过 Spike 4 观测真实冷启动是否有可感知闪烁，再决定是否另行投入预加载优化。

## Risks & Mitigations

| 风险 / 系统上限 | 触发边界 | 缓解措施 |
| :--- | :--- | :--- |
| GPU 驱动拒绝/TDR 或首次 WGSL 编译卡顿 | 老旧核显、远程桌面、`shadersAvailable() === false` 或 `<Shader onError>` | 静默卸载 `<Shader>`、切至 `skin-backdrop-static` 并由 `Shell` 将 `SurfaceContext` 切换为 `"solid"`，记录一次边沿 `warn`/`error` 日志，绝不阻塞 `updates.start()`。 |
| 双套 Token 键集漂移 | `nsh` 升级增删 `tokens.d.ts` 键 | `compileSkinTheme` 强制使用 `satisfies Record<Exclude<keyof Tokens, "radius">, string>`，键缺失立即在 `nsh check desktop` 编译期失败。 |
| 弹出菜单焦点影响暂停状态 | 打开原生 `Popover`/`Select` 时 `Window.get("main")?.state().focused` 可能瞬变导致背景闪烁暂停 | 列为 Spike 1 观察项，记录真实行为后再决定是否需要忽略瞬时弹出失焦。 |
| 轮播几何断言回归 | 卡片抬升/阴影超出 `library-list` 剩余 ~10px 纵向空间 | 默认主题维持 `pt-1 pb-2` 零改动；「青瑶素月」限定 `pt-2 pb-2`、抬升 `-3px`、光晕 ≤ `12px`，由 `library.test.tsx` 在 `1100×600` / `1100×780` 门禁守护。 |
| 异步 `getValue()` 暂停/恢复竞态 | 用户极快反复点击动效开关或快速切窗 | 控制器使用递增 `generation` 令牌，过期 `Promise` 回调直接丢弃。 |
| 双屏游戏运行边界 | 副屏全屏/无边框运行游戏且主屏主动点击聚焦启动器 | 已列为 Non-Goal；用户可通过「设置 → 外观」复选框手动冻结背景。 |

## Non-Functional Requirements

*   **性能与资源占用**：
    *   主窗口背景 `<Shader>` 默认 `renderScale={0.5}`（具体 0.35–0.5 由 Spike 1 确定），统一由 30fps 原生线程 `Animated.timing` 驱动 `u_time`；动态运行期需在 1080p/150% DPI 与 1440p 下满足相对静态默认主题 GPU 占用增幅 ≤ 8%（独显）/ ≤ 15%（核显）且 `perfStats().dropped < 0.02`。
    *   主窗口失焦、最小化、不可见、系统 `reduceMotion()` 或用户手动暂停时，停止提交背景 Shader 渲染帧，空闲 GPU 占用回落至静态默认主题基线。
    *   独立副窗口（攻略、速查）零额外背景动画开销。
    *   v1 便携版与自动更新包零字体文件体积增量（维持远低于 [src/update.rs](../../src/update.rs) 的 `128 MiB` 上限）。
*   **可访问性与可读性**：
    *   所有正文与次级标签文字满足 WCAG AA 对比度（≥ 4.5:1，大号文字/关键图标 ≥ 3:1）。
    *   砂金 `#BC9B6C`（2.40:1）、浅青 `#7A9493`（2.98:1）仅用作装饰描边、角饰、发光或图标点缀，不得用于浅底常规文本。
    *   危险/不可逆语义统一映射既有 `destructive`（`#A62C2B` / `#FFFFFF`）。
*   **安全性、隐私与数据边界**：
    *   不含外部脚本或第三方插件加载路径，无新增攻击面。
    *   `"game-launcher-theme"` 与 `"game-launcher-skin-motion-paused"` 仅保存在本机 `Storage`，不进入 SQLite 或 Google Drive 同步目录。
*   **可靠性、回滚与自更新安全**：
    *   `applyAppearance()` 必须在更改信号/`setColorScheme`/`Scrollbar.setTheme` 前先执行 `try { setTheme(skin.theme) }`，失败时不留半应用状态。
    *   `restoreTheme()` 异步执行且绝不阻塞 `nativeDesktop()` / `reference.start()` / `updates.start()`；任何 `<Shader>` 错误或无 GPU 环境绝不阻塞 `--update-trial` 写出 `ready`。
    *   未知/已下线皮肤 ID 静默回退 `"system"`，保障版本升级与回滚兼容。
*   **可观测性**：
    *   复用 [logs-api.ts](../../desktop/src/logs-api.ts) 的 `LogsApi.uiLog`（由 `App.tsx` 注入，默认 no-op）：`warn`/`error` 记录 `setTheme` 异常回退、`<Shader onError>`、`shadersAvailable() === false` 降级与未知存储值回退；`debug` 仅在状态变化边沿记录外观切换及 `pauseReasons` 变更（严禁逐帧日志）。

--------------------------------------------------------------------------------

## Additional Resources

*   前置头脑风暴 RFC：[docs/designs/launcher-skins.md](./launcher-skins.md)
*   领域词汇表：[GLOSSARY.md](../../GLOSSARY.md)
*   工具链与验收规范：[AGENTS.md](../../AGENTS.md)
*   桌面端说明与现有不变量：[desktop/README.md](../../desktop/README.md)、[desktop/src/README.md](../../desktop/src/README.md)
*   `nsh` 类型定义：[index.d.ts](../../desktop/.nsh/types/nsh/index.d.ts)、[types.d.ts](../../desktop/.nsh/types/nsh/types.d.ts)、[base.d.ts](../../desktop/.nsh/types/nsh/base.d.ts)、[tokens.d.ts](../../desktop/.nsh/types/nsh/tokens.d.ts)

## Future Improvements

*   **轻量 WOFF2 中文字体子集懒加载**：若 Spike 4 真机验证认为 Windows 原生宋体回退无法满足衬线标题观感，后续可打包单字重高频汉字 WOFF2 子集并按需通过 `registerFont()` 异步注册。
*   **独立 warning/success 语义徽章 Token**：待金手指/攻略等页面实际新增警示（深琥珀棕 `#8A5300` / `#FDF3E3`）或已验证（深竹青 `#256B49` / `#EAF5EF`）徽章需求时，再统一扩充 `nsh.json`、`tokens.d.ts` 与皮肤色表。
*   **双屏游玩精确停帧**：若后续确有双屏玩家反馈“副屏跑游戏时点击主屏启动器导致动画占用 GPU”，再评估在 `desktop-native` 新增只读 `hasActiveSession()` 查询接口。
*   **置顶「速查窗口」独立深色覆层模式**：若 Spike 4 在暗色游戏内实测浅底速查窗口存在明显眩光，可为速查窗口增加独立外观开关。
*   **冷启动 FOUC 预加载优化**：若 Spike 4 真机观测到冷启动异步恢复主题闪烁明显，再评估局部预读或启动骨架屏方案。

--------------------------------------------------------------------------------

## Detailed Implementation Plan

### 实施阶段门禁（按顺序推进）

1.  **Stage 0 — 前置 Windows 真机技术 Spike（不进主代码）**：按 `Technical Plan §9` 表格完成 4 项真机实测并记录 Pass/Fail 数据，一次性锁定「青瑶素月」`"glass"` 配方（`blur` 或 `translucent-solid`）及 `renderScale` 参数。退出条件：4 项 Spike 结论文档化完毕。
2.  **Stage 1 — 皮肤契约、编译器、控制器、「青瑶素月」模块与 `theme.ts` 重构**：落地文件清单 `1`–`8` 与纯 TS 单测 `desktop/src/skins/skins.test.ts`。退出条件：`nsh check desktop` 通过，纯单测通过。
3.  **Stage 2 — 样式配方层收敛与 `Shell` / 业务组件接入**：落地文件清单 `9`–`14` 与 `16`。退出条件：`nsh check desktop` 通过，`nsh test desktop`（重点 `library.test.tsx`、`reference.test.tsx`、`guide-window.test.tsx`）全绿。
4.  **Stage 3 — `Settings` 外观升级、集成测试、文档同步与验收打包**：落地文件清单 `15`、`17`（集成测试部分）与 `18`。退出条件：`nsh check desktop`、`cargo test --locked --workspace`、`nsh test desktop`、`cd desktop; nsh package --target windows` 与真机人工验收清单全部通过，且 `git diff` 确认零 Rust 源码变更。

### Target Files to Create/Modify

#### 1. `desktop/src/skins/types.ts` (Create)

*   **Type / Scope**: TypeScript 类型与上下文契约
*   **Proposed Changes**: 定义 `BuiltinSkinId`、`AppearanceId`、`SurfaceMode`（`"glass" | "solid"`）、`PauseReason`、`SkinRecipe`（继承 `StateStyleProps<ViewStyle>`）、`TextRecipe`、`DialogRecipe`、`ScrollbarRecipe`、`PrimaryButtonSheenConfig`、10 项 `SkinRecipes`、4 项无状态 `SkinOrnaments`、`SkinDefinition`；创建并导出 `SurfaceContext = context<SurfaceMode>("solid")`。不含 `GlassTier`。

#### 2. `desktop/src/skins/theme-compiler.ts` (Create)

*   **Type / Scope**: Tier 1 全量 Token 编译器（纯 TS，无运行时 `"nsh"` 值导入）
*   **Proposed Changes**: 导出 `compileSkinTheme(palette)`，将皮肤核心色板完整映射为 `tokens.d.ts` 中全部 52 个字符串颜色键 + `cssVars.theme.radius: "1rem"`（单极性皮肤 `dark` 复用 `light` 实色表），两侧均使用 `satisfies Record<Exclude<keyof Tokens, "radius">, string>` 编译期校验。

#### 3. `desktop/src/skins/qingyaosuyue-backdrop.wgsl.ts` (Create)

*   **Type / Scope**: WGSL 着色器源模块
*   **Proposed Changes**: 导出「青瑶素月」4 层动态背景 WGSL 源字符串，读取 `struct Uniforms { u_time: f32 }`（不读 `nsh.time`），所有层周期均整除主周期 `T = 120s` 实现无缝回卷。

#### 4. `desktop/src/skins/qingyaosuyue.tsx` (Create)

*   **Type / Scope**: 首套内置动态皮肤实现
*   **Proposed Changes**: 实现并导出 `qingyaosuyueSkin: SkinDefinition`：
    *   `baseColorScheme: "light"`，`hasAnimatedBackdrop: true`，`allowCoverAmbientLight: false`。
    *   Tier 1 `theme`：通过 `compileSkinTheme` 生成 §3 表格中全部精确色值（实色 `alpha = 1`，WCAG AA ≥ 4.5:1，`destructive: "#A62C2B"` / `"#FFFFFF"`）。
    *   `scrollbarTheme`：青瑶向砂金过渡的 `ScrollbarTheme`（`mode: "scrolling"`，`minThumbLength: 48`）。
    *   `primaryButtonSheen`：`{ color: "rgba(229, 209, 168, 0.28)", durationMs: 550 }`。
    *   Tier 2 `recipes`：实现 10 项配方（`"glass"` 按 Spike 2 结论一次性选用 `blur` 或 `translucent-solid`；边框统一用纯色半透明砂金 `borderColor` + 多层 `inset boxShadow`，不用 `borderImage`；`dialog()` 恒为实色底座；`carouselContentClass()` 返回 `flex flex-row items-start gap-4 px-1 pt-2 pb-2`）。
    *   Tier 3 `ornaments`（4 个无状态槽位）：`backdrop` 维护原生线程 30fps `Animated.loop(Animated.timing(uTime, { toValue: 120, duration: 120_000, easing: "linear", frameRate: 30 }))` 与 `generation` 保护的异步 `getValue()` 暂停续播，显式桥接 `onError={(e) => props.onShaderError(e.message)}`，在 `props.renderMode() === "static"` 时渲染 `<View testID="skin-backdrop-static">`；`topBarOrnament`、`selectedCardOverlay`、`detailPanelWatermark` 均用内联 `<Canvas>` + `Path2D` 与 `<View>` 细框绘制（零外部 `.svg` 文件）。

#### 5. `desktop/src/skins/skin-primary-button.tsx` (Create)

*   **Type / Scope**: 核心主按钮悬停扫光薄封装组件
*   **Proposed Changes**: 导出 `<SkinPrimaryButton>`（仅用于 [library.tsx](../../desktop/src/library.tsx) 的 `play-game` 与 `add-game`）。当 `activeSkin() === null` 时直接渲染标准 `<Button>`（零额外节点）；启用动态皮肤且存在 `primaryButtonSheen` 时，内部维护 `hovered` 信号（`disabled` 为 `true` 或 `Window.get("main")?.state()?.focused === false` 时立即复位），使用内层 `overflow: "hidden"` 裁切容器播放 `550ms` `ease` 斜向高亮扫光，`reduceMotion() === true` 时跳过扫光。

#### 6. `desktop/src/skins/motion-controller.ts` (Create)

*   **Type / Scope**: 纯响应式动效暂停控制器（零 `"nsh"` 运行时依赖）
*   **Proposed Changes**: 导出纯函数 `evaluateBackdropMotion(snapshot)`、控制器工厂 `createBackdropMotionController(inputs)` 以及 `motionPaused()` / `setMotionPaused()` / `restoreMotionPreference()`（读写 `"game-launcher-skin-motion-paused"`）。输入读取 `Window.get("main")?.state()`（`null` 时按 `{ focused: true, minimized: false, visible: true }` 兜底）；日志通过可选 `logger?: Pick<LogsApi, "uiLog">` 注入（默认 no-op，严禁隐式调用 `nativeDesktop()`），仅在 `renderMode` 或 `pauseReasons` 变化边沿输出。

#### 7. `desktop/src/skins/index.ts` (Create)

*   **Type / Scope**: 内置皮肤注册表与统一出口（合并原 `registry.ts`）
*   **Proposed Changes**: 导出 `builtinSkins`（首期仅登记 `qingyaosuyueSkin`）、`findSkin(id)`、`isValidAppearance(value)` 及外观选项元数据（供 `Settings` 预览使用）。不创建 `default-skin.ts`。

#### 8. `desktop/src/theme.ts` (Modify)

*   **Type / Scope**: 外观状态、原子切换入口与测试 DI 接缝
*   **Proposed Changes**: 将 `ThemeChoice` 扩展为 `AppearanceId`（保留 `themeChoice()`、`restoreTheme()`、`chooseTheme()` 签名语义）；新增导出 `activeSkin(): SkinDefinition | null` 与 `bindThemeLogger(uiLog)`；新增 `ThemeRuntime` 依赖注入接缝与 `resetThemeForTest()`（重置 `choice`、`chosen` 与注入依赖，供单测验证 `setTheme` 抛错回滚）。`applyAppearance()` 改为**先** `try { setTheme(skin.theme) }` 成功后再在 `batch()` 内提交 `setColorScheme()`、`Scrollbar.setTheme()` 与 `choice` 信号；未知 `Storage` 值或 `setTheme()` 抛错时回退 `"system"` 并写 `warn`/`error` 日志。

#### 9. `desktop/App.tsx` (Modify)

*   **Type / Scope**: 应用启动入口
*   **Proposed Changes**: 保持**同步 `mount()`**（不加 `Promise.race` 等待）；在同步 `nativeDesktop()` 之后立即调用 `bindThemeLogger(nativeLogsApi().uiLog)`，并异步触发 `void reference.start()`、`void updates.start()`、`void restoreTheme()`、`void restoreMotionPreference()`。不修改 `desktop/src/main-window.tsx`。

#### 10. `desktop/src/shell.tsx` (Modify)

*   **Type / Scope**: 主窗口根布局与单一背景宿主
*   **Proposed Changes**: 实例化 `BackdropMotionController`；根节点包裹 `<SurfaceContext.Provider value={motion.renderMode() === "shader" ? "glass" : "solid"}>`；互斥替换原有 `zIndex: 0` 双色渐变 `<View>`（`activeSkin() === null` 时保留原双色渐变；否则调用 `skin.ornaments.backdrop`，传入响应式 accessor `paused`、`renderMode` 与 `onShaderError`）；`update-notice-bar` 按钮应用 `recipes.plaque(surfaceMode)`。`Shell` 本身保持零皮肤 ID 分支、零硬编码青瓷渐变。

#### 11. `desktop/src/app-dialog.tsx` (Modify)

*   **Type / Scope**: 全仓 8 处模态弹窗统一根封装
*   **Proposed Changes**: 在 `AppDialog` 内单点读取 `dialogRecipe()`，向 `<Dialog>` 注入 `class`、`style` 与 `backdropClass` 默认值（仍允许显式 props 覆盖，例如特殊宽度弹窗保留宽度类）。

#### 12. `desktop/src/library-styles.ts` 与 `desktop/src/cheat-ui.tsx` (Modify)

*   **Type / Scope**: 共享样式入口（纯 Token 保留静态，核心表面新增响应式配方函数）
*   **Proposed Changes**: 保留全部纯 Tier 1 Token 静态 `string` 导出不变（`primaryButton`、`secondaryButton`、`tonalButton`、`iconButton`、`iconButtonLarge`、`inputClass`、`popupClass`、`dialogClass`、`menuItem*`、`cardClass`、`smallButton`、`multiInput`）；在 `library-styles.ts` 新增 `primaryButtonRecipe(extra?: string): SkinRecipe` 与 `dialogRecipe(): DialogRecipe`，在 `cheat-ui.tsx` 新增 `cardRecipe(extra?: string): SkinRecipe`。默认主题下（`activeSkin() === null`）直接返回既有 class 且 `style` 为 `undefined`。

#### 13. `desktop/src/app-top-bar.tsx` (Modify)

*   **Type / Scope**: 主窗口悬浮胶囊顶栏
*   **Proposed Changes**: 顶栏容器应用 `recipes.topBar(surfaceMode)`；插入 `ornaments.topBarOrnament?.()`（`pointerEvents: "none"`，不拦截 `TitleBar` 拖拽和点击）；主标题 `<Text>` 应用 `recipes.displayTitle()`。不在顶栏添加动效暂停按钮。

#### 14. `desktop/src/library.tsx` (Modify)

*   **Type / Scope**: 游戏库主页面
*   **Proposed Changes**:
    *   `cover-light` 条件增加 `&& (activeSkin()?.allowCoverAmbientLight ?? true)`。
    *   `GameCard`：将封面 `overflow-hidden` 下移至封面容器；应用 `recipes.card` / `recipes.cardSelected`（展开 `StateStyleProps`）；选中时挂载 `ornaments.selectedCardOverlay?.()`。
    *   横向轮播 `<Scroll>` 的 `contentClass` 改为 `activeSkin()?.recipes.carouselContentClass() ?? "flex flex-row items-start gap-4 px-1 pb-2 pt-1"`；显式 `<Scrollbar>` 接入 `recipes.carouselScrollbar()`。
    *   `DetailPanel`：应用 `recipes.plaque(surfaceMode)`、挂载 `ornaments.detailPanelWatermark?.()`、标题应用 `recipes.displayTitle()`、**两处分割线**（[line 473](../../desktop/src/library.tsx#L473) `h-px` 与 [line 480](../../desktop/src/library.tsx#L480) `border-t`）统一替换为 `recipes.divider()`。
    *   `play-game` 与 `add-game` 替换为 `<SkinPrimaryButton>`；`empty-import-game` 改用 `primaryButtonRecipe()`。
    *   `library-search`、`show-archive`、`refresh-library` 与 `guide-entry` 仅依赖 Tier 1 Token，自动换色无需改动 `style`。

#### 15. `desktop/src/settings.tsx` (Modify)

*   **Type / Scope**: 设置页与外观选择器
*   **Proposed Changes**: `SettingsCard` 应用 `recipes.plaque(surfaceMode)` 与标题 `recipes.displayTitle()`；重构 `AppearanceSection` 保留 `ToggleGroup` + `Toggle` 原语（改为 `flex-wrap` 自动换行，保持 `pressed` 语义与 `theme-light`/`theme-dark`/`theme-system`，新增 `theme-qingyaosuyue`，文案注明「仅保存在本机，不同步」）；仅在 `activeSkin()?.hasAnimatedBackdrop === true` 时显示 `Checkbox`（`testID="skin-motion-toggle"`，标签 `"启用背景动效"`，`checked={!motionPaused() && !reduceMotion()}`，`disabled={reduceMotion()}`），开启 `reduceMotion()` 时展示内联说明 `已随系统「减弱动态效果」设置暂停`。

#### 16. 主窗口内 `cardRecipe` / `primaryButtonRecipe` 消费点及冗余 `backdropClass` 清理 (Modify)

仅收敛实际消费 `cardClass`、`primaryButton` 或硬编码 `backdropClass="bg-black/40"` 的主窗口文件（不改业务逻辑与 `testID`；`guide-window.tsx`、`reference-window.tsx`、`cheat-prompts-ui.tsx` 因纯 Token 静态导出自动换色，**零代码改动**；不触碰 `cheat-tools.tsx` 中既有的未用 `secondaryButton` 导入）：

*   `desktop/src/about-updates.tsx`：`primaryButton` → `primaryButtonRecipe()`
*   `desktop/src/agent-run-ui.tsx`：`cardClass` → `cardRecipe()`（3 处）
*   `desktop/src/cheat-import-ui.tsx`：`cardClass` → `cardRecipe()`（9 处，保留第 747 行悬停 `border-primary` 条件类叠加）
*   `desktop/src/cheat-tools.tsx`：`cardClass` → `cardRecipe()`（2 处）
*   `desktop/src/cheats.tsx`：`cardClass` → `cardRecipe()`（8 处）
*   `desktop/src/cover-settings.tsx`：`primaryButton` → `primaryButtonRecipe()`；移除冗余 `backdropClass="bg-black/40"`（交由 `AppDialog` 注入）
*   `desktop/src/drive-settings.tsx`：`primaryButton` → `primaryButtonRecipe()`；移除冗余 `backdropClass="bg-black/40"`
*   `desktop/src/library-form.tsx`：`primaryButton` → `primaryButtonRecipe()`（3 处）；移除 3 处冗余 `backdropClass="bg-black/40"`
*   `desktop/src/library-launch.tsx`：`primaryButton` → `primaryButtonRecipe()`（2 处）；移除 2 处冗余 `backdropClass="bg-black/40"`
*   `desktop/src/save-dialog.tsx`：`primaryButton` → `primaryButtonRecipe()`；移除冗余 `backdropClass="bg-black/40"`
*   `desktop/src/screenshot-settings.tsx`：`primaryButton` → `primaryButtonRecipe()`

#### 17. 测试套件拆分与补齐 (Create / Modify)

*   `desktop/src/skins/skins.test.ts` (Create)：纯 TS 单元测试（零 `"nsh"` 运行时导入），覆盖 `evaluateBackdropMotion` 全量真值表（5 路暂停条件 + `shadersAvailable=false` + `shaderFailed=true` + 边沿日志触发次数无重复）、WCAG AA 对比度计算、`compileSkinTheme` 编译期 `satisfies` 键校验、`userPaused` 不被临时失焦覆盖。
*   `desktop/skins.test.tsx` + `desktop/test/skins-harness.tsx` (Create)：headless `nsh test` 集成测试，覆盖切换至 `qingyaosuyue`、切回 `system` 恢复默认主题、`storage["game-launcher-theme"]` 读写与未知值回退 `"system"`、`ThemeRuntime` 注入模拟 `setTheme` 抛错时不留半应用状态、`skin-motion-toggle` 复选框可见性与持久化至 `"game-launcher-skin-motion-paused"`、`reducedMotion: true` 禁用与提示文案、Shader 错误降级渲染 `skin-backdrop-static`。
*   `desktop/App.test.tsx` (Modify)：保留现有全部同步挂载断言不变，仅补最小回归确认 `App.tsx` 同步挂载与 `bindThemeLogger` 接线正常。
*   `desktop/reference.test.tsx` 与 `desktop/src/guide-window.test.tsx` (Modify)：在副窗口已打开状态下断言树中不存在 `id:skin-backdrop-shader`，并保持既有 `opacity` 断言全绿。

#### 18. 文档同步 (Modify)

*   [GLOSSARY.md](../../GLOSSARY.md)：新增「外观 / 内置皮肤」词条，明确区分基础外观（浅色/深色/跟随系统）与内置皮肤（如「青瑶素月」），注明仅保存在本机、不同步。
*   [desktop/README.md](../../desktop/README.md) 与 [desktop/src/README.md](../../desktop/src/README.md)：同步 `nsh.json` 版本号（由陈旧的 `0.5.3` 更正为 `0.6.0`）、补充 `skins/` 模块结构、补齐既有文档遗漏的 `GuideScene` 说明，以及“全局实色底座 Token 与 `SurfaceContext` 玻璃层分离”的新不变量。

### Verification Plan

*   **Stage 0 前置 Windows 真机 Spike 验证**：按 `Technical Plan §9` 记录全部实测数据与结论，锁定 `glass` 实现（`blur` vs `translucent-solid`）与 `renderScale`。
*   **类型检查与编译**：执行 `nsh check desktop`（验证 TSX 类型检查与 Rust crate 编译通过）；同时执行 `git diff` 核验零 Rust 源码改动。
*   **Rust 测试**：`cargo test --locked --workspace`（确认零 Rust 回归）。
*   **Headless 自动化测试**：`nsh test desktop`（覆盖全部既有测试及新增 `desktop/src/skins/skins.test.ts`、`desktop/skins.test.tsx`，重点验证 `App.test.tsx` 同步挂载、`library.test.tsx` `1100×780` / `1100×600` 几何断言与 `reference.test.tsx` `opacity` + 无 Shader 断言、`guide-window.test.tsx` 无 Shader 断言）。
*   **Windows 验收包构建**：`cd desktop; nsh package --target windows`，确认 `desktop/.nsh/out/game-launcher-nsh/game-launcher-nsh.exe` 产物体积较基线增量 `< 1 MiB` 且远低于 `128 MiB` 上限。
*   **Windows 真机人工验收清单**：
    1. Windows 系统深色模式下切至「青瑶素月」，核验原生弹窗、`GuideScene` 系统标题栏无黑底撕裂；
    2. 三页切换连续动效不重置、`cover-light` 未染污背景、选中卡片金角/发光/上浮未裁切、`play-game` 与 `add-game` 悬停扫光正常；
    3. 切回 `浅色 / 深色 / 跟随系统` 完整恢复默认样式与系统滚动条；
    4. 窗口失焦、最小化、启动游戏后任务管理器确认空闲 GPU 占用回落至静态默认主题基线，切回从原相位续播无跳变；开启系统“减弱动态效果”显示禁用复选框与内联说明；
    5. 「速查窗口」透明度设为 65%/80% 呼出至暗色游戏上方，确认文字清晰且无双重透明；
    6. 模拟未知存储值与 `--update-trial` 启动流程，确认正常回退并成功写出 `ready` 标志。

--------------------------------------------------------------------------------

*Resolved with EGM Review*
