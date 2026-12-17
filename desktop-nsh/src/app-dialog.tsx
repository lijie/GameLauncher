import { effect } from "nsh";
import { Dialog, type DialogProps } from "nsh/base";
import { dialogClosed, dialogOpened } from "./activity";

/** `nsh/base`'s Dialog, counted while mounted so the updater waits for open dialogs. */
export function AppDialog(props: DialogProps) {
  effect(() => {
    dialogOpened();
    return () => dialogClosed();
  });
  return <Dialog {...props} />;
}
