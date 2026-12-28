// How many editors on screen hold work that is not saved and that a switch of
// environment would close. Rust is told only whether there is any, so that an
// assistant's switch is refused while there is (`set_unsaved_work`). The
// person's own switch never asks.

import { commands } from "../bindings";
import { logUi } from "./uiLog";

let holders = 0;
/** The sends, one after another: Rust must hear them in the order they were made. */
let sending: Promise<unknown> = Promise.resolve();

function tell(open: boolean): void {
  sending = sending
    .then(() => commands.setUnsavedWork(open))
    .catch((e) => logUi(`unsaved work (${open}) was not passed on: ${e instanceof Error ? e.message : String(e)}`));
}

/** One editor has unsaved work. Returns its release. */
export function holdUnsavedWork(): () => void {
  if (holders++ === 0) tell(true);
  let released = false;
  return () => {
    if (released) return;
    released = true;
    if (--holders === 0) tell(false);
  };
}

/** Whether any editor holds. For tests. */
export function unsavedWorkHeld(): boolean {
  return holders > 0;
}

/** Said when the main window starts: what a window before a reload held went
 * with it. */
export function clearUnsavedWorkAtStart(): void {
  tell(false);
}
