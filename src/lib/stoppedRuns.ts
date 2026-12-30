// The new Playwright repo's stopped runs whose clean-up may still be to do,
// per folder and environment: run ids only, newest first. The command for one
// is never kept: Rust writes it when it is shown (`pwCleanupCommand`).
//
// An entry goes when the person says Done, or when the run turns out to have
// ended with a report (the Stop came too late).

import { useSyncExternalStore } from "react";
import { CACHE, cacheKeys, cacheRead, cacheRemove, cacheWrite } from "./cache";

export const MAX_STOPPED = 20;
const NONE: string[] = [];
/** A list the cache would not take (demo mode writes nothing). */
const unsaved = new Map<string, string[]>();
/** Said Done: a run's end that arrives afterwards does not bring it back. */
const dismissed = new Set<string>();
const listeners = new Set<() => void>();

const read = (key: string) => cacheRead<string[]>(key, CACHE.picks.ttlMs) ?? unsaved.get(key) ?? NONE;

function save(key: string, runs: string[]) {
  unsaved.delete(key);
  if (runs.length === 0) cacheRemove(key);
  else {
    cacheWrite(key, runs);
    if (cacheRead<string[]>(key, CACHE.picks.ttlMs) !== runs) unsaved.set(key, runs);
  }
  for (const l of listeners) l();
}

export function addStoppedRun(clone: string, env: string, runId: string) {
  const key = cacheKeys.pwStopped(clone, env);
  const runs = read(key);
  if (dismissed.has(runId) || runs.includes(runId)) return;
  save(key, [runId, ...runs].slice(0, MAX_STOPPED));
}

export function removeStoppedRun(clone: string, env: string, runId: string) {
  const key = cacheKeys.pwStopped(clone, env);
  const runs = read(key);
  if (runs.includes(runId)) save(key, runs.filter((r) => r !== runId));
}

export function dismissStoppedRun(clone: string, env: string, runId: string) {
  dismissed.add(runId);
  removeStoppedRun(clone, env, runId);
}

function subscribe(cb: () => void): () => void {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}

export function useStoppedRuns(clone: string, env: string): string[] {
  return useSyncExternalStore(subscribe, () => read(cacheKeys.pwStopped(clone, env)));
}

/** Test hook: forget what is held outside the cache, as a restart would. */
export function resetStoppedRunsForTests() {
  unsaved.clear();
  dismissed.clear();
}
