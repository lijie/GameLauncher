# 10: 在游戏退出后保存完整存档版本

**What to build:** 游戏结束后，后台进程将本机存档保存为同步目录中的一份 ZIP。GUI 和 CLI 也可以在游戏关闭时手动生成新版本。

**Blocked by:** [03 · 启动游戏并记录游玩会话](03-launch-and-record-play-sessions.md)、[09 · 选择云端存档目录](09-link-drive-save-folder.md)

**Status:** resolved

- [x] 游戏运行期间，手动生成版本会提示先结束游玩会话。
- [x] 完整版本保留目录结构，按来源设备及生成时间列出，旧版本继续独立保存。
- [x] 按最终名称发布前已写完 ZIP。同步目录不可用时，保留本机存档并支持重试。

[项目规格](../spec.md)

## Answer

复用游玩会话后台进程在游戏退出后生成版本。GUI 的「立即保存版本」与 CLI 的 `saves snapshot` 可手动保存和重试。
