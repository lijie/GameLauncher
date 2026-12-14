# 金手指开发地图

[需求规格](spec.md) · 阶段 00–10 属于第一版，编号从 01 开始。按依赖顺序实施，优先选择前置工作已验收的最小编号。状态表示已完成需求分诊，Blocked by 决定能否开工。

## Decisions-so-far

- 2026-12-14　用户确认 Q1–Q46 含 Q21 全部补充项。第一版同步 CT 和完整 Trainer 文件，保留本机独立信任。
- 2026-12-14　[阶段 00 已结票](issues/01-ce-probe.md#answer) · E.ct 选择 Yes 或 No 均可进入 CE 主界面，D.ct 可手动打开。保留玩家确认，计时跟随直接启动的游戏进程。跨权限和未保存提示分别留给 07、08 验证，不阻塞 02。阶段 04 通过前不开放自动启动。

- 2026-12-14　[03 托管原件与资源包已结票](issues/03-packages.md#answer) · 本机以 SHA-256 共享原件，和资源版本一起事务提交。v1 单份导出可离线导入，运行副本及本机许可由 04 接续。

## 任务索引

| 阶段 | 编号与任务 | 前置票 |
|---|---|---|
| 00 | [01 验证 CE 集成边界](issues/01-ce-probe.md) | - |
| 01 | [02 建立资源与版本模型](issues/02-catalog.md) | 01 |
| 01 | [03 托管原件与资源包](issues/03-packages.md) | 02 |
| 01 | [04 隔离运行副本与本机许可](issues/04-copies.md) | 03 |
| 02 | [05 全局金手指页与游戏入口](issues/05-library-ui.md) | 02,03 |
| 02 | [06 拖放预览和文本秘籍编辑](issues/06-import-ui.md) | 05 |
| 03 | [07 配置 CE 与 Trainer](issues/07-tools.md) | 01,04,05 |
| 03 | [08 编排游戏与工具生命周期](issues/08-session.md) | 07 |
| 04 | [09 建立使用前恢复点](issues/09-restore.md) | 08 |
| 04 | [10 开放受保护启动和历史追溯](issues/10-launch.md) | 09,06 |
| 05 | [11 同步原件与版本清单](issues/11-sync.md) | 10 |
| 05 | [12 处理并发变更与删除标记](issues/12-merge.md) | 11 |
| 06 | [13 提供 Agent CLI 契约](issues/13-cli.md) | 12 |
| 07 | [14 交付六份 Agent 模板与生成入口](issues/14-prompts.md) | 13 |
| 08 | [15 实现独立速查窗口](issues/15-reference.md) | 10,14 |
| 09 | [16 检测游戏变化与管理候选更新](issues/16-compatibility.md) | 13,14,15 |
| 10 | [17 收藏作者并应用搜索偏好](issues/17-authors.md) | 16 |
| 10 | [18 实现回收站与安全清理](issues/18-trash.md) | 12,16 |
| 10 | [19 完成可迁移导出与整体验收](issues/19-migration.md) | 17,18 |

## 公共验收要求

- 每票针对状态和失败路径添加可重复的测试，涉及桌面交互时同时记录 Windows 人工步骤、预期与实测。验证票记录环境与复现步骤。使用隔离测试库、无害样本及临时同步目录，勿覆盖个人存档。
- 每次功能变更后从仓库根目录依次执行 `npm run build`、`cargo build --locked --workspace`。确认 Debug 产物确实重建，记录路径、修改时间和结果。每个阶段交付可运行的 Debug 版，在交接中链接 `target/debug/game-launcher-desktop.exe` 供人工验收。
- 每张票在 Comments 追加测试结果、未通过项和关联产物。技术验证结果写入 Answer 并回链到地图。手动步骤和未验证能力不得标为已通过。
