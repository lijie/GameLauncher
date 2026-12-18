import type {
  DriveSettings,
  DriveSync,
  InstallationChoice,
  PathKind,
  RestoreSelection,
  SaveSource,
  SaveStatus,
  SaveVersion,
  ScreenshotSettings,
} from "desktop-native";
import { nativeDesktop } from "./desktop-client";

export type {
  DriveSettings,
  DriveSync,
  InstallationChoice,
  PathKind,
  RestoreSelection,
  SaveSource,
  SaveStatus,
  SaveVersion,
  ScreenshotSettings,
};

/** The save, cloud drive and screenshot operations: the native `Desktop` in the app, a fake in tests. */
export interface SavesApi {
  saveStatus(id: number): Promise<SaveStatus>;
  saveSnapshot(id: number): Promise<SaveVersion>;
  saveVersions(id: number, source: SaveSource): Promise<SaveVersion[]>;
  saveRestoreLaunch(id: number, selection: RestoreSelection): Promise<void>;
  saveLegacyFolder(id: number, folder: string): Promise<DriveSync>;
  driveSettings(): Promise<DriveSettings>;
  driveConfigure(root: string | null): Promise<DriveSync>;
  driveSync(): Promise<DriveSync>;
  linkGame(source: number, target: number, choice: InstallationChoice | null): Promise<DriveSync>;
  screenshotSettings(): Promise<ScreenshotSettings>;
  saveScreenshotSettings(settings: ScreenshotSettings): Promise<void>;
  openScreenshots(id: number): Promise<void>;
  choosePath(kind: PathKind): Promise<string | null>;
}

/** The part of `Desktop` the saves API calls, so its mapping can be tested against a stand-in. */
export type SavesClient = Pick<
  ReturnType<typeof nativeDesktop>,
  | "saveStatus"
  | "saveSnapshot"
  | "saveVersions"
  | "saveRestoreLaunch"
  | "saveLegacyFolder"
  | "driveSettings"
  | "driveConfigure"
  | "driveSync"
  | "linkGame"
  | "screenshotSettings"
  | "saveScreenshotSettings"
  | "openScreenshots"
  | "choosePath"
>;

/** Maps each saves API call onto the native `Desktop` method with the same name. */
export function createSavesApi(client: () => SavesClient = nativeDesktop): SavesApi {
  const desktop = () => client();
  return {
    saveStatus: (id) => desktop().saveStatus(id),
    saveSnapshot: (id) => desktop().saveSnapshot(id),
    saveVersions: (id, source) => desktop().saveVersions(id, source),
    saveRestoreLaunch: (id, selection) => desktop().saveRestoreLaunch(id, selection),
    saveLegacyFolder: (id, folder) => desktop().saveLegacyFolder(id, folder),
    driveSettings: () => desktop().driveSettings(),
    driveConfigure: (root) => desktop().driveConfigure(root),
    driveSync: () => desktop().driveSync(),
    linkGame: (source, target, choice) => desktop().linkGame(source, target, choice),
    screenshotSettings: () => desktop().screenshotSettings(),
    saveScreenshotSettings: (settings) => desktop().saveScreenshotSettings(settings),
    openScreenshots: (id) => desktop().openScreenshots(id),
    choosePath: (kind) => desktop().choosePath(kind),
  };
}

let native: SavesApi | null = null;

/** The app's one native saves API; the library opens on its first call. */
export function nativeSavesApi(): SavesApi {
  return (native ??= createSavesApi());
}
