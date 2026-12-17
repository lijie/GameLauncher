# 06 金手指速查悬浮窗

Status: needs-triage
Type: implementation
Blocked by: 02, 03, 05

[需求规格](../spec.md) · 硬约束 1

## 范围

迁移 `desktop/src/reference.rs`（8 个命令）与 `ui/reference-window.tsx`、`ui/reference.ts`：

- 独立第二窗口（`<Window id="reference">`），内容为「金手指速查」。
- 悬浮窗能力：置顶（`level: "floating"`，可持久化开关）、透明度（view 级 opacity，范围 0.3–1）、全局快捷键（`GlobalShortcut`）、拖拽定位、按游戏跟随/选择/隐藏。
- 窗口位置/尺寸持久化与多显示器适配。

## 验收

- [ ] 速查窗可作为独立窗口打开，能置顶、调透明度、拖拽定位（硬约束 1）。
- [ ] 全局快捷键可在切换/退出游戏后依然打开速查窗。
- [ ] 设置持久化，主窗口与速查窗可互相触发更新。
