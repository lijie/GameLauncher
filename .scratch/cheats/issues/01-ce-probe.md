# 01 验证 CE 集成边界

Status: needs-info
Type: spike
Blocked by: none

阶段 00 · [需求规格](../spec.md) · [公共验收要求](../map.md#公共验收要求)

## 范围

用本地测试程序和可信空表记录 CE 版本、权限、发现路径、指定表打开、实例复用、退出行为和手动回退。产出验证报告与后续自动化清单。

## 验收

- [ ] 分别测试已有实例、新实例、不同权限、脚本提示和短时启动器，逐项附复现步骤与结果。
- [ ] 对照游戏、工具的退出顺序验证计时归属，列出未验证能力，不关闭用户实例。
- [ ] 满足公共验收要求，在下方记录证据与限制。

## Comments

2026-12-14 · [验证记录与复测步骤](../ce-probe.md)。npm run typecheck、npm run build、cargo build --locked --workspace 通过。Debug 产物 `target/debug/game-launcher-desktop.exe` 从 11:02:23 重建至 16:49:44（本机时间，22,388,224 字节）。单测 launch_returns 通过，cargo test --locked --workspace 共 33 项通过。桌面助手无法启动（系统错误 3），未确认窗口加载、跨权限、脚本提示、关闭对话框或手动回退。保留待验收状态。

## Answer

本机 CE 7.7 的关联入口会先退，直接启动 x64 时观察到两个并存进程。仅能确认路径已传递。两种工具退出顺序均不影响现有游戏计时，短时父进程会提前结束会话。详见[证据和自动化清单](../ce-probe.md)，后续依赖见[任务地图](../map.md#decisions-so-far)。
