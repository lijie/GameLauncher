# 01 本机命令模板与 Agent 探测

Status: ready-for-agent
Type: implementation
Blocked by: -

[需求规格](../spec.md) · 决策 3、9

## 范围

在 core 里新增本机设置 `data_dir()/agent.json`，只存一个命令模板字符串；缺失或损坏时退回随附的示例模板（标注「示例，未验证」）。提供把模板拆成可执行文件与参数的解析，不走 shell，`{prompt}` 替换为运行目录内 `prompt.md` 的绝对路径；不含占位符时标记为 stdin 投喂。

提供「检测常见安装位置」：扫描 PATH、`%APPDATA%\npm`、`%LOCALAPPDATA%\Programs` 等处的已知 Agent 可执行文件，**只返回建议**，由玩家点击填入；不自动选择、不自动运行。

## 验收

- [ ] `agent.json` 缺失、为空、含未知字段、非字符串命令时，均退回示例模板且不报错到界面。
- [ ] 模板按 Windows 命令行规则拆分；含引号的路径正确；`&`、`|`、`>` 不被解释。
- [ ] `{prompt}` 只替换一次并指向运行目录内的文件；无占位符时报告 `viaStdin: true`。
- [ ] 探测只读文件系统，不执行任何进程；没有任何发现时正常返回空列表。
- [ ] 新增单元测试覆盖以上各条；`GLOSSARY.md` 增加「代跑」「命令模板」「运行目录」三条。
