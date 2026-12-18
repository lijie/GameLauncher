import { signal } from "nsh";

/** Open modal dialogs; an automatic update restart waits until none is open. */
const dialogs = signal(0);
/** Library or launch operations under way; an update restart waits for them too. */
const busy = signal<Record<string, boolean>>({});

/** Records a mounted dialog. */
export function dialogOpened(): void {
  dialogs.update((count) => count + 1);
}

/** Records a dialog that closed. */
export function dialogClosed(): void {
  dialogs.update((count) => Math.max(0, count - 1));
}

/** Marks `key`'s operation as running or finished. */
export function setActivity(key: string, active: boolean): void {
  busy.update((map) => {
    if (Boolean(map[key]) === active) return map;
    return { ...map, [key]: active };
  });
}

/** Whether a dialog is open or an operation is running: the updater must not restart now. */
export function appIsBusy(): boolean {
  return dialogs() > 0 || Object.values(busy()).some(Boolean);
}
