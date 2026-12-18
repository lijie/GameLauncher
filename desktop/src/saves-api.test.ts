import { expect, test } from "nsh/test";
import {
  createSavesApi,
  type SavesApi,
  type SavesClient,
  type DriveSettings,
  type DriveSync,
  type RestoreSelection,
  type SaveStatus,
  type SaveVersion,
  type ScreenshotSettings,
} from "./saves-api";

test("the saves API forwards each command to the matching native method", async () => {
  const calls: string[] = [];
  const status: SaveStatus = {
    directory: "G:\\Drive\\GameLauncher",
    local_directory: "C:\\Saves",
    drive_configured: true,
    legacy_folder_id: null,
    latest_local: null,
    pending: 0,
    local_error: null,
    drive_error: null,
  };
  const version: SaveVersion = { id: "v1", device: "PC", created_unix_ms: 1 };
  const sync: DriveSync = { warnings: ["warn"] };
  const drive: DriveSettings = { root: "G:\\Drive", confirmed: true, candidate: null };
  const screenshot: ScreenshotSettings = {
    enabled: true,
    key: 123,
    ctrl: false,
    alt: false,
    shift: false,
    root: "C:\\Shots",
    sound: true,
  };
  const selection: RestoreSelection = { source: "sync", version: "v1" };
  const client = {
    saveStatus: async (id: number) => {
      calls.push("saveStatus:" + id);
      return status;
    },
    saveSnapshot: async (id: number) => {
      calls.push("saveSnapshot:" + id);
      return version;
    },
    saveVersions: async (id: number, source: string) => {
      calls.push("saveVersions:" + id + ":" + source);
      return [version];
    },
    saveRestoreLaunch: async (id: number, value: RestoreSelection) => {
      calls.push("saveRestoreLaunch:" + id + ":" + value.source + ":" + value.version);
    },
    saveLegacyFolder: async (id: number, folder: string) => {
      calls.push("saveLegacyFolder:" + id + ":" + folder);
      return sync;
    },
    driveSettings: async () => {
      calls.push("driveSettings");
      return drive;
    },
    driveConfigure: async (root: string | null) => {
      calls.push("driveConfigure:" + String(root));
      return sync;
    },
    driveSync: async () => {
      calls.push("driveSync");
      return sync;
    },
    linkGame: async (source: number, target: number, choice: string | null) => {
      calls.push("linkGame:" + source + ":" + target + ":" + String(choice));
      return sync;
    },
    screenshotSettings: async () => {
      calls.push("screenshotSettings");
      return screenshot;
    },
    saveScreenshotSettings: async (settings: ScreenshotSettings) => {
      calls.push("saveScreenshotSettings:" + settings.root + ":" + settings.key);
    },
    openScreenshots: async (id: number) => {
      calls.push("openScreenshots:" + id);
    },
    choosePath: async (kind: string) => {
      calls.push("choosePath:" + kind);
      return "C:\\Picked";
    },
  } as unknown as SavesClient;
  const api: SavesApi = createSavesApi(() => client);

  expect(await api.saveStatus(7)).toEqual(status);
  expect(await api.saveSnapshot(7)).toEqual(version);
  expect(await api.saveVersions(7, "local")).toEqual([version]);
  await api.saveRestoreLaunch(7, selection);
  expect(await api.saveLegacyFolder(7, "D:\\Legacy")).toEqual(sync);
  expect(await api.driveSettings()).toEqual(drive);
  expect(await api.driveConfigure("G:\\Drive")).toEqual(sync);
  expect(await api.driveConfigure(null)).toEqual(sync);
  expect(await api.driveSync()).toEqual(sync);
  expect(await api.linkGame(1, 2, "target")).toEqual(sync);
  expect(await api.linkGame(1, 2, null)).toEqual(sync);
  expect(await api.screenshotSettings()).toEqual(screenshot);
  await api.saveScreenshotSettings({ ...screenshot, key: 112 });
  await api.openScreenshots(7);
  expect(await api.choosePath("drive_root")).toBe("C:\\Picked");

  expect(calls).toEqual([
    "saveStatus:7",
    "saveSnapshot:7",
    "saveVersions:7:local",
    "saveRestoreLaunch:7:sync:v1",
    "saveLegacyFolder:7:D:\\Legacy",
    "driveSettings",
    "driveConfigure:G:\\Drive",
    "driveConfigure:null",
    "driveSync",
    "linkGame:1:2:target",
    "linkGame:1:2:null",
    "screenshotSettings",
    "saveScreenshotSettings:C:\\Shots:112",
    "openScreenshots:7",
    "choosePath:drive_root",
  ]);
});
