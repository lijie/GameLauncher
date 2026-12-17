import { expect, test } from "nsh/test";
import { createUpdatesApi, type UpdatesClient, type UpdateStart } from "./updates-api";

test("the updates API forwards each command to the matching client method", async () => {
  const calls: string[] = [];
  const started: UpdateStart = { version: "0.4.0", enabled: true, result: "updated" };
  const client = {
    updateStart: async () => {
      calls.push("updateStart");
      return started;
    },
    checkUpdate: async () => {
      calls.push("checkUpdate");
      return "0.5.0";
    },
    updateProgress: () => {
      calls.push("updateProgress");
      return 42;
    },
    installUpdate: () => {
      calls.push("installUpdate");
      return true;
    },
    releasePage: () => {
      calls.push("releasePage");
    },
  } as unknown as UpdatesClient;
  const api = createUpdatesApi(() => client);

  expect(await api.updateStart()).toEqual(started);
  expect(await api.checkUpdate()).toBe("0.5.0");
  expect(await api.updateProgress()).toBe(42);
  expect(await api.installUpdate()).toBe(true);
  await api.releasePage();

  expect(calls).toEqual([
    "updateStart",
    "checkUpdate",
    "updateProgress",
    "installUpdate",
    "releasePage",
  ]);
});
