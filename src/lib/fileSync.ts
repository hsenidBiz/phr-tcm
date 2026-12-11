// Live-sync for an imported JSON file: an assistant edits the file on
// disk, the app folds the edit into the queue and says what moved.
//
// The rule this module exists to enforce: the file only owns the cases it
// put there. A case typed in Manual Entry is never removed because the
// file doesn't mention it, and a case the file dropped is only removed if
// the file is where it came from. Everything is compared against the last
// snapshot parsed from that same file.

import type { TestCase } from "../bindings";
import { sameStep, type StepDiff } from "./caseDiff";

/** Identity across re-parses. A kept work-item id is exact; without one
 * the title is the only stable handle we have, so renaming an id-less case
 * reads as a remove plus an add. That is honest - the app cannot tell a
 * rename from a swap - and the report shows both halves. */
export function caseKey(c: TestCase): string {
  return c.update_id != null ? `id:${c.update_id}` : `t:${c.title.trim().toLowerCase()}`;
}

/** Identity WITHIN one list, so repeats of the same title stay distinct.
 *
 * `caseKey` alone is not unique: two new cases in a file can legitimately
 * share a title, and every map and set built from it then held one entry for
 * both. The second case never reached the queue, and on a later edit a
 * single file case was written over two different queue rows - two distinct
 * test cases became the same object, so creating them wrote the same case to
 * Azure DevOps twice.
 *
 * The suffix counts occurrences in order, so the Nth "Login works" in the
 * file lines up with the Nth in the queue. That is a heuristic, not a fact -
 * the app cannot tell two same-titled cases apart - but it is stable, and it
 * never loses one. */
export function keysFor(list: TestCase[]): string[] {
  const seen = new Map<string, number>();
  return list.map((c) => {
    const base = caseKey(c);
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    return n === 1 ? base : `${base}#${n}`;
  });
}

// Two separators, and both are load-bearing. The between-steps one was
// a RAW control byte, which is invisible in a diff and reads as an empty
// join - so it gets written as an escape. Without it, splitting a step
// mid-word gives the same signature as the unsplit pair, and the edit
// reports as no change at all.
const stepsSig = (c: TestCase) =>
  c.steps
    .map((s) => `${s.action}\u0000${s.expected}${s.shared != null ? `\u0002${s.shared}` : ""}`)
    .join("\u0001");

/** Step files by NAME, one line per step that has any - what a file edit
 * is compared and reported on. A path swapped for the id it became (an
 * upload's stamp) keeps its name, so that is not a change; a file added,
 * removed or moved to another step is. Never a path or an id. */
function filesText(c: TestCase): string {
  const lines: string[] = [];
  c.steps.forEach((s, i) => {
    const names = (s.attachments ?? []).map((a) => a.name).sort();
    if (names.length) lines.push(`Step ${i + 1}: ${names.join(", ")}`);
  });
  const gone = c.removed_attachments?.length ?? 0;
  if (gone) lines.push(`${gone} to remove`);
  return lines.join("; ");
}

/** One field that differs, with both sides - the report renders the actual
 * words that changed, not just the field's name. Knowing "Title changed"
 * still means opening the file to find out what it changed to. */
export type FieldChange = { name: string; old: string; new: string };

/** What differs between two versions of the same case, field by field.
 * Steps are reported separately by `changedSteps` - they are a list, and
 * "Steps (4)" was the least useful line in the whole report. */
export function changedFields(before: TestCase, after: TestCase): FieldChange[] {
  const out: FieldChange[] = [];
  const push = (name: string, o: string, n: string) => {
    if (o.trim() !== n.trim()) out.push({ name, old: o, new: n });
  };
  push("Title", before.title, after.title);
  push("Tags", before.tags, after.tags);
  push("Automation status", before.automation_status, after.automation_status);
  push(
    "Priority",
    before.priority == null ? "" : String(before.priority),
    after.priority == null ? "" : String(after.priority),
  );
  push("Module", before.module_value, after.module_value);
  push("Preconditions", before.preconditions, after.preconditions);
  // Both app-only notes round-trip through the JSON, so an assistant can
  // edit either even though neither reaches Azure DevOps. Reviewer notes
  // especially: an assistant filling them in IS the change worth seeing.
  push("Comment", before.comment ?? "", after.comment ?? "");
  push("Reviewer notes", before.reviewer_notes ?? "", after.reviewer_notes ?? "");
  push("Area", before.area ?? "", after.area ?? "");
  push("Step files", filesText(before), filesText(after));
  if ((before.update_id ?? null) !== (after.update_id ?? null)) {
    out.push({
      name: "Work item id",
      old: before.update_id == null ? "" : String(before.update_id),
      new: after.update_id == null ? "" : String(after.update_id),
    });
  }
  return out;
}

/** Step-by-step difference, in the shape the review gate already renders
 * (`StepDiffLines`) - so a file edit and a pending update are read the
 * same way instead of in two invented formats. */
export function changedSteps(before: TestCase, after: TestCase): StepDiff[] {
  if (stepsSig(before) === stepsSig(after)) return [];
  const out: StepDiff[] = [];
  const max = Math.max(before.steps.length, after.steps.length);
  for (let i = 0; i < max; i++) {
    const o = before.steps[i];
    const n = after.steps[i];
    if (n && !o) out.push({ index: i, kind: "added", new: n });
    else if (!n && o) out.push({ index: i, kind: "removed", old: o });
    else if (o && n && !sameStep(o, n)) {
      out.push({ index: i, kind: "changed", old: o, new: n });
    }
  }
  return out;
}

/** The same case, field for field and step for step. */
function sameCase(a: TestCase, b: TestCase): boolean {
  return changedFields(a, b).length === 0 && stepsSig(a) === stepsSig(b);
}

/** Which queue rows a file put there: for each row, a key identifying that
 * ownership, or null for a row this file does not own. Usually the key the
 * case has in the FILE's own list (repeats numbered over the file); for the
 * id write-back pass below it is the row's own `id:` key instead, since
 * that snapshot entry has no id yet to number.
 *
 * Numbering repeats over the whole queue let a hand-typed "Login" that sat
 * first take the key of the file's "Login": the file's edits then landed on
 * the hand-typed case, and dropping it from the file removed the wrong row.
 * So the file's cases claim rows instead, per identity - title matching is
 * a best-effort heuristic, not a fact the app can verify, so this is the
 * closest it can get: first the rows that still match a file case exactly,
 * then an id-stamped row whose id the snapshot doesn't know yet, then the
 * rest in queue order. A row nothing claims belongs to no file.
 *
 * `taken` marks rows another file already claimed; they are skipped. */
export function fileOwnedKeys(
  queue: TestCase[],
  snapshot: TestCase[],
  taken?: boolean[],
): (string | null)[] {
  return claimRows(queue, snapshot, taken).map((c) => c?.key ?? null);
}

/** One row's claim on a snapshot entry: the ownership key, and which entry
 * (`slot`, its index in the snapshot). */
type Claim = { key: string; slot: number };

/** `fileOwnedKeys`' pairing, keeping the snapshot index each row claimed. */
function claimRows(queue: TestCase[], snapshot: TestCase[], taken?: boolean[]): (Claim | null)[] {
  const snapKeys = keysFor(snapshot);
  const open = new Map<string, { key: string; c: TestCase; slot: number }[]>();
  snapshot.forEach((c, i) => {
    const base = caseKey(c);
    const entry = { key: snapKeys[i], c, slot: i };
    const list = open.get(base);
    if (list) list.push(entry);
    else open.set(base, [entry]);
  });
  const out: (Claim | null)[] = queue.map(() => null);
  const free = (i: number) => out[i] == null && !taken?.[i];
  // Exact matches first: an untouched file case is its own best evidence.
  queue.forEach((c, i) => {
    if (!free(i)) return;
    const list = open.get(caseKey(c));
    if (!list) return;
    const j = list.findIndex((o) => sameCase(o.c, c));
    if (j === -1) return;
    out[i] = { key: list[j].key, slot: list[j].slot };
    list.splice(j, 1);
  });
  // An id-stamped row whose id isn't in the snapshot yet (the post-upload
  // write-back racing a stale snapshot) claims the file's matching entry
  // next, before an unrelated id-less row gets to just by coming earlier in
  // the queue - an id is exact evidence once it exists, and outranks a
  // title match even one that hasn't caught up yet.
  //
  // Still an exact match, not a title guess: two files can share a title
  // while disagreeing on everything else, and the id-less snapshot has no
  // id of its own to rule the wrong one out by. So this only claims a
  // snapshot entry that is the same case in every field EXCEPT the id -
  // the same `sameCase` pass 1 uses, just with the id set aside first. A
  // row that was also edited since the snapshot stays unowned, same as
  // before this pass existed.
  queue.forEach((c, i) => {
    if (!free(i)) return;
    if (c.update_id == null) return;
    const idKey = caseKey(c);
    if (open.has(idKey)) return; // the id IS in the snapshot; the next pass handles it
    const withoutId = { ...c, update_id: null };
    const list = open.get(caseKey(withoutId));
    if (!list) return;
    const j = list.findIndex((o) => sameCase(o.c, withoutId));
    if (j === -1) return;
    out[i] = { key: idKey, slot: list[j].slot };
    list.splice(j, 1);
  });
  // Then rows edited in the app, in order.
  queue.forEach((c, i) => {
    if (!free(i)) return;
    const claim = open.get(caseKey(c))?.shift();
    if (claim) out[i] = { key: claim.key, slot: claim.slot };
  });
  return out;
}

export type SyncChange = {
  kind: "added" | "changed" | "removed";
  key: string;
  title: string;
  /** Populated for "changed" only. */
  fields: FieldChange[];
  /** Populated for "changed" only. */
  steps: StepDiff[];
  /** The whole case, so the report can show it the way the review list
   * does - in order, start to finish.
   *
   * The diff alone answers "what moved"; it cannot answer "what was step 3
   * again", and on a case where step 4 only makes sense after step 3 that
   * is the question a reviewer actually has. Held on the change rather than
   * looked up in the queue later so the report stays a true snapshot of the
   * moment the file landed.
   *
   * For a removed case this is the case as it was before it went. */
  full: TestCase;
};

/** The row-sized version of a "changed" entry: which fields moved and how
 * many steps, e.g. "Title, 2 steps changed". */
export function fileChangeSummary(c: SyncChange): string {
  const parts = c.fields.map((f) => f.name);
  if (c.steps.length) parts.push(`${c.steps.length} step${c.steps.length === 1 ? "" : "s"}`);
  return `${parts.join(", ")} changed`;
}

export type SyncResult = {
  queue: TestCase[];
  changes: SyncChange[];
  /** The snapshot to compare the NEXT edit against. */
  snapshot: TestCase[];
};

/**
 * Fold a fresh parse of the watched file into the queue.
 *
 * @param queue current queue (may contain cases the file knows nothing about)
 * @param prev  the snapshot parsed from this file last time
 * @param next  the fresh parse
 *
 * "changed" is measured queue-vs-file, not prev-vs-next, so the report
 * names what the user will actually see move - including a field they
 * edited in-app that the file has now overwritten.
 */
export function syncFromFile(queue: TestCase[], prev: TestCase[], next: TestCase[]): SyncResult {
  // Occurrence-aware throughout: two cases sharing a title are two cases.
  const nextKeys = keysFor(next);
  const nextBy = new Map(next.map((c, i) => [nextKeys[i], c]));
  const changes: SyncChange[] = [];

  // Drop only what this file previously contributed and has now dropped.
  const prevKeys = keysFor(prev);
  const gone = new Set(prevKeys.filter((k) => !nextBy.has(k)));

  // Only the rows this file owns are keyed against it; a hand-typed row
  // that shares a title is left alone. One exception: a row carrying a work
  // item id is matched by that id even when the snapshot predates it (the
  // id write-back after an upload) - an id is exact, never a guess.
  const owned = fileOwnedKeys(queue, prev);
  const queueKeys = owned.map((k, i) => k ?? (queue[i].update_id != null ? caseKey(queue[i]) : null));
  const keptKeys: (string | null)[] = [];
  const kept = queue.filter((c, i) => {
    const k = owned[i];
    if (k == null || !gone.has(k)) {
      keptKeys.push(queueKeys[i]);
      return true;
    }
    changes.push({ kind: "removed", key: k, title: c.title, fields: [], steps: [], full: c });
    return false;
  });

  // Replace in place: the queue keeps its order so the list doesn't
  // reshuffle under someone mid-review. Each file case is consumed at most
  // once, so one entry can never be written over two different queue rows.
  const unclaimed = new Map(nextBy);
  const present = new Set<string>();
  const synced = kept.map((c, i) => {
    const k = keptKeys[i];
    if (k == null) return c; // not this file's row
    present.add(k);
    const fresh = unclaimed.get(k);
    if (!fresh) return c;
    unclaimed.delete(k);
    const fields = changedFields(c, fresh);
    const stepDiffs = changedSteps(c, fresh);
    // BOTH, or a steps-only edit is thrown away. This guard used to read
    // `fields.length === 0` alone, which was correct only while
    // changedFields folded a "Steps (1 -> 2)" entry into the field list;
    // the moment steps moved out into their own diff, an edit that
    // touched nothing but the steps stopped being applied at all.
    if (fields.length === 0 && stepDiffs.length === 0) return c;
    changes.push({ kind: "changed", key: k, title: fresh.title, fields, steps: stepDiffs, full: fresh });
    return fresh;
  });

  // Genuinely new cases land at the end, in file order.
  next.forEach((c, i) => {
    const k = nextKeys[i];
    if (present.has(k)) return;
    present.add(k);
    synced.push(c);
    changes.push({ kind: "added", key: k, title: c.title, fields: [], steps: [], full: c });
  });

  return { queue: synced, changes, snapshot: next };
}

export function countBy(changes: SyncChange[], kind: SyncChange["kind"]): number {
  return changes.filter((c) => c.kind === kind).length;
}

/** What the app remembers about the file it is watching, per PBI. */
export type WatchedFile = {
  path: string;
  /** Fingerprint of the contents last folded in. */
  stamp: string;
  /** The cases that fingerprint parsed to. */
  snapshot: TestCase[];
  /** The file's comment about this set as a whole. Lives in the file's
   * top-level `comments`, so it travels with the file; kept here so the
   * panel can show it without re-reading on every render. Absent in
   * entries written before general comments existed. */
  comment?: string;
  /** The file's `specs` list - spec files (paths, relative to the file or
   * absolute) and wiki URLs shown beside the cases in the browser review
   * page. Lives in the file's top-level `specs`, so it travels with it.
   * Absent in entries written before specs existed. */
  specs?: string[];
};

/** Replace one file's remembered fields, leaving the rest of the list (and
 * the other files) untouched. */
export function patchWatch(
  list: WatchedFile[],
  path: string,
  fields: Partial<WatchedFile>,
): WatchedFile[] {
  return list.map((w) => (w.path === path ? { ...w, ...fields } : w));
}

export const WATCH_KEY_PREFIX = "tcm-v2-watch:";
const watchKey = (org: string, pbiId: number) => `${WATCH_KEY_PREFIX}${org}/${pbiId}`;

/** Two spellings of the same file. Windows paths compare case-insensitively
 * and either separator reaches us (the picker, a recent-imports entry, a
 * path the copy command returned), so a plain `===` would miss a watch that
 * is genuinely on the same file. */
export const samePath = (a: string, b: string) =>
  a.replace(/\//g, "\\").toLowerCase() === b.replace(/\//g, "\\").toLowerCase();

/** Every file being followed for this PBI. A queue is often assembled from
 * several JSON files - one per feature - and each is tracked separately so
 * one can be dropped without disturbing the rest. */
/** An entry this code can actually use, rather than one it was told to
 * assume. The cast that used to stand here trusted whatever was in
 * storage, and this shape has already changed once (see `comment`) - a
 * half-written or older entry got as far as `snapshot.map(...)` and threw
 * mid-render, taking the Import screen with it. */
function isWatchedFile(v: unknown): v is WatchedFile {
  if (!v || typeof v !== "object") return false;
  const w = v as Partial<WatchedFile>;
  return (
    typeof w.path === "string" &&
    w.path.length > 0 &&
    typeof w.stamp === "string" &&
    Array.isArray(w.snapshot) &&
    (w.comment === undefined || typeof w.comment === "string") &&
    (w.specs === undefined || Array.isArray(w.specs))
  );
}

export function loadWatches(org: string, pbiId: number): WatchedFile[] {
  try {
    const raw = localStorage.getItem(watchKey(org, pbiId));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    // Tolerate the single-object shape written before multi-file support.
    const list = Array.isArray(parsed) ? parsed : [parsed];
    // Dropping a bad entry costs the user one "watch this file again";
    // keeping it costs them the screen.
    return list.filter(isWatchedFile);
  } catch {
    return [];
  }
}

export function saveWatches(org: string, pbiId: number, list: WatchedFile[]): void {
  try {
    if (list.length > 0) localStorage.setItem(watchKey(org, pbiId), JSON.stringify(list));
    else localStorage.removeItem(watchKey(org, pbiId));
  } catch {
    // storage unavailable -> watching is session-only
  }
}

/** Add or replace one file's entry, preserving the order files were added
 * so the list doesn't reshuffle when a file changes. */
export function upsertWatch(list: WatchedFile[], w: WatchedFile): WatchedFile[] {
  const i = list.findIndex((x) => x.path === w.path);
  if (i === -1) return [...list, w];
  const next = [...list];
  next[i] = w;
  return next;
}

/** The queue with everything a given file contributed taken out. Used when
 * a watch is dropped and the user says yes to removing its cases. Cases
 * that came from elsewhere - typed by hand, or owned by another watched
 * file - are left alone: the other files claim their rows first. */
export function withoutFileCases(
  queue: TestCase[],
  snapshot: TestCase[],
  otherSnapshots: TestCase[][],
): TestCase[] {
  const taken = queue.map(() => false);
  for (const other of otherSnapshots) {
    fileOwnedKeys(queue, other, taken).forEach((k, i) => {
      if (k != null) taken[i] = true;
    });
  }
  const mine = fileOwnedKeys(queue, snapshot, taken);
  return queue.filter((_, i) => mine[i] == null);
}

/** Which file each queued case came from, and which of that file's id-less
 * entries with its title it is (1 = the first in the file), aligned with
 * `queue`. Path "" and occurrence null for a case typed by hand.
 *
 * A comment or an edit is written back into the file that put the case
 * there, so this decides where it lands. Files claim rows in the order they
 * were imported, so when two files hold the same title the first keeps the
 * row both match, and the second claims the next same-titled row if there
 * is one - the same claiming `withoutFileCases` and `syncFromFile` use. The
 * occurrence travels with the write (`DraftEdit.occurrence`), so Rust writes
 * to the entry this pairing chose, not to whichever comes first in queue
 * order. */
export type FileOwner = { path: string; occurrence: number | null };

export function fileOwners(queue: TestCase[], watches: WatchedFile[]): FileOwner[] {
  const out: FileOwner[] = queue.map(() => ({ path: "", occurrence: null }));
  const taken = queue.map(() => false);
  for (const w of watches) {
    claimRows(queue, w.snapshot, taken).forEach((c, i) => {
      if (c == null) return;
      out[i] = { path: w.path, occurrence: occurrenceIn(w.snapshot, c.slot) };
      taken[i] = true;
    });
  }
  return out;
}

/** 1-based: which of the snapshot's id-less entries titled like `slot`'s
 * this one is, compared the way Rust compares them (trimmed, lowercased).
 * Null for an entry that has an id - Rust finds that one by its id. */
function occurrenceIn(snapshot: TestCase[], slot: number): number | null {
  const at = snapshot[slot];
  if (!at || at.update_id != null) return null;
  const want = at.title.trim().toLowerCase();
  let n = 0;
  for (let k = 0; k <= slot; k++) {
    if (snapshot[k].update_id == null && snapshot[k].title.trim().toLowerCase() === want) n += 1;
  }
  return n;
}

/** The file each queued case came from, aligned with `queue`; empty for a
 * case that was typed by hand and belongs to no file. */
export function ownerPaths(queue: TestCase[], watches: WatchedFile[]): string[] {
  return fileOwners(queue, watches).map((o) => o.path);
}

/** Trailing path segment, for the "watching X" line. */
export function fileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** What to say when a watched file lands while the app is behind another
 * window. The counts, not the titles: this is a notification, and the
 * change report inside the app carries the detail. */
export function syncNotification(
  file: string,
  changes: SyncChange[],
  /** True when the sync landed in an empty queue - a load, not an edit;
   * "157 added" would misread as 157 test cases created. */
  intoEmpty = false,
): { title: string; body: string } {
  const added = countBy(changes, "added");
  const changed = countBy(changes, "changed");
  const removed = countBy(changes, "removed");
  if (intoEmpty && added === changes.length && changes.length > 0) {
    return {
      title: `${file} was loaded`,
      body: `${added} case${added === 1 ? "" : "s"} loaded into the queue.`,
    };
  }
  const parts: string[] = [];
  if (added) parts.push(`${added} added`);
  if (changed) parts.push(`${changed} changed`);
  if (removed) parts.push(`${removed} removed`);
  return {
    title: `${file} was updated`,
    body: parts.length
      ? `${parts.join(", ")} — the queue is up to date.`
      : "The queue is up to date.",
  };
}
