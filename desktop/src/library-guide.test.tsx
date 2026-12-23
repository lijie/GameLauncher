import type { GameOverview } from "desktop-native";
import { expect, open, test } from "nsh/test";
import { guideSummary, libraryOverviewUnchanged } from "./library";
import type { LibraryGuideHarnessConfig } from "../test/library-guide-harness";

const baseGame: GameOverview = {
  id: 1,
  title: "Tactics Ogre",
  has_cover: false,
  installed: true,
  added_unix_ms: 1_700_000_000_000,
  has_cheats: false,
  liked: false,
};

function openHarness(config: LibraryGuideHarnessConfig) {
  return open("../test/library-guide-harness.tsx", {
    platform: "windows",
    width: 1100,
    height: 780,
    host: {
      params: { config },
    },
  });
}

test("guideSummary formats walkthrough, reference and empty states", () => {
  expect(
    guideSummary({ guide_kind: "walkthrough", guide_total_nodes: 10, guide_completed_nodes: 3 }),
  ).toEqual({
    kind: "walkthrough",
    label: "攻略进度 3/10 节点（30%）",
    buttonLabel: "查看攻略",
    percent: 30,
  });
  expect(
    guideSummary({ guide_kind: "walkthrough", guide_total_nodes: 3, guide_completed_nodes: 1 }),
  ).toEqual({
    kind: "walkthrough",
    label: "攻略进度 1/3 节点（33%）",
    buttonLabel: "查看攻略",
    percent: 33,
  });
  expect(
    guideSummary({ guide_kind: "walkthrough", guide_total_nodes: 0, guide_completed_nodes: 0 }),
  ).toEqual({
    kind: "walkthrough",
    label: "攻略进度 0/0 节点（0%）",
    buttonLabel: "查看攻略",
    percent: 0,
  });
  expect(
    guideSummary({ guide_kind: "reference", guide_total_nodes: null, guide_completed_nodes: null }),
  ).toEqual({
    kind: "reference",
    label: "参考攻略",
    buttonLabel: "查看攻略",
    percent: null,
  });
  expect(guideSummary({})).toEqual({
    kind: "none",
    label: "未添加攻略",
    buttonLabel: "添加攻略",
    percent: null,
  });
});

test("libraryOverviewUnchanged detects changes to guide summary fields", () => {
  const empty: GameOverview[] = [{ ...baseGame }];
  const emptyNull: GameOverview[] = [
    { ...baseGame, guide_kind: null, guide_total_nodes: null, guide_completed_nodes: null },
  ];
  expect(libraryOverviewUnchanged(empty, emptyNull)).toBe(true);

  const walkthrough: GameOverview[] = [
    {
      ...baseGame,
      guide_kind: "walkthrough",
      guide_total_nodes: 10,
      guide_completed_nodes: 2,
    },
  ];
  expect(libraryOverviewUnchanged(empty, walkthrough)).toBe(false);
  expect(
    libraryOverviewUnchanged(walkthrough, [
      { ...walkthrough[0], guide_completed_nodes: 3 },
    ]),
  ).toBe(false);
  expect(
    libraryOverviewUnchanged(walkthrough, [
      { ...walkthrough[0], guide_total_nodes: 12 },
    ]),
  ).toBe(false);
  expect(
    libraryOverviewUnchanged(walkthrough, [
      {
        ...baseGame,
        guide_kind: "reference",
        guide_total_nodes: null,
        guide_completed_nodes: null,
      },
    ]),
  ).toBe(false);
  expect(libraryOverviewUnchanged(walkthrough, emptyNull)).toBe(false);
  expect(libraryOverviewUnchanged(empty, [{ ...baseGame, has_cheats: true }])).toBe(false);
  expect(libraryOverviewUnchanged(empty, [{ ...baseGame, liked: true }])).toBe(false);
});

test("DetailPanel shows walkthrough, reference and empty guide summaries and triggers openGuide", async () => {
  const app = await openHarness({
    games: [
      {
        ...baseGame,
        id: 1,
        title: "Walkthrough Game",
        guide_kind: "walkthrough",
        guide_total_nodes: 8,
        guide_completed_nodes: 3,
      },
      {
        ...baseGame,
        id: 2,
        title: "Reference Game",
        guide_kind: "reference",
        guide_total_nodes: null,
        guide_completed_nodes: null,
      },
      {
        ...baseGame,
        id: 3,
        title: "No Guide Game",
      },
    ],
  });

  await app.waitFor("id:game-card-1");
  await app.waitUntil(() => app.shows("id:guide-summary >> text:攻略进度 3/8 节点（37%）"));
  expect(app.shows("id:guide-progress-bar")).toBe(true);
  expect(app.shows("id:guide-entry >> text:查看攻略")).toBe(true);
  const walkthroughPanel = app.layout("id:selected-game");

  await app.press("id:guide-entry");
  await app.waitUntil(() => app.shows("id:opened-guide >> text:1"));

  // Reference mode: no progress bar and no 0%.
  await app.press("id:game-card-2");
  await app.waitUntil(() => app.shows("id:guide-summary >> text:参考攻略"));
  expect(app.shows("id:guide-progress-bar")).toBe(false);
  expect(app.shows("id:guide-summary >> text:/0%/")).toBe(false);
  expect(app.shows("id:guide-entry >> text:查看攻略")).toBe(true);
  expect(app.layout("id:selected-game")?.height).toBe(walkthroughPanel?.height);

  await app.press("id:guide-entry");
  await app.waitUntil(() => app.shows("id:opened-guide >> text:2"));

  // No guide mode: "未添加攻略" + "添加攻略".
  await app.press("id:game-card-3");
  await app.waitUntil(() => app.shows("id:guide-summary >> text:未添加攻略"));
  expect(app.shows("id:guide-progress-bar")).toBe(false);
  expect(app.shows("id:guide-entry >> text:添加攻略")).toBe(true);
  expect(app.layout("id:selected-game")?.height).toBe(walkthroughPanel?.height);

  await app.press("id:guide-entry");
  await app.waitUntil(() => app.shows("id:opened-guide >> text:3"));

  // Overflow popover must not include the 5 guide actions.
  await app.press("id:game-more");
  await app.waitFor("id:action-history");
  expect(app.shows("id:action-archive")).toBe(true);
  for (const label of [
    "复制生成攻略提示词",
    "复制修正攻略提示词",
    "更新/导入攻略",
    "导入攻略 JSON",
    "重置进度",
    "删除攻略",
  ]) {
    expect(app.shows("text:" + label)).toBe(false);
  }
});

test("guideRevision refreshes DetailPanel immediately without waiting for polling", async () => {
  const app = await openHarness({
    games: [
      {
        ...baseGame,
        id: 1,
        guide_kind: "walkthrough",
        guide_total_nodes: 10,
        guide_completed_nodes: 2,
      },
    ],
    nextGames: [
      {
        ...baseGame,
        id: 1,
        guide_kind: "walkthrough",
        guide_total_nodes: 10,
        guide_completed_nodes: 5,
      },
    ],
  });

  await app.waitFor("id:guide-summary >> text:攻略进度 2/10 节点（20%）");
  await app.press("id:bump-guide-revision");
  await app.waitFor("id:guide-summary >> text:攻略进度 5/10 节点（50%）", { timeout: 600 });
});

test("checkLibraryActivity refreshes guide fields on the 2-second poll cycle", async () => {
  const app = await openHarness({
    games: [{ ...baseGame, id: 1 }],
    pollGames: [
      {
        ...baseGame,
        id: 1,
        guide_kind: "walkthrough",
        guide_total_nodes: 4,
        guide_completed_nodes: 1,
      },
    ],
  });

  await app.waitFor("id:guide-summary >> text:未添加攻略");
  await app.press("id:silent-guide-mutate");
  await app.waitFor("id:guide-summary >> text:攻略进度 1/4 节点（25%）", { timeout: 3500 });
  expect(app.shows("id:guide-progress-bar")).toBe(true);
});
