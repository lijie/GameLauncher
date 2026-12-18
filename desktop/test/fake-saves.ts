import { signal } from "nsh";
import type {
  DriveSettings,
  DriveSync,
  PathKind,
  SaveSource,
  SaveStatus,
  SaveVersion,
  ScreenshotSettings,
} from "desktop-native";
import type { SavesApi } from "../src/saves-api";

/** Failure messages for the fake's commands, by command (`snapshot`, `driveSync`, …). */
export interface FakeSavesErrors {
  status?: string;
  snapshot?: string;
  versions?: string;
  restore?: string;
  legacy?: string;
  driveSettings?: string;
  driveConfigure?: string;
  driveSync?: string;
  link?: string;
  screenshotSettings?: string;
  saveScreenshot?: string;
  openScreenshots?: string;
  choosePath?: string;
}

/** The fake saves core's seed, given to the harness through `host.params.fakeSaves`. */
export interface FakeSavesConfig {
  /** Save status by game id (default: no folders, Drive off). */
  status?: Record<string, SaveStatus>;
  /** Status a game has after a successful snapshot, legacy import or Drive sync. */
  statusAfterSnapshot?: Record<string, SaveStatus>;
  statusAfterLegacy?: Record<string, SaveStatus>;
  statusAfterSync?: Record<string, SaveStatus>;
  /** Version lists by game id and source. */
  versions?: Record<string, Partial<Record<SaveSource, SaveVersion[]>>>;
  /** The version a snapshot returns, by game id. */
  snapshot?: Record<string, SaveVersion>;
  /** Warnings of a successful legacy import, by game id. */
  legacyWarnings?: Record<string, string[]>;
  /** Cloud drive settings the app starts with (default: confirmed, no root). */
  drive?: DriveSettings;
  driveSyncWarnings?: string[];
  driveConfigureWarnings?: string[];
  linkWarnings?: string[];
  /** Screenshot settings the app starts with. */
  screenshot?: ScreenshotSettings;
  /** What the path picker returns for each kind (`null` when cancelled). */
  paths?: Partial<Record<PathKind, string | null>>;
  errors?: FakeSavesErrors;
}

const emptyStatus: SaveStatus = {
  directory: null,
  local_directory: null,
  drive_configured: false,
  legacy_folder_id: null,
  latest_local: null,
  pending: 0,
  local_error: null,
  drive_error: null,
};

const defaultScreenshot: ScreenshotSettings = {
  enabled: true,
  key: 123,
  ctrl: false,
  alt: false,
  shift: false,
  root: "C:\\Shots",
  sound: true,
};

function copyStatus(status: SaveStatus): SaveStatus {
  return {
    ...status,
    latest_local: status.latest_local ? { ...status.latest_local } : status.latest_local,
  };
}

/** An in-memory save, Drive and screenshot core for UI tests, driven by the harness's launch parameters. */
export function createFakeSavesApi(config: FakeSavesConfig): SavesApi & {
  calls: () => string;
} {
  const log = signal("");
  const record = (entry: string) =>
    log.set(log() === "" ? entry : log() + "|" + entry);
  const fail = (name: keyof FakeSavesErrors): void => {
    const message = config.errors?.[name];
    if (message) throw new Error(message);
  };
  const statuses: Record<string, SaveStatus> = {};
  for (const [id, status] of Object.entries(config.status ?? {})) {
    statuses[id] = copyStatus(status);
  }
  let drive: DriveSettings = {
    root: null,
    confirmed: true,
    candidate: null,
    ...(config.drive ?? {}),
  };
  let screenshot: ScreenshotSettings = { ...(config.screenshot ?? defaultScreenshot) };

  return {
    calls: () => log(),
    async saveStatus(id) {
      record("saveStatus:" + id);
      fail("status");
      return copyStatus(statuses[String(id)] ?? emptyStatus);
    },
    async saveSnapshot(id) {
      record("saveSnapshot:" + id);
      fail("snapshot");
      const after = config.statusAfterSnapshot?.[String(id)];
      if (after) statuses[String(id)] = copyStatus(after);
      return (
        config.snapshot?.[String(id)] ?? {
          id: "snap-" + id,
          device: "PC",
          created_unix_ms: 1_700_000_000_000,
        }
      );
    },
    async saveVersions(id, source) {
      record("saveVersions:" + id + ":" + source);
      fail("versions");
      return (config.versions?.[String(id)]?.[source] ?? []).map((version) => ({ ...version }));
    },
    async saveRestoreLaunch(id, selection) {
      record("saveRestoreLaunch:" + id + ":" + selection.source + ":" + selection.version);
      fail("restore");
    },
    async saveLegacyFolder(id, folder) {
      record("saveLegacyFolder:" + id + ":" + folder);
      fail("legacy");
      const after = config.statusAfterLegacy?.[String(id)];
      if (after) statuses[String(id)] = copyStatus(after);
      const sync: DriveSync = { warnings: config.legacyWarnings?.[String(id)] ?? [] };
      return sync;
    },
    async driveSettings() {
      record("driveSettings");
      fail("driveSettings");
      return { ...drive };
    },
    async driveConfigure(root) {
      record("driveConfigure:" + (root === null ? "null" : root));
      fail("driveConfigure");
      drive = { root, confirmed: true, candidate: drive.candidate ?? null };
      return { warnings: config.driveConfigureWarnings ?? [] };
    },
    async driveSync() {
      record("driveSync");
      fail("driveSync");
      for (const [id, status] of Object.entries(config.statusAfterSync ?? {})) {
        statuses[id] = copyStatus(status);
      }
      return { warnings: config.driveSyncWarnings ?? [] };
    },
    async linkGame(source, target, choice) {
      record("linkGame:" + source + ":" + target + ":" + (choice === null ? "null" : choice));
      fail("link");
      return { warnings: config.linkWarnings ?? [] };
    },
    async screenshotSettings() {
      record("screenshotSettings");
      fail("screenshotSettings");
      return { ...screenshot };
    },
    async saveScreenshotSettings(settings) {
      record(
        "saveScreenshotSettings:" +
          settings.enabled +
          ":" +
          settings.key +
          ":" +
          settings.ctrl +
          ":" +
          settings.alt +
          ":" +
          settings.shift +
          ":" +
          settings.root +
          ":" +
          settings.sound,
      );
      fail("saveScreenshot");
      screenshot = { ...settings };
    },
    async openScreenshots(id) {
      record("openScreenshots:" + id);
      fail("openScreenshots");
    },
    async choosePath(kind) {
      record("choosePath:" + kind);
      fail("choosePath");
      return config.paths?.[kind] ?? null;
    },
  };
}
