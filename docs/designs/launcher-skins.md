# 内置皮肤架构与首套动态皮肤「青瑶素月」

* **Author:** andrewli
* **Date:** 2026-12-20

## Overview

本方案旨在扩展 Windows 桌面端游戏启动器（基于 `nsh` 框架）的外观能力：打破当前 [theme.ts](../../desktop/src/theme.ts) 仅支持静态 Material 3 浅色 / 深色 / 跟随系统的限制，建立一套可扩展的**内置皮肤架构**（由开发者维护并随版本发布，不做外部插件），并同步交付首套带动态背景与材质装饰的内置皮肤**「青瑶素月」**（适配当前包含游戏库、金手指、设置、弹窗以及攻略/速查双副窗口的完整功能布局）。

核心目标用户为使用个人游戏启动器的桌面端玩家。新皮肤与现有的「浅色 / 深色 / 跟随系统」作为平级外观选项共存并仅保存在本机（不同步云端）；主窗口内各页面共享 `Shell` 底层同一份低开销动态背景与统一配色材质，独立子窗口（攻略窗口、置顶速查窗口）仅继承配色、字体与静态高可读表面，且所有动效在主窗口失焦、最小化、不可见、系统减弱动态效果或用户手动暂停时停止，避免抢占游戏 GPU/CPU 资源。

## Analysis

以下分析由 7 个独立 Goldfish 视角（Design、Codebase Details、Zoom-Out/YAGNI、Comprehension/UX、Implementation Readiness、Structural、Inventive Catalyst）对照仓库真实源码与 `nsh` 类型定义评审后去重整合，并已合入作者对全部 5 项开放决策的拍板结果。

### 一、核心工程矛盾与 TRIZ 消解方案

#### 矛盾 1：皮肤视觉表达力 vs. 多页面/多窗口维护成本与防过早抽象
- **矛盾所在**：
  - `nsh` 原生 `setTheme()` 可替换全局 `cssVars`（颜色、圆角、字体族），但无法表达复合表面材质（`backdropFilter`、多层外/内 `boxShadow`、`backgroundImage` 渐变）和局部纹饰（顶栏云纹、选中卡片四角金括与上浮发光、详情卡内细线框与月云水印、主按钮悬停扫光）。同时 `nsh` 没有 CSS `::after` 伪元素与自定义 `@keyframes`（`animationName` 仅 5 个内置枚举），且 `ViewStyle` 不支持 `fontFamily` 继承（仅 `TextStyle` 有 `fontFamily`，正文须走主题 `font-sans`，衬线标题须显式应用 `font-serif`）。
  - 现有代码全仓混用 40+ 个 `md-sys-color-*` 与 shadcn token（`foreground`、`muted-foreground`、`popover`、`primary`、`destructive` 等），且 [library-styles.ts](../../desktop/src/library-styles.ts) 与 [cheat-ui.tsx](../../desktop/src/cheat-ui.tsx) 全部导出静态 `const` class 字符串，卡片与弹窗样式散落在 6+ 个文件中。
  - Zoom-Out 视角提醒：当前仅落地 1 套新皮肤，搭建重型通用皮肤引擎会违背 Rule of Three；若为单款皮肤散落大量条件分支，会在 1200–1550 行级别的大文件（`library.tsx`、`cheats.tsx`、`guide-window.tsx`）中堆积维护债。
- **采用模式（Intermediary + Inversion + Bounded Slots）**：
  - 采用**三层轻量化皮肤契约（`SkinDefinition`）**，不建重型插件框架，同时禁止业务页面按 `skinId` 写 `if` 分支：
    1. **Tier 1 — Native Tokens**：完整覆写 40+ 项 `md-sys-color-*` 与 shadcn token，喂给 `nsh.setTheme()`，零业务代码改动同步全部主/次窗口。
    2. **Tier 2 — Semantic Surface Recipes**：将分散的静态 class 常量收敛为薄响应式样式配方/原语（`panel`、`card`、`selectedCard`、`primaryButton`、`secondaryButton`、`tonalButton`、`dialog`、`popup`、`divider`、`scrollbar`、`displayTitle`），集中承载渐变、阴影与毛玻璃开关。
    3. **Tier 3 — Bounded Nullable Ornament Slots**：开放 5 个可空、无状态、`pointerEvents: "none"` 且不改布局盒模型的装饰槽位（`backdrop`、`topBarOrnament`、`selectedCardOverlay`、`detailPanelWatermark`、`primaryButtonSheen`），默认外观全部返回 `null`，为「青瑶素月」保留完整视觉特征而不污染业务组件。
  - **代码库冲突修复**：[library.tsx](../../desktop/src/library.tsx) 当前在 `page-library` 内部渲染了一层 `zIndex: 0` 的全屏封面漫反射光晕 `cover-light`（`blurRadius={80}`），会直接覆盖并染污 `Shell` 级动态背景，由皮肤字段 `allowCoverAmbientLight: boolean` 统一仲裁；`GameCard` 当前的 `overflow-hidden` 与轮播区 `pt-1` 会裁切卡片上浮和金光外框，须将封面裁切与外框发光分层并留出安全内边距；滚动条须同时覆盖全局 `Scrollbar.setTheme()` 与 `library.tsx` 中显式挂载的独立 `<Scrollbar>`。
- **次生权衡**：初期需要一次集中收敛重构 [library-styles.ts](../../desktop/src/library-styles.ts) 与各处手写卡片；未来若有皮肤想在未预留区域增加装饰，需显式扩展槽位契约。
- **Ideal Final Result (IFR)**：新增内置皮肤只需添加一个自包含皮肤模块并登记一行，对游戏库、金手指、设置、攻略与速查页面的业务逻辑改动为 0。

#### 矛盾 2：全局 `setTheme()` 共享 vs. 独立副窗口（特别是置顶「速查窗口」）可读性
- **矛盾所在**：
  - `setTheme()` 跨窗口全局生效，而 [App.tsx](../../desktop/App.tsx) 同进程挂载三个 `<Window>`：`MainWindow`、`ReferenceScene`（[reference-window.tsx](../../desktop/src/reference-window.tsx)，无边框 `transparent` 浮窗 + 用户可调 30%–100% 透明度，直接盖在游戏画面上）和 `GuideScene`（[guide-window.tsx](../../desktop/src/guide-window.tsx)，无动态背景 + 系统标题栏）。
  - 如果把毛玻璃所需的低不透明度颜色直接写进全局 `md-sys-color-panel`，会导致 `ReferenceScene` 双重透明糊成一片（并破坏 `reference.test.tsx` 对 `opacity` 的断言）、模态弹窗透字、`GuideScene` 失去层次。
  - 若在 Windows 深色模式下选择浅色系「青瑶素月」却保留 `setColorScheme("system")`，会导致系统原生 `AlertDialog`、`GuideScene` 系统标题栏与 `dark:` 类维持深色，与浅青界面割裂。
- **采用模式（Two-Tier Window Surface + Atomic Orthogonal Projection）**：
  - **两层材质隔离**：全局 `setTheme()` 注入的基础表面 token（`md-sys-color-panel`、`card`、`popover`、`background`）保持高可读实色/近实色，供 `ReferenceScene`、`GuideScene`、弹窗和降级态安全复用；半透明毛玻璃材质仅在 `Shell` 提供的 `surfaceMode: "glass"` 上下文内生效，副窗口默认 `"solid"` 且绝不挂载第二套动态背景。
  - **置顶「速查窗口」首期策略**：直接继承「青瑶素月」上述高可读浅色实色底座，保持与整体皮肤一致；在 Windows 真机暗色游戏场景下实测，如确认存在眩光干扰再后续迭代支持独立深色覆层选项。
  - **原子极性投影**：每个内置皮肤显式声明 `baseColorScheme: "light" | "dark"`，在 `batch()` 中同步执行 `setColorScheme(skin.baseColorScheme)` + `setTheme(skin.theme)`；切回 `light`/`dark`/`system` 时执行 `setTheme(null)` + `setColorScheme(choice)`。

#### 矛盾 3：GPU 氛围动效 + 毛玻璃通透感 vs. 高刷屏功耗、Windows 实测未知风险与编写复杂度
- **矛盾所在**：
  - `<Shader>` 没有原生 `frameRate` 限帧属性，且 `renderScale` 默认为 `1`；只要 WGSL 读取了 `nsh.time`，在 144Hz–240Hz 游戏显示器上会按原生高刷满帧运行。
  - Windows 端 `backdropFilter: blur(12-18px)`（窗口内对 `<Shader>` 模糊，区别于仅模糊桌面的 `windows={{ backdrop }}`）在当前代码库无先例，在横向滚动的多张卡片上叠加实时模糊存在离屏重采样瓶颈风险。
  - 在纯 WGSL 中手写 4 层元素（水墨云雾 + 呼吸月环 + 贝塞尔流云丝带 + 40 颗金箔粒子）调优成本高。
- **采用模式（保留完整 4 层与毛玻璃目标态 + 低分辨率/限帧 + 确定性降级档位）**：
  - **保留完整 4 层视觉表现**：保留青瑶水墨雾气、呼吸月环、流云丝带与金箔星尘；技术实现优先采用低分辨 `<Shader renderScale={0.35~0.5}>`（必要时可拆分为“低频雾气 Shader + 一次录制 `Path2D` 与 `AnimatedValue` 驱动的 `<Canvas>`”，由 Spike 1 验证画质与开销），若高刷屏功耗偏高则以 `Animated.loop` + `TimingConfig.frameRate: 30` 驱动自定义时间 uniform（原生线程推送，零 JS 每帧回调）。
  - **离散确定性降级档位**：禁止「去掉模糊但保留低不透明度」导致文字透底的破损态，亦禁止基于实时 FPS 抖动自动震荡切换。定义 3 档清晰降级：`blur`（目标态：完整毛玻璃）→ `translucent-solid`（Spike 2 若发现毛玻璃瓶颈，则回落至高不透明度玉白渐变实色面板 `alpha >= 0.90` + 内高光 `inset boxShadow` + 细金边，取消 `backdropFilter`）→ `static-fallback`（`!shadersAvailable()` 或 `<Shader onError>` 时回退静态青瓷渐变）。
- **Ideal Final Result (IFR)**：前景交互帧率稳定不受背景拖累，背景以极低像素填充率运行；进入后台时渲染开销归零；即使无 GPU 或取消模糊，仍维持完整的青瓷玉质感与文字可读性。

#### 矛盾 4：「游戏运行中自动暂停」的数据缺口 vs. 零跨层耦合
- **矛盾所在**：
  - [desktop-native.d.ts](../../desktop/.nsh/types/desktop-native.d.ts) 目前没有向 TSX 暴露“是否有游戏会话正在运行”的接口；多窗口下应用级 `lifecycle()` 在用户操作 `GuideScene`/`ReferenceScene` 时仍为 `"active"`，不能代表 `MainWindow` 聚焦状态。
- **采用模式（零 Rust 改动 + 主窗口级状态机）**：
  - 统一由纯响应式 `BackdropMotionController` 汇聚 `mainWindowFocused && !mainWindowMinimized && mainWindowVisible && !reduceMotion() && !userPaused && shadersAvailable()`（通过 `MainWindow` 的 `onFocusChange` / `onModeChange` 或 `currentWindow().state()` 获取主窗口自身状态，不依赖应用级 `lifecycle()`）。
  - **已知次生权衡**：覆盖单屏游戏、最小化与切窗等绝大多数场景且零 Rust 改动、零轮询开销；仅在“双屏模式下副屏运行游戏同时用户主动点击主屏启动器使其聚焦”时背景动画会继续运行（此时用户可通过设置页暂停开关手动关闭）。

#### 矛盾 5：中式衬线标题质感 vs. 128 MiB 更新包上限与冷启动耗时
- **矛盾所在**：
  - Windows 不预装 `Noto Serif SC`；完整 CJK 衬线字体单字重 10–25 MB，会明显增大便携更新 ZIP（[src/update.rs](../../src/update.rs) 硬上限 `128 MiB`、超时 120s）。
- **采用模式（v1 零包体系统字体回退栈）**：
  - 首期不打包任何中文字体文件，也不增加冷启动或更新包体积；衬线标题仅在语义化标题组件应用系统字体回退栈 `"Noto Serif SC", "Source Han Serif SC", "STSong", "SimSun", serif`（本机已装思源宋体时自动命中，未安装时回退系统衬线体），正文保持清晰无衬线体。
  - 若 Spike 4 真机验收确认 Windows 原生回退观感不可接受，再在后续独立迭代评估打包单字重 WOFF2 常用汉字子集 + `registerFont()` 懒加载。

### 二、UX、可访问性、稳定性、可观测性与测试关键风险

1. **色彩对比度与领域语义色缺口（Blocker）**：
   - 在月白底 `#F3F6F5` 上，砂金 `#BC9B6C`（~2.3:1）与青瑶 `#7A9493`（~3.0:1）均低于 WCAG AA 正文标准（4.5:1）。浅底正文与关键标签必须使用深墨灰 `#2A3131`/`#484E4E` 或深青 `#3B5F5C`，砂金与浅青仅限装饰描边、发光或深底反白。
   - 必须为皮肤完整定义领域状态色（`destructive`、`待裁决`、`损坏`、`已失效`、`不可逆项`、`已错过`、`已验证`），避免装饰性金光被误读为警告态。
2. **动效暂停开关与外观设置 UI 契约**：
   - **开关落点已锁定**：置于「设置 → 外观」区域内（仅在选中带动态背景的皮肤时显示），不侵入 [app-top-bar.tsx](../../desktop/src/app-top-bar.tsx) 顶栏，彻底规避 `420px` 最小窗宽挤压及隐藏态 `LibraryPage` 多实例顶栏副作用。
   - **暂停状态优先级**：临时自动暂停（主窗口失焦/最小化/不可见）不得改写用户保存在本地的手动暂停偏好；当系统开启 `reduceMotion()` 时默认遵循系统减弱动态效果（暂停动效并在设置页展示内联提示，避免静默点击无效）。
   - **外观设置升级与术语对齐**：[settings.tsx](../../desktop/src/settings.tsx) 的单行 `ToggleGroup` 需升级为可换行选项或带色板/明暗标记的预览选择器，并在 [GLOSSARY.md](../../GLOSSARY.md) 与设置页明确「外观 / 皮肤」仅保存在本机、不同步。
3. **自更新 Trial 安全、回滚兼容与启动防闪烁（Blocker）**：
   - 自更新器 [game-launcher-updater.rs](../../src/bin/game-launcher-updater.rs) 依赖 `--update-trial` 阶段主程序成功写出 `ready`；若 WGSL 编译崩溃、无 GPU 驱动异常或 `setTheme()` 抛 `TypeError` 导致启动失败，新版会被写入 `update-blocked` 并强制回滚。因此 `setTheme()` 必须 `try/catch` 回退 `setTheme(null)`，`<Shader>` 必须兜底 `shadersAvailable()` 与 `onError`，且皮肤初始化严禁阻塞 `updates.start()`。
   - 本地 `Storage` 键 `"game-launcher-theme"` 遇未知/已下线皮肤 ID 时静默回退 `"system"`；动效暂停偏好使用独立本地键（如 `"game-launcher-skin-motion-paused"`）。
   - [App.tsx](../../desktop/App.tsx) 当前 `void restoreTheme()` 未等待即 `mount()`，全套换肤后会出现 1–3 帧 FOUC，设计阶段需明确启动等待策略（如带 50ms 超时兜底的 pre-mount 恢复）。
4. **可观测性与测试边界（Major）**：
   - 复用 `Desktop.uiLog`：`warn/error` 记录 `setTheme` 异常回退、`<Shader onError>`、`shadersAvailable=false` 降级；`debug` 仅在状态变化边沿记录皮肤切换与暂停原因集合（严禁逐帧日志）。
   - `nsh test desktop`（headless）覆盖存储恢复、容错回退、基础颜色/圆角/边框/阴影、多窗口不含 `<Shader>` 节点以及纯逻辑 `BackdropMotionController`；视觉、模糊、GPU 功耗与字体渲染必须走 Windows 真机验收清单。
   - 保护既有 `app.test.tsx`、`library.test.tsx`（含 1100×780 / 1100×600 几何断言）与 `reference.test.tsx`（`opacity` 断言）不发生回归。

## Goals vs. Non-Goals

* **In-Scope Goals:**
  - 建立内置皮肤注册表与三层轻量化皮肤抽象（全量双套 Token + 语义表面配方 + 5 个有限无状态装饰槽位），替换当前分散的静态 Material 3 样式耦合。
  - 与现有「浅色 / 深色 / 跟随系统」同级共存并仅保存在本机，确保版本回滚与异常配置的零崩溃回退。
  - 交付首套内置动态皮肤**「青瑶素月」**（保留 4 层动态背景、局部装饰槽位与毛玻璃目标态，适配当前多页面完整布局及双副窗口）。
  - 主窗口各页面共享 `Shell` 底层单一低开销动态背景；独立副窗口（攻略窗口与置顶速查窗口）首期直接继承高可读浅色实色表面与配色字体，不运行第二份背景动画。
  - 在「设置 → 外观」提供动效手动暂停开关，并基于主窗口焦点/最小化/可见性、系统 `reduceMotion` 与 `shadersAvailable()` 实现确定性自动停帧与降级（零 Rust 改动）。
  - v1 衬线标题采用零打包体积的系统字体回退栈。
  - 在正式完整实现前，通过 Windows 真机技术 Spike 验证 WGSL `<Shader>` 性能与暂停语义、`backdropFilter` 叠加表现、视觉原语支持度及系统字体渲染效果。
* **Out-of-Scope Non-Goals:**
  - 外部/第三方运行时皮肤插件系统、动态脚本加载器、插件沙箱与社区皮肤商店。
  - 皮肤偏好与动效设置的云端跨设备同步（维持仅本机生效）。
  - 为每套皮肤强制提供浅色 + 深色双变体（每套内置皮肤固定自身基准明暗极性）。
  - 在 `desktop-native` 中新增跨进程活跃游戏会话轮询接口。
  - v1 捆绑大体积中文字体文件或引入第三方字体许可证打包流程。
  - 在 `AppTopBar` 顶栏添加常驻动效开关。
  - 皮肤更改核心页面信息架构、业务交互流程，或引入视频/音频背景。
  - 为金手指页、设置页、攻略窗口或速查窗口逐页定制独立插画特效与第二套实时背景动画。

## Alternatives Weighed

1. **外部插件形式导入自定义皮肤（代码插件或第三方皮肤包）**
   - *Rejected by author*: `nsh` 应用编译为 `bundle.nshc` 并绑定高权限 `desktop-native`，缺乏安全沙箱；当前皮肤全部由作者自行制作随版本发布，构建插件加载器、校验与长期 UI API 兼容层投入产出比极低。
2. **首期将「青瑶素月」大幅裁剪为极简换色 + 双层雾气月环（砍掉丝带、金尘、局部装饰与毛玻璃）**
   - *Rejected by author*: 过度裁剪会削弱「青瑶素月」原型辨识度与本次皮肤架构对复杂视觉表现的验证价值；改为保留完整 4 层背景、有限装饰槽位与毛玻璃目标态，通过前置 Windows 真机 Spike 门禁和确定性降级档位控制性能风险。
3. **在 `desktop-native` 新增跨进程活跃游戏会话查询接口以覆盖双屏前台游玩暂停**
   - *Rejected by author*: 为低频边缘场景（双屏副屏跑游戏同时主屏主动聚焦启动器）引入跨 Rust/TS 轮询接口增加维护面；改用零 Rust 改动的主窗口聚焦/最小化/可见性自动暂停。
4. **v1 打包单字重 WOFF2 中文字体子集（1–4 MB）**
   - *Rejected by author*: 优先控制便携版包体与冷启动复杂度，v1 先用零体积系统字体回退栈，待 Windows 真机验收确有必要时再评估子集化打包。
5. **在 `AppTopBar` 顶栏常驻「暂停/恢复动效」快捷图标按钮**
   - *Rejected by author*: 顶栏在 `420px` 最小窗宽下已承载双行标题、3 页导航、页面动作和窗口控制按钮，且跨页挂载；改放进「设置 → 外观」区域，仅在动态皮肤下展示。
6. **首期为置顶「速查窗口」强制拆分独立深色高对比模式**
   - *Rejected by author*: 先保持跨窗口视觉统一，通过两层材质隔离让速查窗口直接继承高可读实色浅底并在暗色游戏内实测，若实测确实刺眼再后续调整。
7. **照搬 Web 原型用 JS `requestAnimationFrame` 每帧重绘全屏 `<Canvas>`**
   - *Rejected*: `nsh` 的 `<Canvas>` 为命令录制原生回放模型，每帧从 JS 重录跨桥接开销大，不如 GPU `<Shader>`（支持 `renderScale` 与 `paused`）或原生 `AnimatedValue` 驱动高效。
8. **在攻略窗口与置顶速查窗口运行第二份实时动态背景**
   - *Rejected*: 独立 `<Window>` 各自持有渲染表面，双份实时背景会翻倍消耗 GPU，且置顶速查窗口叠加动态背景与毛玻璃会破坏游戏期间可读性。
9. **仅靠 OS 窗口遮挡剔除保证玩游戏时不消耗 GPU**
   - *Rejected*: Windows 上无边框窗口化游戏与双屏场景不会触发最小化，OS 不会自动停止未暂停的 `<Shader>`，必须在应用层通过主窗口状态显式停帧。
10. **通过临时释放并争抢 `launcher.lock` 检测游戏是否运行**
    - *Rejected*: 复用 `updates.rs` 的排他锁探测方式会制造与多开保护和自更新器的竞态窗口。
11. **去模糊但保留低不透明度毛玻璃作为性能降级**
    - *Rejected*: 移除 `blur` 后保留低透明底色会让流动背景穿透卡片干扰文字阅读；降级必须直接切至高不透明度玉白渐变实色面板。

## Key Decisions & Staging for Next Steps

### 已锁定决策（供 `/egm-draft` 直接继承）
1. **内置架构与交付范围**：内置皮肤注册表 + 三层轻量化契约（全量 40+ 双套 Token + 语义表面配方 + 5 个有限无状态装饰槽位），同步交付适配完整多页面布局的「青瑶素月」（4 层动态背景 + 局部装饰 + 毛玻璃目标态，附确定性降级档位）。
2. **外观共存与存储**：与「浅色 / 深色 / 跟随系统」同级共存，仅保存于本机 `Storage`（`"game-launcher-theme"` 遇未知 ID 回退 `"system"`；动效开关使用独立本机键）。每个皮肤声明固定 `baseColorScheme` 并在 `batch()` 中与 `setTheme()` 原子切换。
3. **跨窗口材质隔离**：全局 `setTheme()` 基础表面 token 保持高可读实色/近实色，主窗口毛玻璃仅在 `Shell` 上下文启用；「攻略窗口」与置顶「速查窗口」首期直接继承静态浅色高可读表面与配色字体，不运行第二套动态背景。
4. **动效暂停机制（零 Rust 改动）**：纯响应式 `BackdropMotionController` 依据主窗口 `focused && !minimized && visible` + `reduceMotion()` + `shadersAvailable()` + 手动暂停开关控制停帧；手动暂停开关置于「设置 → 外观」（仅动态皮肤显示），临时自动暂停不改写用户手动偏好，系统开启 `reduceMotion()` 时默认遵循系统并展示说明。
5. **字体策略**：v1 零打包体积，衬线标题使用系统字体回退栈 `"Noto Serif SC", "Source Han Serif SC", "STSong", "SimSun", serif`，正文保持无衬线体。
6. **质量与稳定性基线**：满足 WCAG AA 正文对比度与完整领域语义状态色映射；所有 `setTheme`、`<Shader>` 须容错降级并接入 `Desktop.uiLog` 边沿日志，严禁阻塞 `--update-trial` 握手；处理 `cover-light` 冲突与 `GameCard` 裁切问题。

### 强制前置 Windows 真机 Spike 门禁（进入正式实现前，由 `/egm-draft` 写入实施前置步骤）
1. **Spike 1（WGSL `<Shader>` 性能与暂停语义）**：实测「青瑶素月」4 层背景在 `renderScale`（0.35–0.5）下（或低频 Shader + 一次录制 `Path2D`/原生动画 `<Canvas>` 混合方案）的 GPU 占用与掉帧率、`paused={true}` 是否真正零重绘且恢复无时间跳变，以及 `onError` 降级链路。
2. **Spike 2（`backdropFilter` 叠加动态背景）**：在动态背景上实测 `AppTopBar`、`DetailPanel` 与滚动 `GameCard` 的圆角模糊裁剪与滚动流畅度，确定默认启用 `blur` 还是直接落位 `translucent-solid`。
3. **Spike 3（视觉原语与滚动条）**：实测 Windows 后端对多层 `inset boxShadow`、`backgroundImage` 渐变、`Scrollbar.setTheme()` 及 SVG 装饰在 100%/150% DPI 下的渲染。
4. **Spike 4（系统衬线字体回退与速查窗口实测）**：实测 Windows DirectWrite 下系统衬线回退栈在中英日混排标题上的真实观感，以及暗色游戏上方呼出浅色实底「速查窗口」的实际可读性。

### 进入 `/egm-draft` 时的设计细化项
- `App.tsx` 启动阶段 `restoreTheme()` 是否采用短超时（如 50ms）pre-mount 等待以消除首帧 FOUC。
- `GLOSSARY.md`、`desktop/README.md` 与 `desktop/src/README.md` 术语及不变量同步清单。
