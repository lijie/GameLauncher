# 用 nsh 替换 Tauri 桌面壳

## 问题

当前桌面壳由 Tauri 2 + React 19 组成：`desktop/`（~3.1k LOC Rust 命令层，72 个 `#[tauri::command]`）和 `ui/`（~5.8k LOC TSX/TS，两个 webview 窗口）。为了采用更现代、口碑更好的 UI 方案，整体替换为 [longbridge/nsh](https://github.com/longbridge/nsh)（Native Shell）：TSX 渲染到原生视图（Windows：Win32/Direct2D/DirectWrite），Rust 通过 nshm crate 调用现有 `game-launcher` core。

## 范围

- 本次只交付 **Windows**（Win10 1809+ / Win11）。macOS 是后续独立 feature，选型保持跨平台可能（nsh 本身跨平台，macOS 14+）。
- 一次性迁移到现有 `ui/` + `desktop/` **功能对等**：主窗口全部页面、金手指速查悬浮窗、金手指库/导入/提示词、Agent 代跑、截图、存档与云同步、在线封面、日志、自更新与便携版。
- 不做：新功能；移动端 / Web / 终端 / GPUI 目标。

## 不变式

- `game-launcher` core crate 保持平台无关，UI 层不承载业务逻辑。
- 硬约束全部保留：
  1. 「金手指速查」悬浮窗：置顶、透明度、全局快捷键、拖拽定位；
  2. 无边框自绘标题栏 + 拖拽区域；
  3. 原生文件/文件夹选择对话框；
  4. 在线封面图 HTTPS 加载；
  5. 自更新 + 便携版。
- 视觉以 nsh / shadcn 风格组件与主题为新基线，不逐像素复刻 `liquid-glass.css`。
- 自更新沿用现有 ECDSA 签名、便携 ZIP、trial/commit 回滚与 `scripts/publish*.ps1` 发布流水线。
- 迁移期间 `main` 上的 Tauri 版本照常可发版；功能对等后合并并删除旧壳。

## 决策

1. 选 longbridge/nsh，不选 gpui-kit；不做验证性 spike，直接全量重写。
2. UI 用 nsh TSX 重写；可复用的纯 TS 逻辑保留迁移；现有 `game-launcher` core 通过 nshm crate 导出给 TSX。
3. 记录原先的备选 gpui-kit 被放弃的原因：全局快捷键、置顶悬浮、透明度、任意变换/模糊、图片 HTTP 缓存、更新器都需粘合，且没有性能优势证据。
4. 自更新复用现有自定义 updater，不切换 nsh 内置 updater；把 `desktop/src/updates.rs` 命令层逻辑迁到 nshm。
5. nsh 迭代快，跟随 stable：新增 `scripts/update_nsh.ps1` 快速升级 CLI、对齐 nshm crate 依赖并验证。
6. 仓库结构：新建 `desktop-nsh/`（独立 nsh app + nshm crate `ext/desktop-native/`，path 依赖根 `game-launcher`）；对等后删除 `desktop/`、`ui/` 及 npm 依赖，并把 `desktop-nsh/` 改名为 `desktop/`。
7. 分支：`feat/nsh-rewrite`。

## 契约

### 目录

```
desktop-nsh/
  nsh.json                       name game-launcher-nsh, id com.game-launcher.prototype
  App.tsx                        主窗口入口
  App.test.tsx                   nsh test 用例
  ext/desktop-native/            nshm crate（#[native_module("desktop-native")]）
    Cargo.toml                   依赖 nsh-core/nsh-base 0.10.x 与 game-launcher(path)
    src/lib.rs
```

### nsh 更新命令

`scripts/update_nsh.ps1`：

1. 记录旧版本 `nsh -V`；
2. `nsh upgrade stable`（CLI 与组件随版本匹配更新）；
3. 对齐 `desktop-nsh` 及其 nshm crate 的 nsh 依赖版本并 `cargo update`；
4. 运行 `nsh check desktop-nsh`（含 `cargo check`）；失败时提示可用 `NSH_VERSION=<旧版本>` 重跑安装脚本回退。
