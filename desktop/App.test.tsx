// `nsh test` runs this file in a headless runner it builds with the crate.
import { expect, open, test } from "nsh/test";

test("shows the launcher shell on the library page", async () => {
  const app = await open("./App.tsx", { platform: "windows" });
  expect(app.texts()).toContain("游戏启动器");
  expect(app.shows("id:page-library")).toBe(true);
});

test("the title bar tabs switch pages", async () => {
  const app = await open("./App.tsx", { platform: "windows" });
  await app.press("id:nav-cheats");
  expect(app.shows("id:page-cheats")).toBe(true);
  expect(app.shows("id:page-library")).toBe(false);
  await app.press("id:nav-settings");
  expect(app.shows("id:page-settings")).toBe(true);
  await app.press("id:nav-library");
  expect(app.shows("id:page-library")).toBe(true);
});

test("the settings page switches between light and dark and remembers the choice", async () => {
  const app = await open("./App.tsx", { platform: "windows", colorScheme: "light" });
  const lightBackground = app.viewStyle("id:shell")?.backgroundColor;
  await app.press("id:nav-settings");

  await app.press("id:theme-dark");
  expect(app.viewStyle("id:shell")?.backgroundColor).not.toBe(lightBackground);
  expect(app.storage()["game-launcher-theme"]).toBe("dark");

  await app.press("id:theme-light");
  expect(app.viewStyle("id:shell")?.backgroundColor).toBe(lightBackground);
  expect(app.storage()["game-launcher-theme"]).toBe("light");

  await app.press("id:theme-system");
  expect(app.storage()["game-launcher-theme"]).toBeUndefined();
});

test("a saved theme applies at launch", async () => {
  const light = await open("./App.tsx", { platform: "windows", colorScheme: "light" });
  const lightBackground = light.viewStyle("id:shell")?.backgroundColor;
  light.dispose();

  const app = await open("./App.tsx", {
    platform: "windows",
    colorScheme: "light",
    storage: { "game-launcher-theme": "dark" },
  });
  await app.waitUntil(() => app.viewStyle("id:shell")?.backgroundColor !== lightBackground);
});

test("sync mount wires settings appearance options including qingyaosuyue without blocking startup", async () => {
  const app = await open("./App.tsx", { platform: "windows", colorScheme: "light" });
  expect(app.shows("id:page-library")).toBe(true);
  await app.press("id:nav-settings");
  expect(app.shows("id:theme-qingyaosuyue")).toBe(true);
});
