# 游戏攻略功能（Game Guide）

* **Author**: lijie
* **Status**: Proposed
* **Date**: 2026-12-19

---

## Overview

本设计为 GameLauncher 的每个「游戏条目」引入游戏攻略辅助功能。外部 AI Agent 根据项目提供的提示词收集并整理无剧透的结构化攻略数据，再经由确定性 CLI 校验并导入 GameLauncher；玩家在桌面端基于 `nsh`（项目原生桌面 UI 运行时，详见 [desktop/README.md](../../desktop/README.md)）的独立副窗口中查阅攻略、标记进度与追踪不可逆项，并通过现有 Google Drive 桌面同步目录在多台设备间同步最新攻略与进度。

该功能定位为辅助能力，工程边界限定为不修改既有存档、游玩记录与金手指主链路，也不引入 HTTP Server、异步 runtime 或额外前端构建链。

## The Problem

玩家在游玩长流程 RPG、策略战棋（如 *Tactics Ogre*）或多分支游戏时，查阅外部网页或视频攻略存在四类痛点：

1. **剧透风险高**：网页攻略常将剧情转折与操作步骤混排，查找下一步指引时容易提前看到剧透。
2. **不可逆项极易遗漏**：关键事件（如无血开城前置条件、特定角色说得时机）分散在长段落中，错过后无法挽回。
3. **跨周断点难以续接**：隔数周重玩长流程游戏时，难以确认上次停在哪个阶段、哪些前置事件已完成，也无法在启动器中查看推进进度，或在更换电脑时同步进度记录。
4. **不同类型游戏形态差异大**：格斗、肉鸽等非流程型游戏不存在线性或分支阶段进度，需要独立于进度模型的技巧/参考资料结构。

## Goals

* **无剧透、防遗漏的结构化查阅**：提供初次生成与游玩中途纠错两组提示词，引导外部 AI 剔除纯剧透内容、将流程攻略组织为严格有向无环图（`Node → Event`），突出不可逆项及其无剧透操作指引，并在攻略中保留参考来源链接作为兜底。
* **确定性的外部 AI 校验与导入闭环**：提供 CLI 命令（校验、导出不含进度的当前攻略、导入），使外部 AI Agent 可在单次委托任务内自主完成校验、修正与导入；增量修补自动保留已匹配 ID 的玩家进度，默认阻止会丢弃已完成进度的覆盖。同时在桌面端保留复制提示词与手动导入 JSON 文件入口。
* **进度记录与断点续读**：流程攻略支持 Event 三态（`未完成` / `已完成` / `已错过`）、由 Event 推导的 Node 三态（`未开始` / `已开始` / `已完成`）、单节点一键完成、多周目进度重置、关键词筛选、不可逆项过滤与一键定位当前进度；Launcher 游戏详情展示攻略进度（`已完成 Node / 总 Node`，全部完成为 100%）。
* **兼容非流程型游戏**：统一数据信封同时支持流程型（带可选通用技巧区）与纯参考型（如格斗游戏技巧表，无节点图，不展示进度条或 `0%`）。
* **跨设备双流同步与外链降级**：每款游戏仅维护一份最新攻略，攻略正文流与游玩进度流拆分为两条独立不可变修订流接入现有 Google Drive 桌面同步目录，免人工冲突裁决 UI 且两流之间互不覆盖（同流并发按修订号 LWW 覆盖）；图片与视频仅使用外部 URL/链接，破图降级为带说明的跳转卡片，视频由系统默认浏览器打开。
* **与现有桌面栈一致的主题、可测试性与日志**：复用 `desktop/` 的 `nsh` 独立副窗口机制与 Material Design 3 语义色板（默认浅色，跟随应用外观设置），支持 `cargo test`、`desktop-native` 独立工作区测试与 `nsh test desktop` 自动化验证，并通过 `desktop-native` 将日志写入 `desktop.log`。

## Non-Goals

* **不由 AI 生成 HTML/JS，不搭建本地 HTTP Server**：不依赖外部浏览器渲染攻略，不提供脱离 GameLauncher 独立携带进度的单文件 HTML。
* **v1 不接入金手指「代跑」管线、不内置 LLM**：「代跑」指启动器直接拉起本机外部 Agent 命令行执行并收取产物的能力；v1 不改造当前硬编码绑定 `find-game-cheats` 与 `CheatsPage` 的执行器与设置页，也不在启动器内集成大模型调用。
* **不做跨节点图祖先批量完成与 2D 图谱画布**：不支持「一键完成当前节点及所有前置节点」（避免多分支合流点误标未游玩互斥路线），不引入 2D 节点连线布局引擎或可视化攻略编辑器。
* **不下载、缓存、同步媒体文件**：不抓取图片或视频本体，不做防盗链代理，不内嵌第三方视频 `<iframe>`。
* **不做多攻略与版本治理**：每游戏仅保留一份最新攻略，不实现多份攻略共存、历史版本回退、自动 `.bak` 备份、30 天回收站、人工「待裁决」冲突解决 UI 或游戏内置顶覆盖层。

## Open Questions

无。

## Critical User Journeys (CUJs)

### CUJ 1: 外部 AI 校验并导入流程攻略，玩家查阅与推进进度

* **Given**: 玩家已在 GameLauncher 添加一款流程类游戏（如 *Tactics Ogre*），本机已安装可调用 `game-launcher` CLI 的外部 AI Agent。
* **When**: 玩家从攻略窗口复制「生成攻略」提示词交给外部 AI Agent；Agent 联网收集无剧透攻略、输出结构化 JSON，调用 `game-launcher guide validate` 通过校验，并执行 `game-launcher guide import` 导入该游戏条目；随后玩家在 Launcher 详情页点击「查看攻略」。
* **Then**: Launcher 在下一次 2 秒轮询周期后自动刷新显示该游戏已关联攻略及 `0%`（`0/N` 节点）进度；点击后弹出独立的 `nsh` 副窗口，左侧展示拓扑序节点大纲，右侧展示当前选中节点、前置/后续跳转标签（Chip）与事件列表；玩家勾选任意 Event 或点击「完成当前节点」后，节点三态落盘并即时刷新主窗口详情页进度。

### CUJ 2: 跨周断点续读与不可逆项提醒

* **Given**: 玩家三周前推进到第 2 章并完成了部分 Event，某即将到达的节点前存在不可逆项（如特定角色说得）。
* **When**: 玩家重新打开该游戏的攻略副窗口，点击「定位到当前进度」或切换为「仅不可逆项」过滤，并在需要了解后果时展开折叠的剧透说明。
* **Then**: 副窗口自动选中拓扑序中最后一个 `已开始` 节点（若无则选中首个 `未开始` 节点）并展示其详情；不可逆项默认仅展示无剧透操作指引，并在事件所属节点与对应截止节点顶部展示不可逆预警卡片；展开后才显示后果与收益说明。

### CUJ 3: 游玩中途纠错更新攻略并保护既有进度

* **Given**: 玩家已推进至第 3 章并累计完成了 18 个节点，发现某 Boss 触发条件或不可逆项描述有误。
* **When**: 玩家从攻略窗口复制「修正攻略」提示词并附上问题描述交给外部 AI Agent；Agent 先调用 `game-launcher guide export` 导出不含进度的当前攻略，在保留原有 ID 的前提下增改节点/事件，通过 `guide validate` 后执行 `guide import`。
* **Then**: 若本次修补保留了全部已完成节点与事件的 ID，CLI 直接完成更新并输出变更摘要（保留/新增/修改计数），既有进度完整保留；若 Agent 意外重构了结构导致已完成进度将被丢弃，CLI 默认以非零退出码拒绝覆盖，列出受影响计数与具体 ID 列表（并提示可先 `guide export` 备份），除非用户确认后显式传入允许丢弃或重置参数。

### CUJ 4: 非流程型游戏参考攻略与外部媒体降级

* **Given**: 玩家为一款格斗游戏导入了参考型（`reference`）攻略，其中包含外部图床图片与视频攻略链接，且某外链图片因防盗链返回 403。
* **When**: 玩家在 Launcher 查看该游戏详情并打开攻略副窗口，浏览图文技巧并点击视频或参考来源链接。
* **Then**: Launcher 详情页显示「参考攻略」入口，不显示进度条或 `0%`；副窗口左侧展示分类目录、右侧渲染技巧卡片且隐藏所有进度控件；无法加载的外链图片自动降级为带文字说明与「在浏览器打开原图/来源」按钮的卡片；点击视频或参考来源链接时，由系统默认浏览器打开原站页面。

### CUJ 5: 跨设备 Google Drive 同步（正文更新与进度推进互不覆盖）

* **Given**: 玩家在电脑 A 与电脑 B 均已配置同一 Google Drive 同步目录，两台设备已关联同一游戏条目。
* **When**: 电脑 A 导入了纠错后的新版攻略正文，同时电脑 B 离线推进了 3 个节点的进度，随后两台设备先后完成同步。
* **Then**: 攻略正文与游玩进度走两条独立不可变修订同步流，电脑 A 的新版正文与电脑 B 的最新进度均被保留并同步到双端，避免产生 Google Drive 同名覆写冲突副本，且新版正文与最新进度之间不相互覆盖。

## Technical Plan (Architecture)

### 1. 系统分层与数据流

方案复用 GameLauncher 现有三层结构，不引入 HTTP Server、异步 runtime 或额外前端构建链：

```text
  ┌────────────────────────┐     copy / export      ┌──────────────────────────┐
  │ 外部 AI Agent          │ ◄────────────────────  │ prompts.rs / docs/prompts│
  │ (搜索、去剧透、整理)   │                        │ (生成 & 修正两组提示词)  │
  └───────────┬────────────┘                        └──────────────────────────┘
              │ game-launcher guide validate / import
              ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ game-launcher core (src/guide.rs, src/library/guide_sync.rs)               │
  │  • Schema / 严格 DAG / 全局唯一语义 ID / 元素数量上限 / URL 安全校验       │
  │  • 进度对账与防误清护栏（--allow-progress-loss / --reset-progress）        │
  │  • SQLite 单一事实源：guide_summaries（摘要）+ guide_payloads（正文/进度） │
  │  • 纯 SQL 事务内完成 associate_entries 条目合并迁移                        │
  └───────────────────┬────────────────────────────────────┬───────────────────┘
                      │ 不可变修订文件 (persist_noclobber) │ nshm (serde_json)
                      ▼                                    ▼ (crate::logs)
  ┌────────────────────────────────────────┐   ┌───────────────────────────────┐
  │ Google Drive 桌面同步目录              │   │ desktop/ nsh 独立副窗口       │
  │  GameLauncher/                         │   │  • GuideScene (<Window>)      │
  │   ├─ game-launcher-guides-v1/          │   │  • 复用 M3 语义色板 (nsh.json)│
  │   └─ game-launcher-guide-progress-v1/  │   │  • 左大纲 + 右主阅读区        │
  └────────────────────────────────────────┘   │  • 原生 <Image> + 降级卡片    │
                                               │  • 外链视频/参考 → 默认浏览器 │
                                               └───────────────────────────────┘
```

架构核心边界：
* 跨设备与同步主键统一使用 `entry_revisions.entry_id`（32 位小写 hex，经 `Library::shared_entry_id(game)` 读取或按需分配），不以本机自增 `games.id` 作为跨设备键。
* 攻略摘要表（`guide_summaries`）与正文/进度负载表（`guide_payloads`）同处于 `library.sqlite3`（单一事务源），但物理分表隔离：列表浏览仅查询摘要表，不读取或解析攻略正文 JSON。
* 桌面端同进程副窗口修改进度后通过回调即时刷新主窗口摘要；跨进程 CLI 导入依赖 `LibraryPage` 既有 2 秒轮询在下一次周期自动刷新。

### 2. 统一数据结构（JSON Schema v1）

流程型与参考型共用同一顶层信封（反序列化启用 `#[serde(deny_unknown_fields)]`）：

```json
{
  "schema_version": 1,
  "guide_kind": "walkthrough",
  "meta": {
    "title": "Tactics Ogre: Reborn 无剧透流程攻略",
    "game_version": "1.0.x",
    "language": "zh-CN",
    "spoiler_policy": "no_story_spoilers",
    "summary": "简要说明覆盖范围与粒度。"
  },
  "references": [
    { "title": "站点名称 / 用途说明", "url": "https://example.com/guide" }
  ],
  "walkthrough": {
    "nodes": [
      {
        "id": "ch1_granshelt_visit_1",
        "chapter": "第 1 章",
        "branch": "主线",
        "title": "格兰谢尔特城（初访）",
        "summary": "完成初始对话并领取前置线索。",
        "events": [
          {
            "id": "evt_talk_blue_npc",
            "title": "与酒馆蓝衣 NPC 对话",
            "missable": true,
            "deadline_node_id": "ch1_castle_gate",
            "action_hint": "离开城镇前进入酒馆，选择第 2 个选项。",
            "spoiler_reason": "默认折叠：决定后续可否招募某角色。",
            "images": [
              {
                "url": "https://example.com/map.png",
                "caption": "酒馆位置示意",
                "source_page_url": "https://example.com/guide#tavern"
              }
            ],
            "videos": [
              {
                "title": "Boss 战演示",
                "url": "https://example.com/video",
                "timestamp": "03:20"
              }
            ]
          }
        ]
      }
    ],
    "edges": [
      { "from": "ch1_granshelt_visit_1", "to": "ch1_earth_shrine", "label": "主线推进" }
    ]
  },
  "reference_sections": [
    {
      "id": "sec_combat_basics",
      "title": "通用机制与技巧",
      "items": [
        {
          "title": "基础连招 / 职业要点",
          "body": "纯文本要点说明。",
          "images": [],
          "videos": []
        }
      ]
    }
  ]
}
```

必填与可选边界：
* **顶层**：`schema_version`（必填，须为 `1`）、`guide_kind`（必填，`"walkthrough"` 或 `"reference"`）、`meta`（必填）、`references`（必填，非空数组）。`guide_kind == "walkthrough"` 时 `walkthrough` 必填（`nodes` 非空，`edges` 默认 `[]`），`reference_sections` 可选（默认 `[]`，不计入完成度）；`guide_kind == "reference"` 时 `walkthrough` 必须省略或为 `null`，`reference_sections` 必填且非空。
* **对象必填/可选**：
  * `meta`：`title` 必填非空白；`game_version`、`language`、`spoiler_policy`、`summary` 可选（默认空串）。
  * `references[]`：`title`、`url` 均必填非空白。
  * `nodes[]`：`id`、`title` 必填非空白；`chapter`、`branch`、`summary` 可选（默认空串）；`events` 可选（默认 `[]`）。
  * `edges[]`：`from`、`to` 必填；`label` 可选（默认空串）。
  * `events[]`：`id`、`title` 必填非空白；`missable` 可选（默认 `false`）；`deadline_node_id` 仅在 `missable == true` 时允许填写；`action_hint` 在 `missable == true` 时必填非空白（其他情况可选）；`spoiler_reason` 可选；`images`、`videos` 可选（默认 `[]`）。
  * `images[]`：`url`、`caption` 必填非空白；`source_page_url` 可选。
  * `videos[]`：`title`、`url` 必填非空白；`timestamp` 可选。
  * `reference_sections[]`：`id`、`title` 必填非空白，`items` 必填非空；`items[]` 中 `title`、`body` 必填非空白，`images`/`videos` 可选（默认 `[]`）。
* **纯文本渲染**：所有正文与提示字段均由原生 `<Text>` 按纯文本渲染，不解析任何 HTML 标签，校验器不对正文做易误杀 `<Enter>` 或 `HP < 50%` 的 HTML 字符过滤。

### 3. 确定性校验规则（`guide validate`）

所有 CLI 导入与桌面端手动导入共用同一确定性校验管线（不新增 `regex` 或 `url` crate 依赖，全部用纯 Rust 标准库字节/字符串检查实现）：

1. **格式与体积/元素上限**：严格 UTF-8 JSON 解析，禁止未知字段；单文件硬上限 `2 MiB`（`2,097,152` 字节）；元素硬上限：`nodes <= 500`、`events <= 5,000`、`edges <= 2,000`、`images <= 500`、`videos <= 500`。
2. **命名空间内全局唯一语义 ID**：`node.id`、`event.id` 与 `section.id` 须满足 ASCII 规则（长度 `2..=64`，首字节为 `a-z` 或 `0-9`，其余字节为 `a-z`、`0-9`、`_` 或 `-`），且 `node.id`、`event.id`、`section.id` 分别在整份攻略内全局唯一（保证 Event 跨 Node 移动时不冲突）。
3. **严格 DAG（有向无环图）**：
   * 禁止自环（`from == to`）、重边与悬空引用（`from`、`to`、`deadline_node_id` 必须指向存在的 `node.id`）。
   * 运行 Kahn 拓扑排序检测有向环；发现环路时返回涉及的节点 ID 列表；允许多起点与独立支线连通分量，导出与大纲顺序采用确定性拓扑序（同层按原始数组顺序保序）。
   * `deadline_node_id` 仅在 `missable == true` 时允许，且禁止指向所属 Node 的严格 DAG 祖先（不强制要求为严格后代，以兼容平行支线指向主线门控截止点）。
4. **静态 URL 安全白名单**（离线确定性，不发起 DNS 解析）：
   * `references[].url`、`images[].source_page_url`、`videos[].url` 仅允许 `http://` 或 `https://`，要求非空 host 且不含空白、控制字符或 `user:pass@` 凭据段；
   * `images[].url` 仅允许 `https://`，并静态拒绝字面量 `localhost`、回环/私有/链路本地 IPv4/IPv6 字面量与 `user:pass@` 凭据段，拒绝 `data:`、`file:`、`javascript:`。
5. **结构化报错**：`--json` 输出包含 `{ ok, errors: [{ path, code, message }], summary: { guide_kind, nodes, events, missables, sections } }`，使用稳定错误码集合（如 `file_too_large`、`invalid_json`、`unsupported_schema_version`、`invalid_id`、`duplicate_id`、`empty_required_field`、`dangling_reference`、`self_loop`、`duplicate_edge`、`cycle_detected`、`invalid_deadline`、`invalid_url`、`limit_exceeded`）。

### 4. 进度状态机与完成度口径

#### 4.1 持久化数据结构（扁平化 `progress_json`）

```json
{
  "schema_version": 1,
  "nodes": {
    "ch0_cutscene_only": "completed"
  },
  "events": {
    "evt_talk_blue_npc": "missed",
    "evt_kill_tutorial_boss": "completed"
  }
}
```

* `events` 提升为顶层扁平映射（`pending` 默认省略不落盘，仅记录 `completed` 与 `missed`）。依托 `event.id` 全攻略全局唯一性，纠错更新将 Event 移动到相邻 Node 或拆分节点时，进度自动保留。
* `nodes` 映射**仅**用于存储不含任何 Event 的 0-Event 节点的三态（`not_started` / `in_progress` / `completed`）；含 Event 的节点状态完全由其下 Event 集合实时推导，不维护手动覆盖标记，彻底消除双真相矛盾。

#### 4.2 状态转移真理表

| 用户动作 | 持久化变化 | 推导后的 Node 三态 |
| --- | --- | --- |
| 将某 Event 设为 `pending` / `completed` / `missed` | 更新顶层 `events[event_id]`（设为 `pending` 时删除该键） | 节点内全部 Event 为 `pending` → `not_started`；节点内无 `pending`（均为 `completed` 或 `missed`）→ `completed`；其余 → `in_progress` |
| 点击「完成当前节点」 | 含 Event 节点：将节点内仍为 `pending` 的 Event 批量置为 `completed`（保留已标为 `missed` 的不可逆项，避免误标为已完成）；0-Event 节点：置 `nodes[node_id] = "completed"` | `completed` |
| 切换 0-Event 节点三态按钮 | 更新 `nodes[node_id]` 为所选三态（`not_started` 时删除该键） | 所选状态 |
| 点击「重置全部进度」 | 清空 `nodes` 与 `events`，递增 `reset_epoch` | 全部回到 `not_started` |
| 增量导入向原已完成节点新增 Event | 新增 Event 默认为 `pending` | 节点自然回到 `in_progress`（诚实反映存在新增未处理事件） |

#### 4.3 完成度口径

* 仅针对 `guide_kind == "walkthrough"`：`completed_nodes` 为推导状态为 `completed` 的 Node 数，`total_nodes = walkthrough.nodes.len()`，`percent = floor(completed_nodes * 100 / total_nodes)`（全部 Node 完成即 100%；多分支单周目未走完互斥分支时不到 100% 按此口径属于预期行为）。
* Launcher 详情页展示文案为「攻略进度 X/Y 节点（Z%）」，与游戏内置统计区分。
* 含 `missed` 项的已完成节点在卡片标题旁展示「含 N 项已错过」次级徽标。

### 5. 存储与跨设备同步（SQLite 单一事实源 + 双流不可变修订 LWW）

#### 5.1 本地存储（单一 SQLite 事务源）

* 攻略摘要表（`guide_summaries`）与攻略负载表（`guide_payloads`，存 `guide_json` 与 `progress_json`）均保存在 `library.sqlite3`（从 `user_version = 19` 增量迁移至 `20`），不改动既有 `games`、`installations`、`play_sessions` 表，也不维护额外的 `guide_pending` 脏表。
* 所有攻略写入、进度更新、重置、删除与条目合并均在单次 SQLite `TransactionBehavior::Immediate` 事务内执行 read-modify-write：
  * 消除文件与 SQLite 之间的跨介质崩溃脑裂；
  * 消除并发 CLI 导入与已打开副窗口之间的写覆盖（若目标 `node_id` / `event_id` 已被外部导入移除，返回 `StaleGuide` 触发副窗口静默重载）。
* `guide_summaries.deleted = 1` 为删除标记（墓碑），仅用于把「删除攻略」动作同步到其他设备，防止离线设备的旧修订文件导致已删攻略重新出现；无回收站。

#### 5.2 Google Drive 双流不可变修订同步

在 `<drive>/GameLauncher/` 下新增两个独立版本化目录，沿用现有 `Revision { number, change_id }` 文件名（`{entry_id}.{rev}.{change_id}.json`）与 `tempfile` + `sync_all()` + `persist_noclobber` 发布机制，避免 Google Drive 桌面端原地覆写同名文件产生 `xxx (1).json` 冲突副本：

* **`game-launcher-guides-v1/`**（攻略正文流）：线格式使用显式信封，避免与 `Guide` 的 `deny_unknown_fields` 冲突：
  * 有效攻略：`{ "schema_version": 1, "deleted": false, "guide": { ... } }`
  * 删除标记：`{ "schema_version": 1, "deleted": true }`
* **`game-launcher-guide-progress-v1/`**（游玩进度流）：线格式为 `{ "schema_version": 1, "reset_epoch": N, "progress": { ... } }`（仅在 `progress_rev >= 1` 时发布）。

决胜与防复活协议：
* **是否需要发布**：不依赖脏表，直接效仿游戏库同步，检查当前本地修订文件名在目标 Drive 目录中是否已存在（`try_exists()`），不存在即发布；因此「先导入攻略、后配置或更换 Drive 目录」也能自动补推。
* **扫描优化与损坏逃生**：扫描目录时仅按文件名解析 `(entry_id, rev, change_id)`，记录见过的最大修订号 `max_seen_rev`（包含无法解析的损坏文件），按降序读取首个合法 JSON 文件（损坏/下载未完成则记告警跳过并回退次高修订）。下次本地发布新修订时从 `max(local_rev, max_seen_rev) + 1` 起跳，自动越过永久损坏的高修订文件。
* **确定性 LWW**：正文流按 `(rev, change_id)` 比较；进度流按 `(reset_epoch, rev, change_id)` 比较。`reset_epoch` 仅在显式重置进度、`delete_guide` 后重导、`--reset-progress` 导入、合并覆写目标旧墓碑或 `guide_kind` 变更时递增 1，使新纪元的空进度确定性覆盖旧纪元的离线进度，且无需叠加多套逻辑时钟。
* **跨流读时投影（不跨流写盘）**：两流严格隔离，正文更新只推进 `guides-v1`，进度更新只推进 `guide-progress-v1`，两流之间不相互覆盖。当同步拉取到任一流新修订时，**不修改另一流的数据或修订号**，仅在内存中基于当前 `(guide_json, progress_json)` 做读时投影重算 `guide_summaries` 的 `total_nodes` 与 `completed_nodes`（忽略不存在的孤儿 ID；`reference` 或 `deleted == 1` 时摘要不计进度）。
* **边界处理**：收到未知 `entry_id` 时跳过留待后续同步；收到属于 `entry_links.source_id` 的修订时解析至对应 canonical `target`；若进度先于正文到达，暂存 `progress_json` 与修订号，待正文到达后投影摘要。
* **v1 零 GC**：与 `src/library/sync.rs` 保持一致，v1 不主动删除 Drive 上的历史修订文件。

#### 5.3 同步触发时机

* 桌面端不存在后台定时调用 `sync_drive` 的守护任务。
* 副窗口修改进度后立即提交本地 SQLite；前端对同步调用做 2–3 秒去抖并在关闭副窗口时主动触发一次同步推送（期间通过 `setActivity("guide-sync", true/false)` 通知自动更新模块延后空闲重启）；启动同步与手动点击「刷新」作为兜底重试路径。

#### 5.4 条目合并与归档语义

* 在 `Library::associate_entries(source, target, choice)` 的既有 SQLite 事务内同步处理攻略迁移（注：`choice` 参数仅用于选择两台设备均有本机安装时保留哪一份本地安装路径与启动配置，与攻略归属独立）：
  * 若 `target` 无攻略或处于 `deleted = 1` 且 `source` 有未删攻略：将 `source` 的正文与进度迁移至 `target`，若覆盖了 `target` 的旧删除标记，按 `max(target.guide_rev, source.guide_rev) + 1` 推进 `guide_rev` 并递增 `reset_epoch` 推进 `progress_rev`，随后删除 `source` 的攻略行；
  * 若双方均有未删攻略：保留 `target` 现有攻略与进度，删除 `source` 的本地攻略行（不向云端 `source` 发布删除标记，避免误删尚未合并的其他设备数据）。
* 游戏归档（`archived = true`）不删除攻略与进度。

### 6. CLI 命令、防误清护栏与提示词契约

#### 6.1 CLI 子命令与防误清护栏

CLI 子命令挂入 `guide` 命名空间，与仓库现有子命令（`show` / `edit` / `launch` / `stats` 等）保持一致，统一接收本机游戏条目 ID（`id: i64`，排除已合并的 `entry_links.source_id`，允许已归档条目）：

* `game-launcher guide validate --file <path> [--json]`：执行完整确定性校验，不修改数据库。
* `game-launcher guide export --game <id> --out <path>`：导出指定游戏当前 `guide_json`（不包含进度数据），供外部 Agent 在纠错时基于原 ID 最小化修改。
* `game-launcher guide import --game <id> --file <path> [--allow-progress-loss | --reset-progress] [--dry-run] [--json]`：
  * `--allow-progress-loss` 与 `--reset-progress` 互斥；
  * 先执行校验，再在事务中与旧攻略/旧进度对账，计算 `matched_nodes`、`added_nodes`、`removed_completed_nodes`、`removed_completed_events`、`removed_completed_node_ids`、`removed_completed_event_ids` 与 `kind_changed`；
  * **防误清护栏**：若存在 `removed_completed_nodes > 0 || removed_completed_events > 0 || kind_changed` 且未传入 `--allow-progress-loss` 或 `--reset-progress`，以非零退出码拒绝覆盖，输出受影响计数、具体受影响 ID 列表，并提示「如需保留原攻略，请先运行 `game-launcher guide export --game <id> --out <path>`」；
  * `--dry-run` 仅输出对账报告不落库；
  * 桌面端手动导入 JSON 复用同一核心逻辑：命中护栏时弹窗展示受影响计数，由用户确认后再决定按 `AllowProgressLoss` 或 `ResetProgress` 提交。

#### 6.2 提示词模板契约

新增两份 Markdown 提示词模板，随二进制嵌入并随便携版发布包分发：

* **初次生成模板（`create-game-guide.md`）**：包含 `{{gameNameZh}}`、`{{gameName}}`、`{{gameVersion}}`、`{{gameId}}`、`{{cliCommand}}` 占位符；说明去剧透规则、`walkthrough` vs `reference` 判断准则、按流程阶段拆 Node（建议 15–80 个节点，回溯同一地点须拆分为按阶段命名的独立节点，禁止使用纯递增序号或随机 UUID）、不可逆项拆分 `action_hint`/`spoiler_reason`、仅外链图片/视频与必填参考链接，并指导 Agent 依次执行 `guide validate` 与 `guide import`。
* **中途纠错模板（`update-game-guide.md`）**：增加 `{{userFeedback}}` 占位符（桌面端复制时默认填充为 `未提供`，由玩家粘贴后附带具体问题描述）；指导 Agent 先调用 `guide export` 读取当前攻略，仅做最小化增改并保留未改动节点与事件的既有 ID，再执行 `guide validate` 与 `guide import`（提示仅在用户明确确认结构重构时才传入 `--allow-progress-loss` 或 `--reset-progress`）。
* 占位符填充口径：`{{gameId}}` 填充本机 `games.id`（与 `--game <id>` 一致），`{{gameVersion}}` 填充 `未提供`，`{{cliCommand}}` 填充桌面端解析的 `game-launcher.exe` 路径（未定位时回退 `"game-launcher"`），`{{gameNameZh}}`/`{{gameName}}` 复用现有 CJK 标题分流逻辑。

### 7. `nsh` 独立攻略副窗口与桌面端入口

#### 7.1 主窗口入口（低侵入收口）

* 不新增顶层导航页签，不修改 `AppTopBar`。
* 避免向已有 11 项的 `DetailPanel` 更多操作菜单继续堆叠 5 项攻略操作：`DetailPanel` 仅展示攻略状态摘要（「攻略进度 X/Y 节点（Z%）」或「参考攻略」，无攻略时显示「未添加攻略」）与单一入口按钮「查看攻略 / 添加攻略」。
* 点击入口即打开或聚焦独立攻略副窗口；无攻略时副窗口展示空态引导页（内置「复制生成攻略提示词」与「导入攻略 JSON」），有攻略时将「复制修正攻略提示词」「更新/导入攻略」「重置进度」「删除攻略」统一收口在副窗口顶部菜单内。

#### 7.2 独立副窗口（主从布局与主题跟随）

* 副窗口与既有浮层速查窗 `<ReferenceScene />`（金手指置顶速查窗口）并列挂载，但采用普通可缩放窗口属性，显式受控打开/关闭并在已打开时聚焦，避免启动即弹出。
* 主题复用 `desktop/nsh.json` 的 Material Design 3 语义色板（默认浅色，跟随应用全局浅色/深色主题设置）。
* **主从二栏布局**（替代全量 80 节点卡片流，天然实现单节点图片懒加载并规避长列表滚动同步难题）：
  * **顶部工具栏**：游戏标题、完成度条（仅 `walkthrough`）、关键词筛选输入框、状态过滤器（`全部` / `未完成` / `仅不可逆项`）、一键「定位到当前进度」（选中拓扑序最后一个 `in_progress` 节点，若无则选中首个 `not_started` 节点）、攻略操作菜单（复制提示词 / 导入 / 重置 / 删除）。
  * **左侧大纲栏**：`walkthrough` 模式展示按章节/分支分组的拓扑序节点清单（带三态图标与未处理不可逆项角标），点击切换右侧当前节点；`reference` 模式复用同一栏位展示 `reference_sections` 目录；底部附单一参考来源区（避免页眉/页脚重复入口）。
  * **右侧主阅读区**：
    * `walkthrough` 模式：当前 Node 标题 + 「完成当前节点」按钮（0-Event 节点附加三态切换） → 置顶不可逆预警卡（展示本节点未处理不可逆项，以及任意 `deadline_node_id` 指向本节点且仍为 `pending` 的跨节点截止提醒） → 前置/后续跳转标签（Chip，点击直接切换选中节点） → Event 列表（每项提供 `未完成`/`已完成`/`已错过` 三态切换、默认折叠的 `spoiler_reason`、原生 `<Image>` 外链预览与 `onError` 降级跳转卡、外链视频卡片）。
    * `reference` 模式：当前分类技巧卡片与外链媒体降级卡，隐藏所有进度控件。
* **状态内聚与联动**：主应用根组件仅持有当前打开的游戏 ID signal 与进度变更回调；窗口内部筛选、选中节点与加载态全部内聚在副窗口组件内。切换其他游戏直接重载视图，删除当前攻略切回空态，外链点击经 `desktop-native` 二次 URL 解析校验后调用系统默认浏览器打开。

### 8. 可观测性与日志边界

在桌面宿主进程中，全局 `log::set_logger` 由 `nsh` 运行时占用，核心 crate 内的 `log::*` 在发布版不会写入 `desktop.log`。因此核心攻略模块与同步模块不直接依赖全局日志宏，而是返回结构化结果（如 `GuideSync` 聚合计数、`skipped_corrupt` 与 `warnings` 列表，以及 `GuideImportReport`）；由 `desktop-native` 边界统一通过 `crate::logs::{info, warn, error}` 写入 `desktop.log`（target 使用 `"guide"` 与 `"guide_sync"`），仅记录元数据、修订号与计数，不写入攻略正文或完整本机路径。

## Alternatives Considered

### Alternative A: 由外部 AI 直接生成可独立运行的单文件 HTML（含 MD3 UI、图谱交互与本地存储脚本）

* **Pros**: 理论上可脱离 GameLauncher 双击直接浏览；外部 AI 可自由定制排版。
* **Cons**: 每次生成攻略都要重复输出整套 UI/CSS/JS，token 消耗高且交互风格易漂移；样式或同步协议调整后无法升级历史攻略；不可信外部脚本运行在与本地写接口同源的上下文存在安全风险；Launcher 难以稳定解析节点数与完成度。
* **Reason for Rejection**: 范围与可维护性权衡 — 本功能无脱离 GameLauncher 独立携带进度的需求，将数据与渲染解耦可显著降低生成成本并支持统一升级。

### Alternative B: Launcher 内嵌本地 HTTP Server + 系统默认浏览器打开渲染页

* **Pros**: 可直接使用浏览器原生 `Ctrl+F` 与完整 Web 排版能力。
* **Cons**: 仓库为纯同步 Rust，生产依赖中无 HTTP Server 或异步 runtime；引入本地写接口需额外处理 `127.0.0.1` CSRF、DNS Rebinding、Stored XSS/CSP、端口冲突与 `updates.ts` 空闲自动更新重启导致的旧标签页失联；Launcher 关闭后浏览器后续勾选会丢失。
* **Reason for Rejection**: 复杂度与安全权衡 — 仓库现有代码已具备 `nsh` 多窗口机制（`desktop/src/reference-window.tsx`）、39 个 Material Design 3 语义 Token（`desktop/nsh.json`）与原生 `<Image>` + `onError` 组件（`desktop/src/library-form.tsx:335-339`，外链防盗链降级将在实现阶段补充端到端验证），采用 `nsh` 独立副窗口可避免引入 HTTP Server 与关联安全/生命周期问题。

### Alternative C: 支持跨节点「一键完成当前 Node 及所有图祖先」批量操作

* **Pros**: 忘记中途勾选时可在后续章节一键补完上游节点。
* **Cons**: 在多分支汇合游戏中，朴素图反向遍历会沿汇合点全部入边将未游玩的互斥路线一并标为已完成；若要防误标，必须引入分支预览弹窗与撤销状态机，大幅抬高辅助功能复杂度。
* **Reason for Rejection**: 范围与复杂度权衡 — 仅保留「完成当前节点」与独立的「重置全部进度」，避免多分支误标污染记录。

### Alternative D: v1 直接泛化现有 `agent_run` 并接入金手指同款「代跑」UI

* **Pros**: 玩家可在桌面端直接点击按钮拉起本机 Agent 执行。
* **Cons**: 现有 `src/agent_run/headless.rs`、`src/agent.rs`（硬编码 `RUNNABLE = "find-game-cheats"`）与 `AgentSettings`（挂载在 `CheatsPage`）均绑定于金手指领域；v1 同步重构会牵连现有金手指主链路。
* **Reason for Rejection**: 分期交付权衡 — v1 提供提示词模板与 `guide validate / export / import` CLI，外部 AI Agent 已可在单次委托中自主完成生成与导入；GUI 代跑留作后续扩展。

### Alternative E: Event 二态 + 手动覆盖 Node 状态

* **Pros**: 交互少一个事件状态值。
* **Cons**: 玩家错过不可逆项但需推进主线时无法区分「未做」「已达成」和「已错过」，同时手动覆盖 Node 状态会与 Event 勾选形成双真相矛盾。
* **Reason for Rejection**: 状态一致性权衡 — 采用 Event 三态（`pending` / `completed` / `missed`）并由 Event 集合唯一推导非空 Node 三态，兼顾事实准确与状态机简洁。

### Alternative F: 游玩进度按单个 Node/Event 时间戳做字段级合并

* **Pros**: 两台设备离线分别勾选不同章节时可同时保留两端新增勾选。
* **Cons**: 需在每条状态上维护时间戳与删除墓碑，并受跨设备系统时钟偏差影响。
* **Reason for Rejection**: 同步复杂度权衡 — 正文流与进度流已物理隔离，进度流采用整份 `progress_json` 按 `(reset_epoch, rev, change_id)` 确定性 LWW 覆盖，减少同步状态复杂度。

### Alternative G: 下载并内嵌图片 / 处理防盗链 / 视频内嵌 `<iframe>` 播放器

* **Pros**: 外链图床失效时仍可离线看图；视频理论上可页内播放。
* **Cons**: 下载打包图片会增大 Google Drive 同步体积并引入防盗链、压缩与孤儿资源清理负担；`<iframe>` 在桌面环境与视频平台间兼容率低。
* **Reason for Rejection**: 存储与兼容权衡 — 图片仅存 `https://` 外链并配 `onError` 降级卡片，视频与参考来源统一由系统默认浏览器打开。

### Alternative H: 2D 有向图可视化画布（自动布图 / 缩放连线）

* **Pros**: 在 5–10 个少量节点时可直观展示分叉与合流拓扑。
* **Cons**: `nsh` 无现成 2D 图布图引擎，且在 30–80+ 节点长流程 RPG 中连线拥挤、阅读效率低于主从大纲视图。
* **Reason for Rejection**: 技术复杂度权衡 — 逻辑层保留严格 DAG 校验，视图层采用左侧拓扑大纲 + 右侧当前节点与前置/后续跳转标签（Chip），不引入额外图渲染依赖。

### Alternative I: 多攻略共存 / 历史版本回退 / 回收站 / 「待裁决」冲突 UI

* **Pros**: 可收藏多份来源并在双端并发冲突时人工裁决。
* **Cons**: 会把攻略膨胀为与金手指同等规模的第二套资源与合并状态机（参考 `src/library/cheat_sync.rs`）。
* **Reason for Rejection**: 定位与复杂度权衡 — 每款游戏维护唯一最新攻略，删除仅用轻量删除标记同步，双端同流修订采用静默 LWW。

### Alternative J: 将攻略正文与进度外置为 `<data_dir>/guides/` 独立 JSON 文件

* **Pros**: 可将攻略文本隔离在 `library.sqlite3` 之外，减少主库文件体积。
* **Cons**: `src/library.rs` 中 `Library(Connection)` 不持有 `data_dir` 且 `Library::associate_entries` 是纯 SQLite 事务；文件与 SQLite 双写存在崩溃脑裂、破坏事务原子性及透传 `data_dir` 的工程成本；同时 `library.sqlite3` 早已存储 `games.cover` 与单对象上限 256 MiB 的 `cheat_objects` BLOB，且列表查询不读取正文列。
* **Reason for Rejection**: 事务一致性与架构契合权衡 — 改将 `guide_json` 与 `progress_json` 存入 SQLite 独立表 `guide_payloads`，零双写脑裂且 `associate_entries` 保持纯 SQL 原子事务。

## Non-Functional Requirements

* **Security & Privacy**:
  * 全部攻略字段由 `<Text>` 按纯文本渲染，不解析或透传原始 HTML；所有外链 URL 强制校验协议白名单，图片外链限定 `https://` 并静态拒绝 `localhost`/私网 IP 字面量与凭据段。
  * `desktop-native` 打开外部链接前使用 `url::Url::parse` 二次校验 scheme、拒绝控制字符与凭据段并限制长度，再交由 `ShellExecuteW` 打开。
  * `desktop.log` 仅记录 `entry_id`、修订号、聚合计数与告警，不写入攻略正文或完整用户本地路径。
* **Performance & Storage Footprint**:
  * 单份攻略 JSON 硬上限 `2 MiB`（`2,097,152` 字节）且限定静态元素上限（`nodes <= 500`、`events <= 5,000`、`edges <= 2,000`、`images <= 500`、`videos <= 500`）。
  * 游戏库列表与详情页直接查询 SQLite `guide_summaries` 索引表，浏览时不读取或解析 `guide_payloads` 中的 JSON 正文；主从布局下副窗口仅挂载当前选中节点的 `<Image>`，避免一次加载全攻略图片。
  * 副窗口勾选进度经 2–3 秒去抖后再推送 Drive，避免连续勾选在同步目录产生大量冗余修订文件。
* **Rollout & Rollback / Compatibility**:
  * SQLite 迁移为增量 `PRAGMA user_version = 19 -> 20`，仅新增 `guide_summaries` 与 `guide_payloads` 两张新表，不修改任何既有表结构（注：本机数据库升级到 v20 后不承诺直接降级回退给要求 `user_version <= 19` 的旧版客户端读写）。
  * Google Drive 新增两个独立版本化子目录（`game-launcher-guides-v1/` 与 `game-launcher-guide-progress-v1/`），不影响旧版客户端对既有同步目录的读写。
  * 既有 6 个金手指提示词模板与 `prompts::Fields` 行为保持不变。

## Risks & Limits

| 风险 / 边界 | 影响说明 | 缓解措施 / 接受边界 |
| --- | --- | --- |
| **同流离线并发 LWW 覆盖** | 两台设备在断网状态下各自推进同一款游戏的进度后先后同步，按 `(reset_epoch, rev, change_id)` 决胜，较低修订方的整份进度会被静默覆盖。 | 攻略正文与进度已拆为两条独立流，修补正文不会覆盖进度；同流并发覆盖属于为免人工冲突 UI 而显式接受的残余风险。 |
| **Drive 不可变修订文件累积（v1 无 GC）** | 每次推送都会在 Drive 目录生成新修订文件，2 MiB 大攻略多次纠错或数十次游玩推送会持续占用云盘空间。 | 同步扫描仅按文件名筛选并只读最高有效修订体（不下载历史文件），记录 `max_seen_rev` 自动越过损坏文件；旧修订压缩留作 `Future Improvements`。 |
| **外链图片防盗链、失效与客户端直连边界** | 外部图床可能返回 403/404，且 `nsh` `<Image>` 直接向外部 `https://` 域名发起请求（可能暴露客户端公网 IP，且静态校验无法阻止 DNS Rebinding）。 | 图片仅放行 `https://` 并静态拒绝 `localhost`/私网 IP 字面量，请求不携带本地凭据（与用户用浏览器打开攻略同信任边界）；加载失败降级为带说明和跳转按钮的卡片，并保留参考来源兜底。 |
| **外部 Agent 间接 Prompt Injection** | 攻略源自不可信公网网页，恶意文本可能诱导外部 Agent 篡改内容或尝试传入破坏性参数。 | `guide import` 默认启用防误清护栏拒绝丢弃已完成进度；CLI 统一要求精确 `games.id`；提示词明确要求仅在用户人工确认后才允许使用 `--allow-progress-loss` 或 `--reset-progress`。 |
| **大型 RPG 攻略超出模型单轮输出上限** | 极长流程 RPG 若拆得过细易导致外部 AI 截断 JSON 或遗漏后期内容。 | 提示词明确建议 15–80 个里程碑级节点、禁止流水账，并以必填 `references` 链接兜底。 |
| **跨进程 CLI 导入的 UI 刷新延迟** | 外部 Agent 通过 CLI 导入攻略后，主窗口依赖现有 2 秒轮询感知变化，而非实时推送。 | 同进程副窗口修改通过回调即时刷新；跨进程 CLI 导入在下一次 2 秒轮询周期后自动刷新，满足实际使用预期。 |

## Additional Resources

* 需求原始笔记：[game-guide.md](../todo/game-guide.md)
* 领域术语表：[GLOSSARY.md](../../GLOSSARY.md)
* 桌面端架构说明：[desktop/README.md](../../desktop/README.md)
* 本地库与同步 ADR：[0002-store-library-data-locally.md](../adr/0002-store-library-data-locally.md)、[0004-use-desktop-sync-folder-for-saves.md](../adr/0004-use-desktop-sync-folder-for-saves.md)

## Future Improvements

* **接入 GUI「代跑」管线**：后续若需在 Launcher 内一键拉起本机 Agent 生成/修正攻略，可将 `src/agent_run/headless.rs`、`src/agent.rs` 与 `AgentSettings` 泛化为多任务类型并在 `SettingsPage` 暴露配置。
* **Google Drive 历史修订压缩（GC）**：当单条目修订文件超过阈值时，在确认最高有效修订已同步并保留安全缓冲窗口后清理陈旧修订文件。
* **字段级进度合并**：若未来双设备离线同时推进不同章节的场景增多，可将进度流升至 `game-launcher-guide-progress-v2/` 支持按事件时间戳合并。

---

## Detailed Implementation Plan

实施按 3 个独立可编译、可测试的增量阶段推进，每阶段完成后须通过该阶段检查点再进入下一阶段。

### Phase 1: 领域术语、提示词模板与核心 Schema / 校验 / 状态机

#### 1. `GLOSSARY.md` (Modify)
* **Type / Scope**: 领域术语文档
* **Proposed Changes**: 新增「攻略」小节，定义统一术语：`攻略`、`攻略节点`、`攻略事件`、`不可逆项`、`攻略进度`（含 Event 三态 `未完成 / 已完成 / 已错过` 与 Node 三态 `未开始 / 已开始 / 已完成`）以及 `参考攻略`。

#### 2. `docs/prompts/create-game-guide.md`、`docs/prompts/update-game-guide.md` (Create) 与 `docs/portable-release.txt` (Modify)
* **Type / Scope**: Agent 提示词模板与便携版发布说明（`scripts/build_release.ps1` 自动打包 `docs/prompts/*.md`，无需改动打包脚本）
* **Proposed Changes**:
  * `create-game-guide.md`：包含 `{{gameNameZh}}`、`{{gameName}}`、`{{gameVersion}}`、`{{gameId}}`、`{{cliCommand}}` 占位符；写明去剧透规则、`walkthrough` vs `reference` 判定标准、15–80 里程碑节点粒度（回溯地点须按阶段拆节点、禁纯递增序号/随机 UUID）、不可逆项 `action_hint`/`spoiler_reason` 分离、纯外链图片/视频与必填参考来源、最小合法 `walkthrough`/`reference` JSON 示例，以及依次调用 `guide validate` → `guide import` 的指令。
  * `update-game-guide.md`：额外包含 `{{userFeedback}}` 占位符；要求先调用 `guide export --game {{gameId}} --out <path>` 获取不含进度的当前攻略，仅做最小化增改并保留既有 ID，再执行 `guide validate` → `guide import`（强调仅在用户人工确认后才可使用 `--allow-progress-loss` 或 `--reset-progress`）。
  * `docs/portable-release.txt`：在根目录提示词说明列表中补充 `create-game-guide.md` 与 `update-game-guide.md`。

#### 3. `src/prompts.rs` (Modify)
* **Type / Scope**: Rust 提示词渲染模块
* **Proposed Changes**:
  * 保持既有 `TEMPLATES: [Template; 6]`、`Fields` 与金手指单测不变；
  * 从现有 `fill` 抽取私有通用替换函数 `fn fill_with(body: &str, lookup: impl Fn(&str) -> Option<&str>) -> String`，从 `name_field` 抽取私有 CJK 标题拆分辅助函数；
  * 新增 `GUIDE_TEMPLATES: [Template; 2]`（`create-game-guide`、`update-game-guide`）、`find_guide(id: &str)` 及 `fill_guide(template, title, game_id, cli_command, user_feedback)`（复用 `UNKNOWN = "未提供"` 与 `fill_with`，不复制第二套重型表单结构体）；
  * 在本文件单测中验证两份新模板占位符替换与既有 6 份模板零回归。

#### 4. `src/guide.rs` (Create)
* **Type / Scope**: Rust 核心攻略 Schema、纯标准库校验器、状态机与对账逻辑（零新增 crate 依赖）
* **Proposed Changes**:
  * 定义 Schema v1 结构体（全部启用 `#[serde(deny_unknown_fields)]` 并在可选字段标注 `#[serde(default)]`）：`Guide`、`GuideKind`（`Walkthrough` / `Reference`）、`GuideMeta`、`ReferenceLink`、`Walkthrough`、`GuideNode`、`GuideEvent`、`MediaImage`、`MediaVideo`、`ReferenceSection`、`ReferenceItem`；
  * 定义进度结构体：`GuideProgress { schema_version, nodes: BTreeMap<String, NodeStatus>, events: BTreeMap<String, EventStatus> }`、`NodeStatus`（`NotStarted` / `InProgress` / `Completed`）、`EventStatus`（`Pending` / `Completed` / `Missed`）、`GuideImportMode`（`Safe` / `AllowProgressLoss` / `ResetProgress`）；
  * 实现 `validate_json(bytes: &[u8]) -> ValidationReport`：纯 Rust 标准库实现 `2 MiB` 体积上限、元素数量上限（`500/5000/2000/500/500`）、ASCII slug 校验、命名空间内全局唯一性、必填非空白、自环/重边/悬空引用检查、Kahn 拓扑排序环检测与确定性拓扑序、`deadline_node_id` 非严格祖先及 `missable == true` 检查、静态 URL 安全检查（`images[].url` 限定 `https://` 且拒字面量 `localhost`/私网回环 IP/凭据段），返回稳定 `errors[].code`；
  * 实现纯函数状态机与投影：`derive_node_status`、`project_summary(guide, progress)`、`set_event_status`、`complete_node`（保留 `Missed`，0-Event 节点写入 `nodes`）、`set_zero_event_node_status`、`reset_progress`、`reconcile_progress(old_guide, old_progress, new_guide)`（含 `matched_nodes`、`added_nodes`、`removed_completed_nodes`、`removed_completed_events`、`removed_completed_node_ids`、`removed_completed_event_ids`、`kind_changed`）；
  * 导出 `GuideView`（含拓扑序节点、前驱/后继邻接 ID、推导后节点状态与 `deadline` 提醒索引）与 `GuideImportReport`；
  * 内置单元测试覆盖全部校验规则、环检测、`deadline_node_id` 平行分支放行/祖先拒绝、Event 跨 Node 移动进度保留与状态真理表。

* **Phase 1 Verification Checkpoint**: `cargo test --locked --workspace` 通过。

---

### Phase 2: SQLite v20 存储、Drive 双流同步与 CLI 子命令

#### 5. `src/library/sync.rs` (Modify)
* **Type / Scope**: 既有同步工具模块
* **Proposed Changes**: 将 line 515 的私有函数 `fn publish<T: Serialize>` 改为 `pub(super) fn publish`，供 `guide_sync.rs` 直接复用其 `tempfile` + `sync_all()` + `persist_noclobber` 原子发布逻辑与 `valid_id`（32 位小写 hex 校验）/ `Revision`。

#### 6. `src/library/guide_sync.rs` (Create)
* **Type / Scope**: SQLite v20 迁移、单一事实源读写与 Google Drive 双流同步
* **Proposed Changes**:
  * `pub(super) fn migrate(connection: &Connection) -> Result<()>`（不查询尚未由 `sync::migrate` 创建的 `entry_revisions`）：

```sql
CREATE TABLE guide_summaries (
    entry_id TEXT PRIMARY KEY NOT NULL,
    guide_kind TEXT NOT NULL,
    title TEXT NOT NULL,
    total_nodes INTEGER NOT NULL,
    completed_nodes INTEGER NOT NULL,
    guide_rev INTEGER NOT NULL,
    guide_change_id TEXT NOT NULL,
    progress_rev INTEGER NOT NULL,
    progress_change_id TEXT NOT NULL,
    reset_epoch INTEGER NOT NULL DEFAULT 0,
    updated_unix_ms INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE guide_payloads (
    entry_id TEXT PRIMARY KEY NOT NULL REFERENCES guide_summaries(entry_id) ON DELETE CASCADE,
    guide_json TEXT,
    progress_json TEXT
);

PRAGMA user_version = 20;
```

  * 实现 `Library` 攻略读写方法（全部在单次 `TransactionBehavior::Immediate` 事务内完成，不依赖 `data_dir`）：`import_guide`（支持 `GuideImportMode` 与 `dry_run`）、`export_guide`、`read_guide_view`、`guide_change`（分发 `set_event` / `complete_node` / `set_zero_event_node_status` / `reset_progress` / `delete`，若目标 ID 已因并发导入失效返回 `StaleGuide`）；
  * `delete_guide` 行为：在事务内更新 `guide_summaries` 置 `deleted = 1`、`guide_rev = guide_rev + 1`、生成新 `guide_change_id`、清空 `guide_payloads` 对应正文/进度（不直接写 Drive 文件）；
  * 实现 `Library::sync_guides(&mut self, shared_folder: &Path) -> Result<GuideSync>`：
    * 管理 `game-launcher-guides-v1/`（信封 `{ schema_version, deleted, guide? }`）与 `game-launcher-guide-progress-v1/`（信封 `{ schema_version, reset_epoch, progress }`）；
    * 仅按文件名解析 `(entry_id, rev, change_id)` 并记录 `max_seen_rev`，按降序读取首个合法 JSON（损坏/半写计入 `skipped_corrupt` 与 `warnings`，不中断本次同步，留待下次重试）；
    * 跳过未知 `entry_id`，将 `entry_links.source_id` 解析至 canonical `target`；
    * 按 `(rev, change_id)`（正文流）与 `(reset_epoch, rev, change_id)`（进度流）决胜；拉取任一流更新后仅在内存中做读时投影重算 `guide_summaries`（不跨流写回另一流）；
    * 通过目标修订文件名 `try_exists()` 判断是否需要发布（`progress_rev == 0` 不发布），本地变更发布时从 `max(local_rev, max_seen_rev) + 1` 起跳；
    * 返回结构化 `GuideSync { published_guides, received_guides, published_progress, received_progress, skipped_corrupt, warnings }`，不直接调用全局 `log::*`；
  * 实现纯 SQL 事务辅助 `migrate_guides_on_associate(tx, source_entry_id, target_entry_id)`：若 `target` 无未删攻略且 `source` 有未删攻略，则迁移正文与进度至 `target`（覆盖旧删除标记时递增 `max(guide_rev) + 1`、`reset_epoch + 1`、`progress_rev + 1`）；删除 `source` 本地行（不向云端发布 `source` 墓碑）。

#### 7. `src/library.rs`、`src/library/drive.rs`、`src/drive.rs` 与 `src/lib.rs` (Modify)
* **Type / Scope**: Rust 核心库接线
* **Proposed Changes**:
  * `src/library.rs`：声明 `mod guide_sync;` 并重导出 `GuideSync`、`GuideImportMode`；在 `Library::open`（line 236）将外层守卫 `< 19` 改为 `< 20`，在迁移事务末尾追加 `if version < 20 { guide_sync::migrate(&migration)?; }`；在 `GameOverview` 新增可选 `guide_kind`、`guide_total_nodes`、`guide_completed_nodes`（`reference` 攻略映射为 `guide_total_nodes: None, guide_completed_nodes: None`）；修改 `browse_overview` 为 `LEFT JOIN entry_revisions ON entry_revisions.game_id = games.id LEFT JOIN guide_summaries ON guide_summaries.entry_id = entry_revisions.entry_id AND guide_summaries.deleted = 0`。
  * `src/library/drive.rs`：在 `associate_entries` 既有 SQLite 事务提交前调用 `migrate_guides_on_associate(&transaction, &source_entry_id, &target_entry_id)`。
  * `src/drive.rs`：在 `DriveSync` 新增 `pub guides: Option<GuideSync>`；在 `sync_drive` 于 `entries` 同步后调用 `library.sync_guides(&folder)` 并将告警并入 `warnings`。
  * `src/lib.rs`：新增 `pub mod guide;` 并重导出 `GuideSync`、`GuideImportMode`。

#### 8. `src/main.rs` (Modify)
* **Type / Scope**: CLI 子命令入口
* **Proposed Changes**:
  * 在 `Action` 枚举新增 `Guide { #[command(subcommand)] command: GuideAction }`：
    * `Validate { file: PathBuf, json: bool }`
    * `Export { #[arg(long)] game: i64, #[arg(long)] out: PathBuf }`
    * `Import { #[arg(long)] game: i64, #[arg(long)] file: PathBuf, #[arg(long, conflicts_with = "reset_progress")] allow_progress_loss: bool, #[arg(long, conflicts_with = "allow_progress_loss")] reset_progress: bool, #[arg(long)] dry_run: bool, #[arg(long)] json: bool }`
  * 命中防误清护栏时返回非零退出码，输出受影响计数、具体受影响 ID 列表及 `guide export` 备份提示。

#### 9. `tests/guide_sync.rs` (Create)
* **Type / Scope**: Rust 集成测试（顶部加 `#![cfg(windows)]`）
* **Proposed Changes**: 覆盖从真实 `user_version = 19` 旧库无损升级至 `20`；`browse_overview` 四态（无攻略、`walkthrough`、`reference`、`deleted = 1`）；双流同步（A 改正文 + B 改进度互不覆盖、损坏/半写跳过并从 `max_seen_rev + 1` 越过、删除标记防复活、重置/重导通过 `reset_epoch` 压制旧离线进度、进度先于正文到达、未知/`source_id` 处理）；`associate_entries` 迁移（含覆写 `target` 旧墓碑）；归档保留；以及 `guide validate / export / import` CLI 参数互斥、`--dry-run`、防误清护栏退出码与 `--json` 输出。

* **Phase 2 Verification Checkpoint**: `cargo test --locked --workspace` 通过。

---

### Phase 3: `desktop-native` 桥接、`nsh` 独立副窗口、主窗口集成与验收打包

#### 10. `desktop/ext/desktop-native/src/guide.rs` (Create) 及 `covers.rs` / `lib.rs` / `types.rs` (Modify)
* **Type / Scope**: `nshm`（Rust-TS 原生桥接扩展）层
* **Proposed Changes**:
  * `guide.rs`：实现公共外链打开辅助 `open_http_url(url: &str)`（复用既有 `url = "2"` 做 `url::Url::parse`，校验 `http`/`https`、拒绝控制字符与凭据段、限制最大长度后调用 `Win32_UI_Shell::ShellExecuteW("open", ...)`），并实现 `guide_prompt`、`guide_view`、`guide_import`、`guide_change` 纯函数；每次导入、变更与错误通过 `crate::logs::{info, warn, error}` 以 target `"guide"` 记录（仅记录元数据与计数，不写攻略正文）。
  * `covers.rs`：`open_cover_key_page` 复用公共 `open_http_url` 消除重复实现。
  * `types.rs`：在 `GameOverview` 新增 `#[prop(rename = "guide_kind", skip_none)] pub guide_kind: Option<String>`、`#[prop(rename = "guide_total_nodes", skip_none)] pub guide_total_nodes: Option<u32>`、`#[prop(rename = "guide_completed_nodes", skip_none)] pub guide_completed_nodes: Option<u32>`；在 `PathKind` 新增 `#[prop(rename = "guide_file")] GuideFile`；参照 `cheats.rs` 范式，攻略视图与操作负载走 `serde_json::Value`（不在 `types.rs` 镜像整套嵌套 `JsObject`）。
  * `lib.rs`：注册 `mod guide;`；在单一 `#[class] impl Desktop` 块中暴露 `open_external_url`、`guide_prompt`、`guide_view`、`guide_import`、`guide_change`（全部委托 `guide.rs` 函数）；处理 `PathKind::GuideFile`（过滤 `*.json`）；抽取 `sync_drive_logged(directory)` 统一覆盖 `drive_configure`、`drive_sync`、`link_game`、`save_legacy_folder` 4 处调用点，经 `crate::logs`（target `"guide_sync"`）记录 `GuideSync` 计数、跳过损坏数与告警；在 `desktop-native` 单元测试中验证 `open_http_url` 畸形 URL 拒绝、`GameOverview` 序列化及日志不含攻略正文。

#### 11. `desktop/src/guide-api.ts`、`desktop/src/guide-window.tsx` 与 `desktop/src/guide-window.test.tsx` (Create)
* **Type / Scope**: `nsh` TSX 攻略 API、独立副窗口与无头 UI 测试
* **Proposed Changes**:
  * `guide-api.ts`：定义 `GuideApi` 接口与 `createGuideApi` / `nativeGuideApi`（参照 `covers-api.ts` 便于测试注入假实现），复用 `desktop/src/reference.ts` 既有的 `latestOnly`（丢弃过期异步响应的防竞态工具）、`desktop/src/cheat-clipboard.ts` 的 `copyText` 与 `desktop/src/cheat-ui.tsx` 的 `confirmDialog`。
  * `guide-window.tsx`：导出 `<GuideScene gameId={...} onClose={...} onProgressChanged={...} api={...} />`，采用受控普通可缩放窗口 `<Window id="guide" title={...} defaultSize={{ width: 920, height: 700 }} minSize={{ width: 560, height: 420 }} level="normal" restoreBounds open={props.gameId() !== null} onOpenChange={(e) => { if (!e.open) props.onClose(); }}>`（窗口内聚管理关键词筛选、过滤器、选中节点与加载态，不再抽离重型全局 `guide-controller.ts`）；
    * 复用 `desktop/nsh.json` 的 M3 语义色板（默认浅色、跟随全局外观设置）；
    * 无攻略时显示空态引导（内置「复制生成攻略提示词」与「导入攻略 JSON」）；
    * 有攻略时实现顶部栏（完成度条、关键词筛选 `<Input>`、状态过滤器 `全部 / 未完成 / 仅不可逆项`、一键「定位到当前进度」、操作菜单含复制修正提示词/导入/重置/删除）、左侧拓扑大纲/参考目录 + 底部参考来源区、右侧当前节点阅读区（不可逆与 `deadline_node_id` 预警卡、前置/后续跳转标签（Chip）、Event 三态切换与折叠 `spoiler_reason`、原生 `<Image>` + `onError` 降级跳转卡、外链视频卡片）；
    * 收到 `StaleGuide` 时静默重载 `GuideView`；进度变更后立刻调用 `onProgressChanged()` 通知主窗口，并在 2–3 秒去抖及关闭窗口时经 `setActivity("guide-sync", ...)` 协调 `updates.ts` 触发同步推送。
  * `guide-window.test.tsx`：使用假 `GuideApi` 覆盖空态、`walkthrough` 主从导航、Event 三态与「完成当前节点」保留 `missed`、不可逆 `spoiler_reason` 折叠与 `deadline_node_id` 预警、关键词筛选与「定位到当前进度」、`reference` 模式隐藏进度控件、`<Image>` `onError` 降级卡片、`StaleGuide` 重载及去抖/关闭同步触发。

#### 12. `desktop/App.tsx`、`desktop/src/shell.tsx` 与 `desktop/src/library.tsx` (Modify)
* **Type / Scope**: 主窗口入口与副窗口挂载
* **Proposed Changes**:
  * `desktop/App.tsx`：维护轻量 `guideGameId = signal<number | null>(null)`、`openGuide(id)`（已打开时调用 `Window.get("guide")?.focus()`）与进度刷新信号，传入 `<Shell>` 并在 `<ReferenceScene />` 旁挂载 `<GuideScene />`。
  * `desktop/src/shell.tsx`：在 `ShellApis` 增加可选 `guide?: GuideApi`，将 `openGuide` 与进度刷新信号透传给 `LibraryPage`（保持现有测试可注入性）。
  * `desktop/src/library.tsx`：仅在 `DetailPanel` 展示攻略摘要/状态（「攻略进度 X/Y 节点（Z%）」/「参考攻略」/「未添加攻略」）与单一入口按钮「查看攻略 / 添加攻略」（不向 11 项溢出 `Popover` 菜单追加 5 项）；订阅同进程 `onProgressChanged` 即时刷新摘要，并在 `checkLibraryActivity()` 的 `unchanged` 比较中加入 `guide_kind`、`guide_total_nodes`、`guide_completed_nodes` 以感知跨进程 CLI 导入；补充 `library.tsx` 集成测试覆盖 `DetailPanel` 展示、入口触发与 2 秒轮询增量刷新。

* **Phase 3 Verification Checkpoint**:
  1. `cargo test --locked --workspace`
  2. `cargo test --locked --manifest-path desktop/ext/desktop-native/Cargo.toml`
  3. `nsh check desktop`
  4. `nsh test desktop`
  5. `cd desktop && nsh package --target windows`

---

### Verification Plan

* **Rust Core & Workspace Tests**: `cargo test --locked --workspace`（涵盖 `src/guide.rs`、`src/prompts.rs` 与 `tests/guide_sync.rs`）。
* **Desktop Native Tests**: `cargo test --locked --manifest-path desktop/ext/desktop-native/Cargo.toml`（涵盖 `open_http_url` 安全校验、DTO 序列化与日志脱敏）。
* **Desktop Type Check & Headless UI Tests**: `nsh check desktop` 与 `nsh test desktop`（涵盖 `guide-window.test.tsx`、`library.tsx` 集成测试与 `App.test.tsx`）。
* **Acceptance Build & Manual Checklist**: 运行 `cd desktop && nsh package --target windows` 验证产出 `desktop/.nsh/out/game-launcher-nsh/game-launcher-nsh.exe`，并手工验收：
  1. 通过 CLI `guide validate` → `guide import --game <id>` 导入流程型攻略，确认详情页在下一次 2 秒轮询周期后刷新攻略进度；
  2. 打开 `GuideScene` 副窗口，确认复用 `desktop/nsh.json` M3 主题色板且与主窗口外观一致，验证主从导航、Event 三态、`missed` 保留、「完成当前节点」、关键词筛选、「定位到当前进度」、外链破图降级与默认浏览器打开视频/参考链接；
  3. 修改攻略触发防误清护栏确认默认非零退出并输出受影响 ID 列表，再验证 `--dry-run`、`--allow-progress-loss` 与 `--reset-progress`；
  4. 导入参考型攻略，确认详情页显示「参考攻略」且无 `0%` 进度条与勾选控件；
  5. 勾选进度并关闭副窗口（或点击主窗口「刷新」）触发一次 Google Drive 同步，随后检查 `desktop.log` 中 `guide` 与 `guide_sync` 记录正常落盘且不含攻略正文。

---

*Drafted with EGM*
