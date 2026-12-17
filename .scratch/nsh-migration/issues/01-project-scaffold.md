# 01 工程骨架与 nsh 更新脚本

Status: resolved
Type: implementation
Blocked by: -

[需求规格](../spec.md) · 决策 5、6

## 范围

- `nsh init desktop-nsh --template mixed --name "游戏启动器"` 生成骨架；身份对齐根 Cargo（`com.game-launcher.prototype`、`0.4.0`）。
- nshm crate 改名 `desktop-native`（`ext/desktop-native/`），path 依赖根 `game-launcher`。
- 新增 `scripts/update_nsh.ps1`：记录旧 `nsh -V` → `nsh upgrade stable` → 对齐 nsh 依赖版本并 `cargo update` → `nsh check desktop-nsh`，失败提示 `NSH_VERSION=<旧版本>` 回退。
- 验证 `nsh test desktop-nsh` 通过。

## 验收

- [x] `desktop-nsh/nsh.json` 的 name/id/version 与规格一致，依赖指向 `ext/desktop-native`。
- [x] `ext/desktop-native` 可 `cargo check`（依赖 `game-launcher` path crate）。
- [x] `nsh check desktop-nsh`、`nsh test desktop-nsh` 通过。
- [x] `scripts/update_nsh.ps1` 存在且步骤符合规格契约。

## Answer

- `desktop-nsh/`：`nsh init --template mixed --name "游戏启动器"` 生成；`nsh.json` 设为 `com.game-launcher.prototype` / `0.4.0`，依赖 `ext/desktop-native`。
- `ext/desktop-native/`：nshm crate，依赖 `nsh-core`/`nsh-base` 0.10.0 与根 `game-launcher`（path）。
- `scripts/update_nsh.ps1`：`nsh upgrade stable` → 在 `desktop-nsh` 内 `nsh update` 对齐依赖 → `nsh check` + `nsh test`（`-SkipTest` 可跳过）；失败打印 `NSH_VERSION=<旧版本>` 回退命令。
- 验证：`nsh test desktop-nsh` 1 passed；`nsh check desktop-nsh` 通过。
