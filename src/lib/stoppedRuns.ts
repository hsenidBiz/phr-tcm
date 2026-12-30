// The new Playwright repo's runs whose clean-up may still be to do, per folder
// and environment: run ids only, newest first. The command for one is never
// kept: Rust writes it when it is shown (`pwCleanupCommand`).
//
// A run is added as soon as it starts, since one cut off by closing the app
// never says so. An entry goes when the run ends by itself with an exit code,
// when it turns out to have a report, or when the person says Done. The Runner
// does not show the run going now.

import { useSyncExternalStore } from "react";
import { cacheFlushNow, cacheKeys, cacheRead, cacheRemove, cacheWrite } from "./cache";

export const MAX_STOPPED = 20;
const NONE: string[] = [];
/** A list the cache would not take (demo mode writes nothing). */
const unsaved = new Map<string, string[]>();
/** Said Done: a run's end that arrives afterwards does not bring it back. */
const dismissed = new Set<string>();
/** Known to have been stopped, so shown even before its end arrives. */
const cut = new Set<string>();
const listeners = new Set<() => void>();

const read = (key: string) => cacheRead<string[]>(key, Infinity) ?? unsaved.get(key) ?? NONE;

function save(key: string, runs: string[]) {
  unsaved.delete(key);
  if (runs.length === 0) cacheRemove(key);
  else {
    cacheWrite(key, runs);
    if (cacheRead<string[]>(key, Infinity) !== runs) unsaved.set(key, runs);
  }
  cacheFlushNow();
  for (const l of listeners) l();
}

function keep(clone: string, env: string, runId: string, max: number) {
  const key = cacheKeys.pwStopped(clone, env);
  const runs = read(key);
  if (dismissed.has(runId)) return;
  save(key, (runs.includes(runId) ? [...runs] : [runId, ...runs]).slice(0, max));
}

/** A run that has just started. One over the cap: it must not push out one
 * still to be done, since it may well end by itself. */
export function addStartedRun(clone: string, env: string, runId: string) {
  keep(clone, env, runId, MAX_STOPPED + 1);
}

/** A run that was stopped, or ended without an exit code. */
export function addStoppedRun(clone: string, env: string, runId: string) {
  cut.add(runId);
  keep(clone, env, runId, MAX_STOPPED);
}

export const wasStopped = (runId: string) => cut.has(runId);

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
  cut.clear();
}
