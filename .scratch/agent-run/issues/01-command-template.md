# 01 本机命令模板与 Agent 探测

Status: resolved
Type: implementation
Blocked by: -

[需求规格](../spec.md) · 决策 3、9

## 范围

在 core 里新增本机设置 `data_dir()/agent.json`，只存一个命令模板字符串；缺失或损坏时退回随附的示例模板（标注「示例，未验证」）。提供把模板拆成可执行文件与参数的解析，不走 shell，`{prompt}` 替换为运行目录内 `prompt.md` 的绝对路径；不含占位符时标记为 stdin 投喂。

提供「检测常见安装位置」：扫描 PATH、`%APPDATA%\npm`、`%LOCALAPPDATA%\Programs` 等处的已知 Agent 可执行文件，**只返回建议**，由玩家点击填入；不自动选择、不自动运行。

## 验收

- [x] `agent.json` 缺失、为空、含未知字段、非字符串命令时，均退回示例模板且不报错到界面。
- [x] 模板按 Windows 命令行规则拆分；含引号的路径正确；`&`、`|`、`>` 不被解释。
- [x] `{prompt}` 只替换一次并指向运行目录内的文件；无占位符时报告 `viaStdin: true`。
- [x] 探测只读文件系统，不执行任何进程；没有任何发现时正常返回空列表。
- [x] 新增单元测试覆盖以上各条；`GLOSSARY.md` 增加「代跑」「命令模板」「运行目录」三条。

## Answer

新增 `src/agent_run.rs`（`pub mod agent_run`）：

- `load_template(data_dir) -> CommandTemplate { command, example }`：读 `agent.json`（`deny_unknown_fields`）；缺失、为空、未知字段、非字符串、JSON 损坏或空白命令都退回 `EXAMPLE_COMMAND`（`example: true`），只写 `log::warn`。`save_command(data_dir, command)` 原子写入，供 05 的「保存」调用。
- `invocation(command, run_dir) -> Invocation { program, args, viaStdin, promptPath }`：按 2008 年后 MSVC C 运行库规则拆分（程序名无转义；参数里的反斜杠与引号规则、引号内 `""` 为字面引号），不经 shell。只替换参数中**第一个** `{prompt}`（拆分后替换，路径保持为一个参数且不再扫描），其后的 `{prompt}` 原样保留；无占位符时 `viaStdin: true`。`promptPath` 是运行目录内 `prompt.md` 的绝对路径。
- `detect() / detect_in(&Locations) -> Vec<Suggestion { agent, path, command }>`：只读文件系统，依次查 PATH（跳过相对路径）、`%APPDATA%\npm`、`%LOCALAPPDATA%\Programs\*`（含 `bin`）、`%USERPROFILE%\.local\bin`，每处先 `.exe` 后 `.cmd`，大小写不敏感去重；已知 `codex`、`claude`。建议同样视为未验证。
- `GLOSSARY.md` 增加「代跑」「命令模板」「运行目录」。
- 已知注意事项：`.cmd` 建议会经 `cmd.exe` 运行，已在 02 的 Comments 中记录。
