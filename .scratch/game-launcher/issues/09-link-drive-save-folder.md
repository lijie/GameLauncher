# 09: 启用 Google Drive 并关联云端存档目录

**What to build:** 可在 GUI 或 CLI 中启用某款游戏的 Google Drive 同步，创建可见的云端存档目录，或者在第二台电脑关联已有目录。

**Blocked by:** [08 · 手动配置本机存档位置](08-configure-local-save-location.md)

**Status:** resolved

- [x] 启动器直接调用 Google Drive API，申请 `drive.file` 权限。
- [ ] 两台电脑在首轮用同一个 Google 账号完成授权。
- [x] 为游戏启用同步后，可在 Drive 专用目录下看到以游戏名显示的子目录。离线启用时先保存配置，联网后可完成绑定。
- [x] 两台电脑上的本机存档位置不同，第二台仍可明确选中并关联已有的云端存档目录。
- [x] 绑定以 Drive 文件夹 ID 持久化。游戏改名、Drive 文件夹改名或出现同名目录时，已绑定的条目仍指向原来选定的目录。

[项目规格](../spec.md)

## Answer

桌面端的「云端存档」和 CLI 的 `drive` 命令共用 Google Drive 关联操作。可离线启用，联网登录后创建目录，或按 ID 选择并关联已有目录。已关联的游戏保留文件夹 ID；本机存档位置仍由每台电脑各自配置。

已在 Windows 桌面端验证离线启用、失败后保留配置，以及重启后继续读取。自动化测试使用真实 SQLite 和模拟 Drive API，覆盖两份独立游戏库、改名、同名目录、显式选择、专用目录移动或移至垃圾箱，以及创建请求已生效但响应丢失后的重试。真实 Google 授权和两台实体电脑的联调待用同一个 Google 账号验证。OAuth 配置步骤见 [README](../../../README.md#google-drive-云端存档目录)。
