// The case text "Case changed" compares, read from Azure DevOps. Each case is
// its own query, and every case asked for in the same moment is read in one
// call (as lib/scriptBatch does for scripts). Azure DevOps fails the whole
// call for one deleted case, so such a call is split in halves until the
// deleted one stands alone; its answer is null, kept until a Refresh.

import type { QueryClient } from "@tanstack/react-query";
import { commands, events, type TestCaseFull_Serialize } from "../../bindings";
import { describeAdoError } from "../../lib/ipc";
import { NEW_CASES_KEY } from "./newSyncRules";

/** How long a case's text is taken as read. */
const FRESH_MS = 10 * 60_000;

type Waiter = { resolve: (c: TestCaseFull_Serialize | null) => void; reject: (e: Error) => void };
type Batch = {
  org: string;
  moduleRef: string | null;
  preconditionsRef: string | null;
  waiting: Map<number, Waiter[]>;
};

let pending = new Map<string, Batch>();

async function read(batch: Batch, ids: number[]): Promise<void> {
  const each = (f: (w: Waiter, id: number) => void) => ids.forEach((id) => batch.waiting.get(id)?.forEach((w) => f(w, id)));
  try {
    const r = await commands.testCasesByIds(batch.org, ids, batch.moduleRef, batch.preconditionsRef);
    if (r.status === "ok") {
      const found = new Map(r.data.map((c) => [c.id, c]));
      each((w, id) => w.resolve(found.get(id) ?? null));
    } else if (r.error.kind !== "NotFound") {
      const why = describeAdoError(r.error);
      each((w) => w.reject(new Error(why)));
    } else if (ids.length === 1) {
      each((w) => w.resolve(null));
    } else {
      const half = Math.ceil(ids.length / 2);
      await Promise.all([read(batch, ids.slice(0, half)), read(batch, ids.slice(half))]);
    }
  } catch (e) {
    each((w) => w.reject(e instanceof Error ? e : new Error(String(e))));
  }
}

function flush() {
  const batches = pending;
  pending = new Map();
  for (const batch of batches.values()) void read(batch, [...batch.waiting.keys()]);
}

function load(
  org: string,
  id: number,
  moduleRef: string | null,
  preconditionsRef: string | null,
): Promise<TestCaseFull_Serialize | null> {
  return new Promise((resolve, reject) => {
    if (pending.size === 0) queueMicrotask(flush);
    const key = JSON.stringify([org, moduleRef, preconditionsRef]);
    const batch = pending.get(key) ?? { org, moduleRef, preconditionsRef, waiting: new Map<number, Waiter[]>() };
    pending.set(key, batch);
    batch.waiting.set(id, [...(batch.waiting.get(id) ?? []), { resolve, reject }]);
  });
}

/** The query of one case's text. */
export function caseTextQuery(org: string, id: number, moduleRef: string | null, preconditionsRef: string | null) {
  return {
    queryKey: [NEW_CASES_KEY, org, moduleRef, preconditionsRef, id] as const,
    queryFn: () => load(org, id, moduleRef, preconditionsRef),
    staleTime: (q: { state: { data?: unknown } }) => (q.state.data === null ? Infinity : FRESH_MS),
    gcTime: Infinity,
    retry: false,
  };
}

/** Has these cases' text read again when next shown (all for an empty list). */
export function staleCaseText(qc: QueryClient, ids: number[]): void {
  void qc.invalidateQueries({
    predicate: (q) => q.queryKey[0] === NEW_CASES_KEY && (ids.length === 0 || ids.includes(q.queryKey[4] as number)),
  });
}

const watched = new WeakSet<QueryClient>();

/** A saved script may be written for a newer case than the one read: that
 * case, and only that one, is read again (every case when none is named).
 * Listened to once per app, so it holds while no screen is open. */
export function watchCaseText(qc: QueryClient): void {
  if (watched.has(qc)) return;
  watched.add(qc);
  events.autorunScriptsChanged
    .listen((e) => staleCaseText(qc, e.payload.case_ids))
    .catch(() => watched.delete(qc));
}
