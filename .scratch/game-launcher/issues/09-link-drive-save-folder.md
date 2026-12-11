# 09: 选择云端存档目录

**What to build:** 通过 GUI 或 CLI 为游戏选择 Drive 桌面端提供的云端存档目录。每台电脑使用自己的本机路径。

**Blocked by:** [08 · 手动配置本机存档位置](08-configure-local-save-location.md)

**Status:** resolved

- [x] 可以从 Windows 文件系统选择一个已存在的云端存档目录。
- [x] 同一款游戏可在两台电脑上映射到同一个云端目录，保留各自的本机安装和存档位置。
- [x] 重启后仍可读取配置，游戏改名时仍使用已选路径。
- [x] 启动器通过 Drive 桌面端提供的文件夹读写存档，由 Drive 桌面端处理授权及传输。

[项目规格](../spec.md)

## Answer

根据 [ADR 0004](../../../docs/adr/0004-use-desktop-sync-folder-for-saves.md)，改为在「云端存档」窗口选择文件夹，或用 `saves configure` 保存路径。此前按 Drive ID 关联的条目可以重新选择对应文件夹。升级保留现有游戏条目、游玩记录和本机存档位置。
