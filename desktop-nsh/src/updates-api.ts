import { nativeDesktop } from "./desktop-client";

/** What `updateStart` reports at launch: version, whether updates are enabled, and the last attempt. */
export interface UpdateStart {
  version: string;
  enabled: boolean;
  /** `""`, `"updated"` or `"failed"`. */
  result: string;
}

/** The self-updater operations the about-and-updates page needs. */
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

/** The shape the native `Desktop` exposes for updates. */
export interface UpdatesClient {
  updateStart(): Promise<UpdateStart>;
  checkUpdate(): Promise<string | null>;
  updateProgress(): number;
  installUpdate(): boolean;
  releasePage(): void;
}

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

/** The app's one native updater API, on the `Desktop` class. */
export function nativeUpdatesApi(): UpdatesApi {
  return (native ??= createUpdatesApi(() => nativeDesktop()));
}
