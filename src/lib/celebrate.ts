/** A tiny module-scope signal: the upload code calls `celebrate()` when every
 * test case in an upload went up, and anything that wants to mark the moment
 * (the Christmas scenery) subscribes with `onCelebrate`. With no listener a
 * call does nothing. */

const listeners = new Set<() => void>();

export function celebrate(): void {
  for (const fn of [...listeners]) fn();
}

/** Calls `fn` on every `celebrate()`; returns the unsubscribe function. */
export function onCelebrate(fn: () => void): () => void {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}
