import { expect, test } from "nsh/test";
import { appIsBusy, dialogClosed, dialogOpened, setActivity } from "./activity";

test("dialogs and running operations keep the app busy until they finish", () => {
  expect(appIsBusy()).toBe(false);
  dialogOpened();
  expect(appIsBusy()).toBe(true);
  dialogOpened();
  dialogClosed();
  expect(appIsBusy()).toBe(true);
  dialogClosed();
  expect(appIsBusy()).toBe(false);
  dialogClosed();
  expect(appIsBusy()).toBe(false);

  setActivity("library-load", true);
  expect(appIsBusy()).toBe(true);
  setActivity("library-load", true);
  setActivity("library-load", false);
  expect(appIsBusy()).toBe(false);
});
