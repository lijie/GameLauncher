# 09: 启用 Google Drive 并关联云端存档目录

**What to build:** 可在 GUI 或 CLI 中启用某款游戏的 Google Drive 同步，创建可见的云端存档目录，或者在第二台电脑关联已有目录。

**Blocked by:** [08 · 手动配置本机存档位置](08-configure-local-save-location.md)

**Status:** ready-for-agent

- [ ] 启动器直接调用 Google Drive API，申请 `drive.file` 权限。两台电脑在首轮用同一个 Google 账号完成授权。
- [ ] 为游戏启用同步后，可在 Drive 专用目录下看到以游戏名显示的子目录。离线启用时先保存配置，联网后可完成绑定。
- [ ] 两台电脑上的本机存档位置不同，第二台仍可明确选中并关联已有的云端存档目录。
- [ ] 绑定以 Drive 文件夹 ID 持久化。游戏改名、Drive 文件夹改名或出现同名目录时，已绑定的条目仍指向原来选定的目录。

[项目规格](../spec.md)
