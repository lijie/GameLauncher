# 13 提供 Agent CLI 契约

Status: ready-for-agent
Type: implementation
Blocked by: 12

阶段 06 · [需求规格](../spec.md) · [公共验收要求](../map.md#公共验收要求)

## 范围

实现规格全部 cheats 子命令、JSON 模式、按项错误、幂等更新及导出。

## 验收

- [ ] 通过契约测试验证 stdout、stderr、退出码、部分失败、未知模式版本和重复导入。
- [ ] 校验无写入，清单无法授信、执行、删除或切换已验证默认版本。
- [ ] 满足公共验收要求，在下方记录证据与限制。

## Comments
