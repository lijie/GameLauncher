import { appInfo, openUrl } from "nsh";
import { nativeDesktop } from "./desktop-client";

/** What `updateStart` reports at launch: version, whether updates are enabled, and the last attempt. */
export interface UpdateStart {
  version: string;
  enabled: boolean;
  /** `""`, `"updated"` or `"failed"`. */
  result: string;
}

/** Where the release notes and downloads live. */
export const releaseUrl = "https://github.com/lijie/GameLauncher/releases";

/** The self-updater operations the about-and-updates page needs (commands arrive in ticket 10). */
export interface UpdatesApi {
  /** The version, whether updates are enabled, and the result of the previous install. */
  updateStart(): Promise<UpdateStart>;
  /** Checks for an update, returning the newer version or `null` when up to date. */
  checkUpdate(): Promise<string | null>;
  /** Download progress in percent (0 when unknown). */
  updateProgress(): Promise<number>;
  /** Starts the worker to install the prepared update; `false` while a game or another copy is running. */
  installUpdate(): Promise<boolean>;
  /** Opens the release page in the browser. */
  releasePage(): Promise<void>;
}

/** The shape the native `Desktop` gains for updates in ticket 10. */
export interface UpdatesClient {
  updateStart(): UpdateStart;
  checkUpdate(): Promise<string | null>;
  updateProgress(): number;
  installUpdate(): Promise<boolean>;
  releasePage(): void;
}

const unavailableUpdates: UpdatesClient = {
  updateStart: () => ({ version: appInfo().version ?? "", enabled: false, result: "" }),
  checkUpdate: async () => {
    throw new Error("当前构建未启用更新");
  },
  updateProgress: () => 0,
  installUpdate: async () => false,
  releasePage: () => {
    void openUrl(releaseUrl).catch(() => undefined);
  },
};

/** Maps each updates API call onto its desktop client method. */
export function createUpdatesApi(client: () => UpdatesClient): UpdatesApi {
  const desktop = () => client();
  return {
    updateStart: async () => desktop().updateStart(),
    checkUpdate: async () => desktop().checkUpdate(),
    updateProgress: async () => desktop().updateProgress(),
    installUpdate: async () => desktop().installUpdate(),
    releasePage: async () => {
      desktop().releasePage();
    },
  };
}

let native: UpdatesApi | null = null;

/**
 * The native updater once ticket 10 exports its commands on `Desktop`; until
 * then the page reports updates as disabled rather than failing.
 */
export function nativeUpdatesApi(): UpdatesApi {
  return (native ??= createUpdatesApi(() => {
    const desktop = nativeDesktop() as unknown as Partial<UpdatesClient>;
    return typeof desktop.updateStart === "function"
      ? (desktop as UpdatesClient)
      : unavailableUpdates;
  }));
}
