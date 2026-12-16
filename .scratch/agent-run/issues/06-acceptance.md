# 06 假 Agent 端到端与整体验收

Status: ready-for-agent
Type: implementation
Blocked by: 05

[需求规格](../spec.md) · 验收

## 范围

在 `tests/` 下提供一个假 Agent（独立测试二进制或脚本，从环境变量切换行为）：写合法 manifest、写非法 manifest、写多个 manifest、不写产物、非零退出、睡眠到超时、忽略取消。用它把 CLI 与桌面两条入口的路径跑全。

## 验收

- [ ] 七种行为各自覆盖，断言状态、退出码、运行目录内容与摘要文案。
- [ ] 宣称未点击前数据库完全不变：资源、版本、信任、默认、关联逐一断言。
- [ ] 取消与超时后无残留进程；运行目录与日志可用于事后诊断。
- [ ] 保留期清理与陈旧锁回收在集成测试里各覆盖一次。
- [ ] `cargo test --locked --workspace`、`node --test tests/*.mjs`、`tsc --noEmit` 通过；根目录 `npm run build` 与 `cargo build --locked --workspace` 通过。
- [ ] 交付 `target/debug/game-launcher-desktop.exe` 供人工验收，并在本票记录证据、限制与人工验收项。
