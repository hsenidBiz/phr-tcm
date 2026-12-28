// For an editor that closes when the environment changes: while it has
// something unsaved, an assistant cannot switch the environment under it.
// Say `true` only for what would be lost, never merely for being open.

import { useEffect } from "react";
import { holdUnsavedWork } from "../lib/unsavedWork";

export function useHoldsUnsavedWork(unsaved: boolean): void {
  useEffect(() => (unsaved ? holdUnsavedWork() : undefined), [unsaved]);
}
