// A clear of a feature stops the file watches inside it (Rust tells us which). The
// Import Test Cases screen may not be on screen, so this works on what it persists:
// each affected PBI's watch list and queue draft. A watch goes, and so do the queue
// rows it owns that no other watch also owns, so a case moved to History cannot be
// uploaded afterwards.

import { loadDraftQueue, saveDraftQueue } from "../hooks/useQueue";
import { loadWatches, samePath, saveWatches, withoutFileCases, WATCH_KEY_PREFIX } from "./fileSync";

/** Drops every persisted watch on one of `paths`, with the queue rows it owns. */
export function dropStoppedWatches(paths: string[]): void {
  if (paths.length === 0) return;
  const scopes: { org: string; pbiId: number }[] = [];
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i);
    if (!key?.startsWith(WATCH_KEY_PREFIX)) continue;
    const scope = key.slice(WATCH_KEY_PREFIX.length);
    const slash = scope.lastIndexOf("/");
    const pbiId = Number(scope.slice(slash + 1));
    if (slash > 0 && Number.isInteger(pbiId)) scopes.push({ org: scope.slice(0, slash), pbiId });
  }
  for (const { org, pbiId } of scopes) {
    const list = loadWatches(org, pbiId);
    const gone = list.filter((w) => paths.some((p) => samePath(p, w.path)));
    if (gone.length === 0) continue;
    const kept = list.filter((w) => !gone.includes(w));
    saveWatches(org, pbiId, kept);
    const queue = loadDraftQueue(org, pbiId);
    saveDraftQueue(
      org,
      pbiId,
      withoutFileCases(queue, gone.flatMap((w) => w.snapshot), kept.map((w) => w.snapshot)),
    );
  }
}
