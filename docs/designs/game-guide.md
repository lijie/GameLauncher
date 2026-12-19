# 游戏攻略功能（Game Guide）

* **Author:** lijie
* **Date:** 2026-12-19

## Overview

为 GameLauncher 的每个「游戏条目」新增轻量的游戏攻略辅助功能，帮助玩家在游玩长流程或多分支游戏时避免被剧透、防止错过不可挽回的关键事件（如 *Tactics Ogre* 无血开城、特定角色说得等），并在中断游玩后快速找回进度、查看完成度与跨设备同步。

整体方案严格守住「辅助功能、不喧宾夺主」的复杂度边界：
* **内容与展示分离**：外部 AI Agent 通过提供的提示词收集并整理无剧透的结构化 JSON 攻略，再通过 `game-launcher guide` CLI 校验并直接导入；GameLauncher 自身在 `desktop/` 中以 **`nsh` 独立副窗口**（复用 `desktop/nsh.json` 既有的 39 个 Material Design 3 浅色主题 Token）渲染攻略，零本地 HTTP Server、零额外前端构建链、零关闭 Launcher 丢失进度问题。
* **结构与进度模型**：流程类游戏采用严格 DAG（`Node → Event`，支持分支与合流，并可附带可选通用技巧区），提供 Event 级勾选、Node 三态与**单节点一键完成**；格斗等非流程类游戏采用自由参考/技巧区且不做进度追踪。
* **同步与媒体边界**：每款游戏只维护一份最新攻略；攻略正文与游玩进度拆分为两条独立不可变修订文件流接入现有 Google Drive 桌面同步；图片与视频仅存外部 URL/链接并附参考来源兜底，不同步媒体文件。

## Analysis

### Reviewer Status

| Reviewer | Status |
| --- | --- |
| `egm-design` | completed |
| `egm-codebase-details` | completed |
| `egm-zoom-out` | completed |
| `egm-comprehension` | completed |
| `egm-implementation-readiness` | completed |
| `egm-structural` | completed |
| `egm-inventive-catalyst` | completed |

### 1. 采用 `nsh` 独立副窗口消除了本地 HTTP / 安全 / 生命周期整类风险

* **架构收益**：放弃本地 HTTP 服务 + 外部浏览器后，彻底消除了纯同步 Rust 仓库引入 HTTP Server/异步框架、随机端口冲突、`updates.ts` 15 秒空闲自动更新重启导致旧标签页失联、本机 `127.0.0.1` CSRF / DNS Rebinding、Stored XSS / CSP 以及「关闭 Launcher 导致浏览器写入丢失」全部问题。
* **代码库可行性核查**：
  * `desktop/src/reference-window.tsx`（`ReferenceScene`）已验证 `nsh` `<Window>` 多窗口机制；攻略窗口采用普通可缩放窗口（`level="normal"`、`restoreBounds`，不透明、非置顶覆盖层）。
  * `desktop/nsh.json:10-49` 已提供完整 Material 3 浅色主题色板（`#F2F4FB`、`#4153A3`、`#F8F9FF`、`#1A1C24`、`#E0E2EC` 等），可直接复用保证视觉一致。
  * `desktop/src/library-form.tsx:335-339` 已验证 `nsh` `<Image>` 原生支持外部 `https://` URL 与 `onError` 回调，加载失败可降级为带文字说明与「在浏览器打开原图/来源」按钮的卡片。
  * 外部视频与参考链接通过 `desktop-native`（推荐 `Win32_UI_Shell` 的 `ShellExecuteW("open", ...)`，比 `rundll32` 处理参数更稳妥）调用默认浏览器打开，零 `<iframe>` 内嵌。
  * 窗口内自带轻量关键词筛选框（`<Input>`），弥补原生桌面窗口无浏览器 `Ctrl+F` 的短板，同时支持按进度状态/仅看不可逆易漏项过滤及一键「定位到当前进度」。
  * 整个攻略阅读器 UI 可通过 `nsh test desktop` 直接进行无头自动化测试。

### 2. 跨设备同步与存储边界（复用现有同步纪律）

* **正文与进度物理拆流**：按 `entry_revisions.entry_id`（32 位小写 hex，经 `Library::shared_entry_id` 获取，禁止用本机自增 `games.id`）将「攻略正文」与「游玩进度」拆分为两条独立同步流，分别写入 Drive 同步目录（`GameLauncher/` 下独立版本化子目录）。
* **不可变修订文件防 Drive 冲突副本**：沿用 `src/library/sync.rs` 的 `<entry_id>.<rev>.<change_id>.json` + `tempfile` + `sync_all()` + `persist_noclobber` 机制，规避 Google Drive 桌面端原地覆写同名文件产生 `xxx (1).json` 冲突副本和 Windows 共享锁问题；读取时按 `(rev, change_id)` 确定性执行静默 LWW（进度可选字段级时间戳合并），无需任何人工「待裁决」冲突 UI。
* **文件存正文、SQLite 存摘要**：攻略正文与完整进度存放于 `<data_dir>/guides/<shared_entry_id>/`，不塞进 `library.sqlite3`（避免拖慢 `game-launcher-updater` 更新前快照）；SQLite（`user_version = 19 -> 20`）仅存轻量摘要（`guide_kind`、`total_nodes`、`completed_nodes`、`updated_at_ms`），直接接入 `GameOverview` 与 `DetailPanel`，并依靠 `LibraryPage::checkLibraryActivity()` 现有的 2 秒轮询在 CLI 导入或副窗口勾选后自动刷新完成度。
* **条目生命周期对齐**：`src/drive.rs` 的 `sync_drive` 作为唯一同步总控；`Library::associate_entries`（双机同名游戏合并）须同步处理源条目攻略与进度的迁移（目标无攻略则迁移，双端均有则按较新修订保留）；归档游戏时保留攻略与进度不删除。

### 3. 严格 DAG、统一 Schema 与简化后的状态机

* **统一顶层 Schema（避免两套平行解析与渲染）**：顶层信封包含 `schema_version`、`guide_kind`（`"walkthrough"` | `"reference"`）、`meta`、`references[]`（页首/页尾兜底参考来源）；`walkthrough` 模式包含严格 DAG（`nodes[]`、`edges[]`）及可选的 `reference_sections[]`（不计入完成度的通用机制/养成提示）；`reference` 模式仅含 `reference_sections[]`，在 Launcher 中显示「参考攻略」而不显示 `0%` 进度条。
* **严格 DAG 与去 2D 画布**：
  * 导入校验强制无环（Kahn/DFS 检环）、禁自环/重边/悬空引用、校验全攻略全局唯一语义 slug ID（如 `ch1_granshelt_visit_1`，禁止纯递增序号）。Prompt 明确要求回溯同一地点必须按流程阶段拆分为独立节点。
  * 视图层不做重型 2D 图布图画布，采用**拓扑排序后的纵向 MD3 卡片流 + 章节/分支分组 + 前置/后续节点跳转芯片 + 置顶「易遗漏总览」入口**。
* **单节点一键完成 + 清晰状态机**：
  * 砍掉跨节点「一键完成当前及所有图祖先」，从根源消除多分支合流点误标未游玩互斥路线的问题，仅保留**「一键完成当前节点」**与独立的「重置全部进度（多周目重玩）」。
  * Node 三态（`未开始`/`已开始`/`已完成`）默认由节点内 Event 勾选态派生（0 勾=`未开始`，部分=`已开始`，全勾=`已完成`），同时允许手动覆盖 Node 状态或将不可逆/可选 Event 标为「已错过/跳过」，避免玩家错过某个不可逆项后节点永久卡死；增量修补向已完成 Node 新增 Event 时不自动降级该 Node（仅提示有新增未勾项）。
* **防剧透与不可逆预警（TRIZ 消解）**：不可逆 Event 拆为默认可见的无剧透 `action_hint` 与默认折叠的 `spoiler_reason`，可选 `deadline_node_id` 在截止节点前给出醒目提醒。

### 4. 提示词 + CLI 校验/导入闭环（v1 不侵入金手指「代跑」）

* **零重构接入**：v1 不修改现有与金手指强耦合的 `src/agent_run/headless.rs`、`src/agent.rs` 和 `CheatsPage`，改为提供：
  1. **两组提示词模板**（初次攻略生成 + 游玩中途纠错更新），纳入 `src/prompts.rs` 随 Launcher 一键复制并随便携版 ZIP 一并发布；
  2. **三项确定性 CLI 命令**：
     * `game-launcher guide validate --file <path> [--json]`：严格校验 JSON、Schema 版本、DAG 无环、全局唯一 slug ID、URL 协议白名单（仅 `https://`/`http://`）与文件体量上限（如 `<= 2 MiB`），返回结构化定位错误供外部 Agent 自检修复；
     * `game-launcher guide export --game <id/name> --out <path>`：导出当前 `guide.json`（**不含玩家进度**）供外部 Agent 在中途纠错时按原 ID 最小化修改；
     * `game-launcher guide import --game <id/name> --file <path> [--allow-progress-loss] [--reset-progress]`：先执行完整校验，导入时自动按匹配 ID 保留进度、清理已移除 ID，并输出 ID 变更与进度影响摘要；**安全默认**：若检测到本次导入会丢弃已完成的进度（如大重构导致 ID 大面积变化），默认拒绝覆盖并打印受影响计数，必须显式传入 `--allow-progress-loss` 或 `--reset-progress` 才允许覆盖。同时在 Launcher 详情页保留手动选择 JSON 文件导入入口。
* **Token 经济性约束**：Prompt 引导大型 RPG 控制在章节/里程碑级粒度（建议 15–80 个节点），严禁写入 HTML/样式/Base64 图片，外链参考作为详尽查表兜底。

### 5. 可观测性与排障（代码库关键约束）

* **绕开 nsh 全局日志限制**：`desktop/ext/desktop-native/src/logs.rs` 显示 nsh 宿主占用全局 `log::set_logger`，核心 crate 的 `log::info!`/`warn!` 在桌面发布版会静默丢失。所有攻略同步、导入与校验操作必须返回结构化结果/告警（如 `GuideSync { published, received, skipped_corrupt, warnings }`），在 `desktop-native` 边界经 `crate::logs` 写入 `desktop.log`；CLI 路径则正常输出到 stdout/stderr 与核心日志。

### 6. TRIZ 核心矛盾与消解汇总

| 核心矛盾 | 消解模式 | 落地方案 | 次生权衡 | 理想最终结果（IFR） |
| --- | --- | --- | --- | --- |
| 静默同步极简性 vs 正文更新与多端进度互覆 | **Segmentation（分割）** + **Self-Service（自服务）** | 攻略正文与游玩进度拆为两条不可变修订流（`persist_noclobber`）；读取时确定性合并 | 每游戏多 1 条轻量同步记录；双端离线改同一项仍受时钟/修订序限制 | 无 Drive 冲突副本、正文与进度永不互覆、零冲突裁决 UI |
| AI 自由整理 vs 严格 Schema/DAG 与稳定 ID | **Extraction（抽取）** + **Self-Service（自服务）** | 外部 Agent 直接调用 `guide validate` 自检修复，再调 `guide import`（默认防误清进度）；纠错前用 `guide export` 取无进度原件 | 需维护精简 Schema 与校验器；纯网页聊天 AI 退化为手动复制 + GUI 导入 | 外部 AI 一气呵成生成、校验、导入，Launcher 零编辑器代码 |
| 无剧透原则 vs 不可逆易漏事件预警 | **Segmentation（分割）** + **Preliminary Action（预先作用）** | 不可逆 Event 拆为默认可见 `action_hint` 与默认折叠 `spoiler_reason`，可选 `deadline_node_id` 提前预警 | Event Schema 增加 2–3 个可选字段；去剧透效果仍依赖上游 LLM 遵守度 | 全程无剧透指引，却不会无预警跨过不可逆截止点 |
| 表达有向图分支合流 vs 极简渲染与可读性 | **Segmentation（分割）** + **Inversion（反向）** | 逻辑层严格 DAG，视觉层用 `nsh` MD3 纵向卡片流 + 跳转芯片 + 搜索过滤，默认折叠已完成并置顶当前进度 | 高度网状开放世界不呈空间地图 | 零图渲染库依赖、零浏览器进程割裂，打开即定位当前进度 |

## Goals vs. Non-Goals

* **In-Scope Goals:**
  * 每个游戏条目维护「唯一一份最新攻略」，支持查看、导入、更新、删除与独立重置进度（多周目）。
  * 在 `desktop/` 新增 **`nsh` 独立攻略副窗口**（MD3 浅色风格，复用 `desktop/nsh.json` 色板），支持关键词筛选、易遗漏总览、一键定位当前进度、Event 勾选、Node 三态、单节点一键完成、破图降级卡片与默认浏览器打开外链视频/参考来源。
  * 提供两组提示词（初次生成 + 中途纠错）及确定性 CLI 命令（`guide validate` / `guide export` / `guide import`），支持外部 AI Agent 一次性完成检索、校验与导入，同时在 Launcher 保留复制提示词与手动导入入口。
  * 统一顶层 Schema 覆盖流程类（严格 DAG，统计完成度 `已完成 Node / 总 Node`）与非流程类（参考/技巧区，不显示进度条或 `0%`）。
  * 攻略正文与进度拆分同步至现有 Google Drive 同步目录（不可变修订文件 + 静默 LWW），支持条目合并迁移与归档保留。

* **Out-of-Scope Non-Goals:**
  * 不搭建本地 HTTP Server、不依赖外部浏览器渲染攻略、不生成独立可离线保存进度的单文件 HTML。
  * 不在 v1 改造或接入金手指专属的 `agent_run`「代跑」管线，不内置 LLM。
  * 不支持跨节点「一键完成当前及所有图祖先」批量操作，不做 2D 节点连线图画布与可视化攻略编辑器。
  * 不下载、缓存、同步图片或视频文件，不做防盗链代理，不内嵌第三方视频 `<iframe>`。
  * 不实现多份攻略共存、攻略历史版本管理、30 天回收站、人工冲突裁决（「待裁决」）UI 或游戏内置顶覆盖层。

## Alternatives Weighed

* **让外部 AI 直接生成单文件 HTML（含 MD3 UI 与本地存储脚本）**：*Rejected by author* — 重复生成 UI/JS 耗 token 且易漂移、无法统一升级协议与样式、存在本地脚本安全风险，且无脱离 Launcher 独立保存进度的需求。
* **Launcher 内嵌本地 HTTP Server + 系统默认浏览器渲染**：*Rejected by author (after Goldfish review)* — 仓库当前为纯同步 Rust 无 HTTP 依赖，会引入 CSRF/XSS/CSP 安全面、随机端口与 `updates.ts` 自动更新重启冲突、以及关闭 Launcher 写丢失问题；`nsh` 独立副窗口已具备 M3 浅色 Token 与原生 `https://` `<Image>` 能力，复杂度大幅降低。
* **跨节点「一键完成当前 Node 及所有图祖先」**：*Rejected by author (after Goldfish review)* — 在多分支合流游戏（如 *Tactics Ogre*）中朴素祖先遍历会误标未游玩的互斥分支，增加确认弹窗与撤销状态机复杂度；简化为仅保留单节点一键完成。
* **v1 直接泛化现有 `agent_run` 并接入金手指同款「代跑」UI**：*Rejected by author (after Goldfish review)* — 现有 `agent_run/headless.rs`、`agent.rs` 和 `AgentSettings` 与金手指强耦合；v1 先做提示词 + `guide validate/export/import` CLI，外部 AI Agent 即可一次跑通生成与导入，后续按需再接 UI 代跑。
* **下载并内嵌图片 / 处理防盗链 / 视频内嵌 `<iframe>`**：*Rejected by author & Goldfish review* — 显著增大同步体积、维护成本高且内嵌播放器兼容性差；图片仅外链并优雅降级，视频与参考来源统一用外部链接由默认浏览器打开。
* **多攻略 / 历史版本 / 回收站 / 「待裁决」冲突 UI / 单周目互斥分支权重算法**：*Rejected by author* — 超出辅助功能定位；每游戏保持一份最新攻略，全 Node 完成即 100%，正文与进度拆分走不可变修订静默 LWW。
* **2D 有向图可视化画布（Dagre/ELK/Cytoscape）**：*Rejected during Goldfish review (technical rationale)* — 在长流程 RPG 上连线混乱且引入重型前端依赖；拓扑序纵向卡片流 + 分支/前置跳转芯片足以表达流程。

## Key Decisions & Staging for Next Steps

所有核心架构决策均已收敛，可直接移交 `/egm-draft` 编写正式设计文档（并同步更新 `GLOSSARY.md`）：
1. **展示层**：`desktop/` 新增 `nsh` 独立副窗口（普通可缩放窗口，复用 M3 浅色色板、`<Image>` 原生外链 + `onError` 降级、关键词筛选与一键定位当前进度）。
2. **生成与导入闭环**：v1 提供初次生成与中途纠错两组提示词 + CLI `game-launcher guide validate / export / import`（默认拒绝静默丢弃已完成进度，支持 `--allow-progress-loss` / `--reset-progress`）+ GUI 手动导入入口。
3. **数据与状态机**：统一顶层 Schema（`walkthrough` 严格 DAG + 可选 `reference_sections`，`reference` 无进度）；Event 级进度默认派生 Node 三态，支持手动覆盖/不可逆项「已错过」与**单节点一键完成**；全 Node 完成 = 100%。
4. **存储与同步**：`<data_dir>/guides/<shared_entry_id>/` 文件存储 + SQLite（`user_version = 20`）轻量摘要；正文与进度拆分为两条不可变修订流接入 `sync_drive`，同步处理 `associate_entries` 合并与 `desktop-native` `crate::logs` 日志记录。
