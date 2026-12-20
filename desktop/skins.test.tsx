import { expect, open, test } from "nsh/test";

test("switching to qingyaosuyue applies skin theme, shows motion toggle, and switching back restores system", async () => {
  const app = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    colorScheme: "dark",
  });
  await app.waitFor("id:theme-qingyaosuyue");
  expect(app.shows("id:skin-motion-toggle")).toBe(false);
  expect(app.shows("id:probe-active-skin >> text:none")).toBe(true);

  await app.press("id:theme-qingyaosuyue");
  await app.waitUntil(() => app.shows("id:probe-active-skin >> text:qingyaosuyue"));
  expect(app.shows("id:probe-theme-choice >> text:qingyaosuyue")).toBe(true);
  expect(app.shows("id:probe-color-scheme >> text:light")).toBe(true);
  expect(app.storage()["game-launcher-theme"]).toBe("qingyaosuyue");
  expect(app.shows("id:skin-motion-toggle")).toBe(true);
  expect(app.accessibility("id:skin-motion-toggle")?.checked).toBe("true");

  // Switch back to system -> restores default and hides motion checkbox.
  await app.press("id:theme-system");
  await app.waitUntil(() => app.shows("id:probe-active-skin >> text:none"));
  expect(app.storage()["game-launcher-theme"]).toBeUndefined();
  expect(app.shows("id:skin-motion-toggle")).toBe(false);
  expect(app.shows("id:probe-render-mode >> text:none")).toBe(true);
  expect(app.shows("id:probe-surface-mode >> text:solid")).toBe(true);
});

test("unknown saved skin id falls back silently to system and logs a warning", async () => {
  const app = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    storage: { "game-launcher-theme": "unknown-skin" },
  });
  await app.waitFor("id:theme-system");
  await app.waitUntil(() => app.texts().some((t) => t.includes("warn:") && t.includes("unknown-skin")));
  expect(app.shows("id:probe-theme-choice >> text:system")).toBe(true);
  expect(app.shows("id:probe-active-skin >> text:none")).toBe(true);
});

test("motion pause toggle persists to game-launcher-skin-motion-paused and restores at launch", async () => {
  const app = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    storage: { "game-launcher-theme": "qingyaosuyue" },
  });
  await app.waitFor("id:skin-motion-toggle");
  expect(app.accessibility("id:skin-motion-toggle")?.checked).toBe("true");

  await app.press("id:skin-motion-toggle");
  await app.waitUntil(() => app.storage()["game-launcher-skin-motion-paused"] === "1");
  expect(app.accessibility("id:skin-motion-toggle")?.checked).toBe("false");
  app.dispose();

  const relaunched = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    storage: {
      "game-launcher-theme": "qingyaosuyue",
      "game-launcher-skin-motion-paused": "1",
    },
  });
  await relaunched.waitFor("id:skin-motion-toggle");
  expect(relaunched.accessibility("id:skin-motion-toggle")?.checked).toBe("false");

  await relaunched.press("id:skin-motion-toggle");
  await relaunched.waitUntil(() => relaunched.storage()["game-launcher-skin-motion-paused"] === undefined);
  expect(relaunched.accessibility("id:skin-motion-toggle")?.checked).toBe("true");
});

test("reducedMotion disables the motion checkbox and displays inline explanation", async () => {
  const app = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    reducedMotion: true,
    storage: { "game-launcher-theme": "qingyaosuyue" },
  });
  await app.waitFor("id:skin-motion-toggle");
  expect(app.accessibility("id:skin-motion-toggle")?.checked).toBe("false");
  expect(app.accessibility("id:skin-motion-toggle")?.disabled).toBe(true);
  expect(app.shows("id:skin-motion-reduce-note")).toBe(true);
  expect(app.texts()).toContain("已随系统「减弱动态效果」设置暂停");
});

test("setTheme throwing leaves no half-applied theme, colorScheme, scrollbar, or storage state", async () => {
  const app = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    host: { params: { injectSetThemeError: true } },
  });
  await app.waitFor("id:theme-qingyaosuyue");
  await app.press("id:theme-qingyaosuyue");
  await app.waitUntil(() => app.texts().some((t) => t.includes("error:") && t.includes("simulated setTheme failure")));
  expect(app.shows("id:probe-theme-choice >> text:system")).toBe(true);
  expect(app.shows("id:probe-active-skin >> text:none")).toBe(true);
  expect(app.shows("id:probe-scheme-applied >> text:system")).toBe(true);
  expect(app.shows("id:probe-scrollbar-applied >> text:null")).toBe(true);
  expect(app.storage()["game-launcher-theme"]).toBeUndefined();
});

test("shader error falls back to skin-backdrop-static and switches SurfaceContext to solid", async () => {
  const app = await open("./test/skins-harness.tsx", {
    platform: "windows",
    width: 960,
    height: 760,
    storage: { "game-launcher-theme": "qingyaosuyue" },
  });
  await app.waitFor("id:probe-render-mode");
  expect(app.shows("id:probe-render-mode >> text:shader")).toBe(true);
  expect(app.shows("id:probe-surface-mode >> text:glass")).toBe(true);
  expect(app.shows("id:skin-backdrop-shader")).toBe(true);

  await app.press("id:simulate-shader-error");
  await app.waitUntil(() => app.shows("id:probe-render-mode >> text:static"));
  expect(app.shows("id:probe-surface-mode >> text:solid")).toBe(true);
  expect(app.shows("id:skin-backdrop-static")).toBe(true);
  expect(app.shows("id:skin-backdrop-shader")).toBe(false);
});
