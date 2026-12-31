// Reads a query again when an Auto Test script changes anywhere in the app. A
// change made while no screen showing it was open is remembered: the answers
// are kept, so the next screen to open reads them again.

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { events } from "../../bindings";

/** By query key: how many screens show it, and whether a script changed
 * while none did. Watched from the first screen on, which is when there is
 * first anything kept. */
const watched = new Map<string, { mounted: number; stale: boolean }>();
let awayWatch: Promise<unknown> | null = null;
function watchWhileAway() {
  if (awayWatch) return;
  awayWatch = events.autorunScriptsChanged
    .listen(() => {
      for (const w of watched.values()) if (w.mounted === 0) w.stale = true;
    })
    .catch(() => {
      awayWatch = null;
    });
}

export function useReadAgainOnScripts(key: string): void {
  const qc = useQueryClient();
  useEffect(() => {
    const w = watched.get(key) ?? { mounted: 0, stale: false };
    watched.set(key, w);
    w.mounted += 1;
    watchWhileAway();
    const again = () => void qc.invalidateQueries({ queryKey: [key] });
    if (w.stale) {
      w.stale = false;
      again();
    }
    const un = events.autorunScriptsChanged.listen(again);
    return () => {
      w.mounted -= 1;
      un.then((f) => f()).catch(() => {});
    };
  }, [qc, key]);
}
