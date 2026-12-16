# 04 `cheats run` 子命令

Status: ready-for-agent
Type: implementation
Blocked by: 01, 02, 03

[需求规格](../spec.md) · 决策 6

## 范围

`game-launcher cheats run --template find-game-cheats --game ID [--command "…"] [--timeout 分钟] [--json]`：建运行目录、填提示词、拉起 Agent、等结束、定位产物并校验，输出与其他 `cheats` 子命令同形状的一份报告。非 JSON 模式打印一行摘要与日志尾部。

`--command` 覆盖本机设置里的模板，便于脚本与测试。取消由 Ctrl+C 触发，等同 Job Object 杀掉整棵树。

## 验收

- [ ] 成功、超时、取消、无产物、多产物、Agent 不存在、manifest 非法各自得到稳定状态与退出码。
- [ ] 报告字段与规格「报告」一节一致；`--json` 时 stdout 只有一个 JSON 对象。
- [ ] `--command` 不写入 `agent.json`。
- [ ] 只有 `find-game-cheats` 可代跑；其他模板报 `unsupported_template`。
- [ ] 运行不改变库：`cheats list` 与数据库文件在运行前后一致。
- [ ] 用假 Agent 的集成测试覆盖上述路径，参照 `tests/cheats_cli.rs` 的写法。
