import type { FakeCheatsConfig } from "./fake-cheats";
import type { FakeCoversConfig } from "./fake-covers";
import type { FakeLibraryConfig } from "./fake-library";
import type { FakeReferenceConfig } from "./fake-reference";
import type { FakeSavesConfig } from "./fake-saves";
import type { FakeUpdatesConfig } from "./fake-updates";

/** The fake cores the acceptance harness runs the whole shell against. */
export interface AcceptanceConfig {
  library?: FakeLibraryConfig;
  cheats?: FakeCheatsConfig;
  saves?: FakeSavesConfig;
  covers?: FakeCoversConfig;
  updates?: FakeUpdatesConfig;
  reference?: FakeReferenceConfig;
}

/** The `host.params` the acceptance harness reads. */
export interface AcceptanceParams {
  acceptanceLibrary: FakeLibraryConfig;
  acceptanceCheats: FakeCheatsConfig;
  acceptanceSaves: FakeSavesConfig;
  acceptanceCovers: FakeCoversConfig;
  acceptanceUpdates: FakeUpdatesConfig;
  acceptanceReference: FakeReferenceConfig;
}

/** Packs an acceptance config into the harness's launch parameters. */
export function acceptanceParams(config: AcceptanceConfig): Record<string, unknown> {
  return {
    acceptanceLibrary: config.library ?? {},
    acceptanceCheats: config.cheats ?? {},
    acceptanceSaves: config.saves ?? {},
    acceptanceCovers: config.covers ?? {},
    acceptanceUpdates: config.updates ?? {},
    acceptanceReference: config.reference ?? {},
  };
}
