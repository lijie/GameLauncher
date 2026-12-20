import { expect, open, test } from "nsh/test";
import {
  createGuideApi,
  type GuideClient,
  type GuideEventView,
  type GuideNodeView,
  type GuideView,
} from "./guide-api";
import type { FakeGuideConfig } from "../test/guide-harness";

function openGuide(config: FakeGuideConfig, clock = false) {
  return open("../test/guide-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 680,
    clock: clock ? {} : null,
    host: { params: { fakeGuide: config } },
  });
}

function makeEvent(
  id: string,
  title: string,
  overrides: Partial<GuideEventView> = {},
): GuideEventView {
  return {
    id,
    title,
    status: "pending",
    missable: false,
    images: [],
    videos: [],
    ...overrides,
  };
}

function makeNode(
  id: string,
  title: string,
  overrides: Partial<GuideNodeView> = {},
): GuideNodeView {
  const events = overrides.events ?? [];
  return {
    id,
    chapter: "第 1 章",
    branch: "",
    title,
    summary: "",
    status: "not_started",
    has_events: events.length > 0,
    missed_count: events.filter((e) => e.status === "missed").length,
    missable_pending_count: events.filter((e) => e.missable && e.status === "pending").length,
    predecessors: [],
    successors: [],
    events,
    deadline_reminders: [],
    ...overrides,
  };
}

function makeWalkthrough(nodes: GuideNodeView[], overrides: Partial<GuideView> = {}): GuideView {
  const completed = nodes.filter((n) => n.status === "completed").length;
  return {
    schema_version: 1,
    guide_kind: "walkthrough",
    meta: {
      title: "Tactics Ogre 攻略",
      game_version: "1.0",
      language: "zh-CN",
      spoiler_policy: "no_story_spoilers",
      summary: "测试用流程攻略",
    },
    references: [{ title: "Wiki 攻略站", url: "https://example.com/wiki" }],
    total_nodes: nodes.length,
    completed_nodes: completed,
    completion_percent: nodes.length > 0 ? Math.floor((completed * 100) / nodes.length) : 0,
    nodes,
    reference_sections: [],
    ...overrides,
  };
}

function makeReference(): GuideView {
  return {
    schema_version: 1,
    guide_kind: "reference",
    meta: {
      title: "格斗技巧手册",
      game_version: "1.0",
      language: "zh-CN",
      spoiler_policy: "no_story_spoilers",
      summary: "无节点图参考攻略",
    },
    references: [{ title: "帧数表", url: "https://example.com/frames" }],
    total_nodes: 0,
    completed_nodes: 0,
    completion_percent: 0,
    nodes: [],
    reference_sections: [
      {
        id: "sec_basics",
        title: "基础立回",
        items: [
          {
            title: "确反练习",
            body: "防御 -6F 以上招式后使用轻拳确反。",
            images: [
              {
                url: "https://img.example.com/ref-blocked.png",
                caption: "确反帧数示意图",
              },
            ],
            videos: [
              {
                title: "基础立回演示",
                url: "https://video.example.com/footsies",
                timestamp: "01:45",
              },
            ],
          },
        ],
      },
      {
        id: "sec_combos",
        title: "进阶连招",
        items: [
          {
            title: "角落压制",
            body: "打入版边后使用中拳确认。",
            images: [],
            videos: [],
          },
        ],
      },
    ],
  };
}

const hasText = (app: { texts: () => string[] }, needle: string): boolean =>
  app.texts().some((text) => text.includes(needle));

test("createGuideApi maps every method lazily to the native Desktop client", async () => {
  const calls: string[] = [];
  const fake: GuideClient = {
    guideView: async (id) => {
      calls.push(`guideView:${id}`);
      return null;
    },
    guidePrompt: async (id, tpl, feedback) => {
      calls.push(`guidePrompt:${id}:${tpl}:${String(feedback)}`);
      return "prompt-text";
    },
    guideImport: async (id, path, mode) => {
      calls.push(`guideImport:${id}:${path}:${mode}`);
      return {
        ok: true,
        dry_run: false,
        mode: "safe",
        summary: { guide_kind: "walkthrough", nodes: 1, events: 0, missables: 0, sections: 0 },
        reconciliation: {
          matched_nodes: 0,
          added_nodes: 1,
          removed_completed_nodes: 0,
          removed_completed_events: 0,
          removed_completed_node_ids: [],
          removed_completed_event_ids: [],
          kind_changed: false,
        },
        progress_reset: false,
      };
    },
    guideChange: async (id, payload) => {
      calls.push(`guideChange:${id}:${JSON.stringify(payload)}`);
      return { ok: true, view: null };
    },
    choosePath: async (kind) => {
      calls.push(`choosePath:${kind}`);
      return "C:\\guide.json";
    },
    openExternalUrl: (url) => {
      calls.push(`openExternalUrl:${url}`);
    },
    driveSync: async () => {
      calls.push("driveSync");
      return { warnings: [] };
    },
  };

  let created = 0;
  const api = createGuideApi(() => {
    created += 1;
    return fake;
  });
  expect(created).toBe(0);
  expect(await api.guideView(7)).toBeNull();
  expect(await api.guidePrompt(7, "create-game-guide")).toBe("prompt-text");
  expect(await api.chooseGuideFile()).toBe("C:\\guide.json");
  expect((await api.guideImport(7, "C:\\guide.json", "safe")).ok).toBe(true);
  expect((await api.guideChange(7, { action: "delete" })).ok).toBe(true);
  await api.openExternalUrl("https://example.com");
  await api.syncDrive();
  expect(calls).toEqual([
    "guideView:7",
    "guidePrompt:7:create-game-guide:null",
    "choosePath:guide_file",
    "guideImport:7:C:\\guide.json:safe",
    'guideChange:7:{"action":"delete"}',
    "openExternalUrl:https://example.com",
    "driveSync",
  ]);
});

test("window stays closed when gameId is null and empty state copies create prompt and imports JSON", async () => {
  const importedView = makeWalkthrough([makeNode("node_a", "起点节点")]);
  const app = await openGuide({
    initialGameId: null,
    views: { "1": null },
    chosenFile: "C:\\Guides\\tactics.json",
    afterImportViews: { "1": importedView },
    prompts: { "1:create-game-guide": "CREATE GUIDE PROMPT FOR #1" },
  });
  await app.waitFor("id:open-game-1");
  expect(app.windowIds()).toEqual(["main"]);

  await app.press("id:open-game-1");
  await app.waitFor("id:guide-empty");
  expect(app.windowIds()).toContain("guide");
  expect(app.window("guide").state()?.bounds.size.width).toBe(920);
  expect(app.window("guide").state()?.bounds.size.height).toBe(700);

  await app.press("id:guide-copy-create-prompt");
  await app.waitUntil(() => app.clipboard() === "CREATE GUIDE PROMPT FOR #1");
  expect(hasText(app, '"templateId":"create-game-guide"')).toBe(true);

  await app.press("id:guide-import-empty");
  await app.waitFor("id:guide-node-detail-node_a");
  expect(hasText(app, '"mode":"safe"')).toBe(true);
  expect(app.shows("id:main-progress-changes >> text:1")).toBe(true);
});

test("walkthrough master-detail navigation works via chips, outline, references, and video cards", async () => {
  const n1 = makeNode("n1", "节点一", {
    chapter: "第 1 章",
    branch: "主线",
    successors: ["n2"],
    events: [
      makeEvent("e1", "开场事件", {
        videos: [
          {
            title: "教学视频",
            url: "https://video.example.com/intro",
            timestamp: "02:10",
          },
        ],
      }),
    ],
  });
  const n2 = makeNode("n2", "节点二", {
    chapter: "第 2 章",
    predecessors: ["n1"],
    successors: ["n3"],
    status: "in_progress",
  });
  const n3 = makeNode("n3", "节点三", {
    chapter: "第 2 章",
    predecessors: ["n2"],
  });
  const app = await openGuide({
    initialGameId: 1,
    views: { "1": makeWalkthrough([n1, n2, n3]) },
  });

  // Initial selection locates the in_progress node (n2).
  await app.waitFor("id:guide-node-detail-n2");
  expect(app.count("id:guide-references")).toBe(1);

  await app.press("id:guide-succ-n3");
  await app.waitFor("id:guide-node-detail-n3");

  await app.press("id:guide-pred-n2");
  await app.waitFor("id:guide-node-detail-n2");

  await app.press("id:guide-outline-node-n1");
  await app.waitFor("id:guide-node-detail-n1");
  expect(app.texts()).toContain("主线");
  expect(app.texts()).toContain("02:10");

  await app.press("id:guide-event-e1-vid-0");
  await app.waitUntil(() => hasText(app, "https://video.example.com/intro"));

  await app.press("id:guide-ref-0");
  await app.waitUntil(() => hasText(app, "https://example.com/wiki"));
});

test("event 3-state toggle, complete_node preserving missed events, and 0-event node 3-state toggle", async () => {
  const n1 = makeNode("n1", "港湾", {
    events: [
      makeEvent("e1", "说得角色", {
        missable: true,
        action_hint: "离港前与码头 NPC 对话",
      }),
      makeEvent("e2", "击败头目"),
    ],
  });
  const n2 = makeNode("n2", "过场章节", {
    has_events: false,
    events: [],
  });
  const app = await openGuide({
    initialGameId: 1,
    views: { "1": makeWalkthrough([n1, n2]) },
  });

  await app.waitFor("id:guide-node-detail-n1");
  expect(app.shows("id:guide-progress >> text:0/2 节点（0%）")).toBe(true);

  await app.press("id:guide-event-e1-missed");
  await app.waitFor("id:guide-node-missed-badge");
  expect(app.texts()).toContain("含 1 项已错过");
  expect(app.shows("id:guide-outline-node-n1 >> text:已错过 1")).toBe(true);

  await app.press("id:guide-complete-node");
  await app.waitUntil(() => app.shows("id:guide-progress >> text:1/2 节点（50%）"));
  // Missed event stays missed after completing the node.
  expect(app.shows("id:guide-node-missed-badge")).toBe(true);
  expect(app.texts()).toContain("含 1 项已错过");
  expect(app.accessibility("id:guide-event-e1-missed")?.selected).toBe(true);
  expect(app.accessibility("id:guide-event-e2-completed")?.selected).toBe(true);

  // 0-event node 3-state toggle.
  await app.press("id:guide-outline-node-n2");
  await app.waitFor("id:guide-zero-event-status");
  await app.press("id:guide-node-state-in_progress");
  await app.waitUntil(() => app.shows("id:guide-node-status-badge >> text:◐ 已开始"));
  await app.press("id:guide-node-state-completed");
  await app.waitUntil(() => app.shows("id:guide-progress >> text:2/2 节点（100%）"));
  await app.press("id:guide-node-state-not_started");
  await app.waitUntil(() => app.shows("id:guide-progress >> text:1/2 节点（50%）"));
});

test("missable spoiler_reason collapses by default and cross-node deadline warning excludes self-node duplicates", async () => {
  const nA = makeNode("node_a", "酒馆阶段", {
    successors: ["node_b"],
    events: [
      makeEvent("e_cross", "招募法师", {
        missable: true,
        deadline_node_id: "node_b",
        action_hint: "推进王都前先回酒馆",
        spoiler_reason: "剧透：否则终章少一名强力角色",
      }),
    ],
  });
  const nB = makeNode("node_b", "王都城门", {
    status: "in_progress",
    predecessors: ["node_a"],
    events: [
      makeEvent("e_self", "保存人质", {
        missable: true,
        deadline_node_id: "node_b",
        action_hint: "开战前选择和平对话",
        spoiler_reason: "SECRET_SPOILER_REASON_TEXT",
      }),
    ],
    deadline_reminders: [
      {
        event_id: "e_self",
        event_title: "保存人质",
        owner_node_id: "node_b",
        owner_node_title: "王都城门",
        action_hint: "开战前选择和平对话",
      },
      {
        event_id: "e_cross",
        event_title: "招募法师",
        owner_node_id: "node_a",
        owner_node_title: "酒馆阶段",
        action_hint: "推进王都前先回酒馆",
      },
    ],
  });
  const app = await openGuide({
    initialGameId: 1,
    views: { "1": makeWalkthrough([nA, nB]) },
  });

  await app.waitFor("id:guide-node-detail-node_b");
  expect(app.shows("id:guide-missable-warnings")).toBe(true);
  expect(app.shows("id:guide-own-warning-e_self")).toBe(true);
  expect(app.shows("id:guide-deadline-reminder-e_cross")).toBe(true);
  // Self-node reminder is filtered out.
  expect(app.shows("id:guide-deadline-reminder-e_self")).toBe(false);

  // Spoiler reason is hidden until expanded.
  expect(hasText(app, "SECRET_SPOILER_REASON_TEXT")).toBe(false);
  await app.press("id:guide-spoiler-toggle-e_self");
  await app.waitFor("id:guide-spoiler-body-e_self");
  expect(hasText(app, "SECRET_SPOILER_REASON_TEXT")).toBe(true);
  await app.press("id:guide-spoiler-toggle-e_self");
  await app.waitUntil(() => !app.shows("id:guide-spoiler-body-e_self"));

  // Clicking the cross-node reminder jumps to its owner node.
  await app.press("id:guide-deadline-reminder-e_cross");
  await app.waitFor("id:guide-node-detail-node_a");
});

test("keyword filtering, status filters, and locate-current-progress work properly", async () => {
  const n1 = makeNode("n1", "完成序章", { status: "completed" });
  const n2 = makeNode("n2", "森林探索", { status: "in_progress" });
  const n3 = makeNode("n3", "港口事件", {
    status: "in_progress",
    events: [
      makeEvent("e_miss", "隐藏商人", {
        missable: true,
        action_hint: "注意右侧小巷",
        spoiler_reason: "HIDDEN_SPOILER_TOKEN",
      }),
    ],
  });
  const n4 = makeNode("n4", "雪山神殿", { status: "not_started" });

  const g2n1 = makeNode("g2_n1", "已完结", { status: "completed" });
  const g2n2 = makeNode("g2_n2", "下一个待办", { status: "not_started" });
  const g2n3 = makeNode("g2_n3", "再后面", { status: "not_started" });

  const app = await openGuide({
    initialGameId: 1,
    views: {
      "1": makeWalkthrough([n1, n2, n3, n4]),
      "2": makeWalkthrough([g2n1, g2n2, g2n3]),
    },
  });

  // Last in_progress node is n3.
  await app.waitFor("id:guide-node-detail-n3");

  await app.press("id:guide-filter-incomplete");
  await app.waitUntil(() => !app.shows("id:guide-outline-node-n1"));
  expect(app.shows("id:guide-outline-node-n2")).toBe(true);
  expect(app.shows("id:guide-outline-node-n3")).toBe(true);
  expect(app.shows("id:guide-outline-node-n4")).toBe(true);

  await app.press("id:guide-filter-missable");
  await app.waitUntil(() => !app.shows("id:guide-outline-node-n2"));
  expect(app.shows("id:guide-outline-node-n3")).toBe(true);
  expect(app.shows("id:guide-outline-node-n4")).toBe(false);

  await app.press("id:guide-filter-all");
  await app.waitUntil(() => app.shows("id:guide-outline-node-n1"));

  // Keyword matching filters outline and does NOT match collapsed spoiler_reason.
  await app.type("id:guide-search", "HIDDEN_SPOILER_TOKEN");
  await app.waitFor("id:guide-outline-empty");
  await app.clear("id:guide-search");
  await app.type("id:guide-search", "雪山");
  await app.waitUntil(() => !app.shows("id:guide-outline-node-n3"));
  expect(app.shows("id:guide-outline-node-n4")).toBe(true);

  // Locate current resets filter if needed and jumps back to last in_progress (n3).
  await app.press("id:guide-locate-current");
  await app.waitFor("id:guide-node-detail-n3");
  expect(app.shows("id:guide-outline-node-n1")).toBe(true);

  // Switching to a game with no in_progress node locates the first not_started node.
  await app.press("id:open-game-2");
  await app.waitFor("id:guide-node-detail-g2_n2");
});

test("reference mode hides progress bar, 0%, and all progress controls", async () => {
  const app = await openGuide({
    initialGameId: 1,
    views: { "1": makeReference() },
  });
  await app.waitFor("id:guide-section-detail-sec_basics");
  expect(app.shows("id:guide-progress")).toBe(false);
  expect(hasText(app, "0%")).toBe(false);
  expect(app.shows("id:guide-filter-all")).toBe(false);
  expect(app.shows("id:guide-locate-current")).toBe(false);
  expect(app.shows("id:guide-complete-node")).toBe(false);
  expect(app.shows("id:guide-zero-event-status")).toBe(false);

  await app.press("id:guide-actions-trigger");
  await app.waitFor("id:guide-action-update-prompt");
  expect(app.shows("id:guide-action-reset")).toBe(false);
  await app.press("id:guide-actions-trigger");

  await app.press("id:guide-outline-section-sec_combos");
  await app.waitFor("id:guide-section-detail-sec_combos");
  expect(app.texts()).toContain("角落压制");
});

test("image onError degrades to fallback card with caption and opens source URL in browser", async () => {
  const wt = makeWalkthrough([
    makeNode("n1", "遗迹", {
      events: [
        makeEvent("e1", "查看地图", {
          images: [
            {
              url: "https://img.example.com/blocked.png",
              caption: "遗迹一层地图",
              source_page_url: "https://source.example.com/map-page",
            },
          ],
        }),
      ],
    }),
  ]);
  const app = await openGuide({
    initialGameId: 1,
    views: { "1": wt, "2": makeReference() },
  });
  await app.waitFor("id:guide-event-e1-img-0");
  await app.failImages("https://img.example.com/blocked.png");
  await app.waitFor("id:guide-event-e1-img-0-fallback");
  expect(app.texts()).toContain("图片加载失败");
  expect(app.texts()).toContain("遗迹一层地图");
  await app.press("id:guide-event-e1-img-0-open");
  await app.waitUntil(() => hasText(app, "https://source.example.com/map-page"));

  // Reference image fallback uses image URL when source_page_url is absent.
  await app.press("id:open-game-2");
  await app.waitFor("id:guide-section-sec_basics-item-0-img-0");
  await app.failImages("https://img.example.com/ref-blocked.png");
  await app.waitFor("id:guide-section-sec_basics-item-0-img-0-fallback");
  await app.press("id:guide-section-sec_basics-item-0-img-0-open");
  await app.waitUntil(() => hasText(app, "https://img.example.com/ref-blocked.png"));
});

test("import handles progress_loss_blocked guardrail, validation_failed, stale_guide reload, reset, and delete", async () => {
  const initial = makeWalkthrough([
    makeNode("n1", "第一章", {
      events: [makeEvent("e1", "旧事件", { status: "completed" })],
      status: "completed",
    }),
  ]);
  const reloaded = makeWalkthrough([
    makeNode("n_new", "外部更新后的节点", {
      events: [makeEvent("e_new", "新事件")],
    }),
  ]);
  const app = await openGuide({
    initialGameId: 1,
    views: { "1": initial },
    chosenFile: "C:\\Guides\\updated.json",
    afterImportViews: { "1": initial },
    staleOnce: true,
    staleReloadView: reloaded,
    importResponses: [
      {
        ok: false,
        error: "progress_loss_blocked",
        removed_completed_nodes: 1,
        removed_completed_events: 2,
        removed_completed_node_ids: ["n1"],
        removed_completed_event_ids: ["e1", "e2"],
        kind_changed: false,
      },
      {
        ok: true,
        dry_run: false,
        mode: "allow_progress_loss",
        summary: { guide_kind: "walkthrough", nodes: 1, events: 1, missables: 0, sections: 0 },
        reconciliation: {
          matched_nodes: 0,
          added_nodes: 1,
          removed_completed_nodes: 1,
          removed_completed_events: 2,
          removed_completed_node_ids: ["n1"],
          removed_completed_event_ids: ["e1", "e2"],
          kind_changed: false,
        },
        progress_reset: false,
      },
      {
        ok: false,
        error: "validation_failed",
        errors: [
          {
            path: "walkthrough.edges[0]",
            code: "cycle_detected",
            message: "graph contains cycle",
          },
        ],
        summary: null,
      },
    ],
  });

  await app.waitFor("id:guide-node-detail-n1");

  // Trigger stale_guide on first guideChange -> silent reload brings n_new.
  await app.press("id:guide-event-e1-pending");
  await app.waitFor("id:guide-node-detail-n_new");
  expect(app.texts()).toContain("攻略已更新，已重新加载");

  // progress_loss_blocked guardrail confirmation -> allow_progress_loss.
  app.onDialog((dialog) => {
    if (dialog.title === "确认覆盖已有进度") return "保留匹配进度";
    if (dialog.title === "重置全部进度") return "重置进度";
    if (dialog.title === "删除攻略") return "删除攻略";
    return null;
  });
  await app.press("id:guide-actions-trigger");
  await app.waitFor("id:guide-action-import");
  await app.press("id:guide-action-import");
  await app.waitUntil(() => hasText(app, '"mode":"allow_progress_loss"'));
  expect(app.dialogs()[0]?.message).toContain("受影响的已完成节点：1");
  expect(app.dialogs()[0]?.message).toContain("受影响的已完成事件：2");

  // validation_failed surfaces code, path, and message.
  await app.press("id:guide-actions-trigger");
  await app.waitFor("id:guide-action-import");
  await app.press("id:guide-action-import");
  await app.waitFor("id:guide-error");
  expect(app.texts().some((t) => t.includes("[cycle_detected] walkthrough.edges[0]: graph contains cycle"))).toBe(true);

  // Reset progress with confirmation.
  await app.press("id:guide-actions-trigger");
  await app.waitFor("id:guide-action-reset");
  await app.press("id:guide-action-reset");
  await app.waitUntil(() => app.shows("id:guide-progress >> text:0/1 节点（0%）"));

  // Delete switches cleanly back to empty state.
  await app.press("id:guide-actions-trigger");
  await app.waitFor("id:guide-action-delete");
  await app.press("id:guide-action-delete");
  await app.waitFor("id:guide-empty");
});

test("debounced Drive sync resets on consecutive edits, flushes on close, balances setActivity, and drops stale loads", async () => {
  const g1 = makeWalkthrough([
    makeNode("n1", "甲节点", {
      events: [makeEvent("e1", "事件一"), makeEvent("e2", "事件二")],
    }),
  ]);
  const g2 = makeWalkthrough([makeNode("g2_n1", "乙节点")]);
  const app = await openGuide(
    {
      initialGameId: 1,
      views: { "1": g1, "2": g2 },
      holdSync: true,
    },
    true,
  );
  await app.waitFor("id:guide-node-detail-n1");

  await app.press("id:guide-event-e1-completed");
  await app.clock!.runFor(1500);
  expect(app.shows("id:main-sync-count >> text:0")).toBe(true);

  // Second edit resets debounce timer.
  await app.press("id:guide-event-e2-completed");
  await app.clock!.runFor(2000);
  expect(app.shows("id:main-sync-count >> text:0")).toBe(true);

  await app.clock!.runFor(600);
  await app.waitUntil(() => app.shows("id:main-sync-count >> text:1"));
  expect(app.shows("id:main-sync-busy >> text:true")).toBe(true);
  await app.press("id:release-sync");
  await app.waitUntil(() => app.shows("id:main-sync-busy >> text:false"));

  // Edit again and close window immediately: flushes pending sync right away.
  await app.press("id:guide-event-e1-pending");
  expect(app.shows("id:main-sync-count >> text:1")).toBe(true);
  await app.window("guide").pressClose();
  await app.waitUntil(() => app.shows("id:main-sync-count >> text:2"));
  expect(app.shows("id:main-sync-busy >> text:true")).toBe(true);
  await app.press("id:release-sync");
  await app.waitUntil(() => app.shows("id:main-sync-busy >> text:false"));

  // Rapid switch drops stale async guideView response.
  const race = await openGuide({
    initialGameId: null,
    delayViewByGame: { "1": true },
    views: { "1": g1, "2": g2 },
  });
  await race.press("id:open-game-1");
  await race.press("id:open-game-2");
  await race.waitFor("id:guide-node-detail-g2_n1");
  await race.press("id:release-view");
  await race.wait(50);
  expect(race.shows("id:guide-node-detail-g2_n1")).toBe(true);
  expect(race.shows("id:guide-node-detail-n1")).toBe(false);
});

test("guide window renders without any shader backdrop when qingyaosuyue is active", async () => {
  const app = await open("../test/guide-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 680,
    storage: { "game-launcher-theme": "qingyaosuyue" },
    host: { params: { fakeGuide: { initialGameId: 1, views: { "1": makeWalkthrough([makeNode("n1", "起点")]) } } } },
  });
  await app.waitFor("id:guide-node-detail-n1");
  expect(app.windowIds()).toContain("guide");
  expect(app.shows("id:skin-backdrop-shader")).toBe(false);
});
