# 本地游戏批量导入

把[扫描提示词](prompts/import-local-games.md)交给具备本地文件和联网能力的 Agent，例如：

> 按这份提示词扫描 D:\Games 和 E:\SteamLibrary\steamapps\common。CLI 使用 G:\p\GameLauncher\target\debug\game-launcher.exe。只补缺失字段，集中确认推测的存档位置，预检后交付清单。

也可以自己生成清单。以下使用仓库根目录的 Debug 版本，命令适用于 PowerShell 7。

```powershell
$cli = ".\target\debug\game-launcher.exe"
& $cli list --json
& $cli list --archived --json
& $cli import --file .\games.jsonl --dry-run --json
& $cli import --file .\games.jsonl
# 标准输入，当前目录作为封面基准目录
Get-Content -Encoding utf8 .\games.jsonl | & $cli import --dry-run
# 预览允许覆盖已有信息时的变化，确认后去掉 --dry-run
& $cli import --file .\games.jsonl --overwrite --dry-run
```

## 清单

使用 UTF-8 JSONL，每行一条，空白行忽略。下例第二行的共享 ID 必须换成实际查询值。

```jsonl
{"name":"Example Game","exe":"D:\\Games\\Example\\Game.exe","cover":"covers/example.png","args":["-windowed"]}
{"name":"Another Game","exe":"E:\\Games\\Another\\play.exe","shared_id":"0123456789abcdef0123456789abcdef","cwd":"E:\\Games\\Another","save_dir":"D:\\Saves\\Another"}
```

- name 为非空名称，exe 为已存在的 .exe 文件绝对路径。仅校验文件类型与扩展名，不执行程序。
- 可选 args 是字符串数组，作为整体合并。cwd 和 save_dir 是本机绝对目录路径。尚不存在的存档位置给出警告，不自动创建。
- 可选 cover 为 JPEG/PNG 文件绝对路径，或相对清单所在目录的路径。无效图片会产生警告，保留原图。成功后图像字节已入库。
- 可选 shared_id 来自 list --json，不能填本机数字 id。该查询返回当前游戏条目，另加 --archived 查询归档。沿用 list 的同步行为。没有本机安装的条目 exe 为 null。
- 未知字段报错。默认补空，--overwrite 才会替换已有数据。缺失、null、空路径和空参数数组不清除旧值。共享名称和封面可同步，路径和参数仅作用于本机。

## 判定和结果

先校验共享 ID，再核对本机启动路径（忽略大小写）。同一路径重复导入按字段合并。归档、路径歧义、ID 与路径冲突、只有同名证据均跳过。确认尚未安装的跨设备条目后填写 shared_id。已安装游戏换路径请用 edit，确需保留独立安装请用 add。没有匹配项则新增。

预检需要足够临时磁盘空间容纳 SQLite 副本。同一批按输入顺序模拟，正式导入时每行独立提交。两次执行间游戏库或文件发生变化会影响结果。正式导入涉及共享数据变更时，批末尝试同步一次。

--json 的 stdout 包含 dry_run、total、counts、warnings 和 rows。逐行查看 line（从 1 开始）、name、status、changes（变更字段名）、warnings 和 reason。状态为 added、linked、updated、unchanged、skipped 或 failed。警告和跳过不导致非零退出码。任一行失败时仍输出报告并以非零码退出，已提交的行保留。输入读取或数据库打开失败等整体错误请检查 stderr。
