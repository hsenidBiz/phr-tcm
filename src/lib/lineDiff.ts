// A line-level diff of one wiki page, drawn the way the queue draws a test
// case's changes: unchanged lines, whole added/removed lines, and one row
// per changed line with only the moved words marked (inlineWordDiff).
// Pure and bounded: it never throws, and its cost is capped (see
// MAX_LCS_CELLS and MAX_WORD_CELLS).

import { inlineWordDiff, type InlineSegment } from "./wordDiff";

export type LineRow =
  | { kind: "same"; text: string; oldNo: number; newNo: number }
  | { kind: "removed"; text: string; oldNo: number }
  | { kind: "added"; text: string; newNo: number }
  | { kind: "changed"; old: string; new: string; oldNo: number; newNo: number; segments: InlineSegment[] };
export type DiffLine = LineRow | { kind: "fold"; count: number; rows: LineRow[] };

/** The most cells of line-by-line table the middle of a page may use. */
export const MAX_LCS_CELLS = 2_000_000;
/** The most word-by-word cells one changed line pair may use; a longer pair stays removed + added. */
const MAX_WORD_CELLS = 250_000;

function toLines(text: string): string[] {
  const t = text.replace(/\r\n/g, "\n");
  if (t === "") return [];
  const lines = t.split("\n");
  // One final empty line is just the file's trailing newline, not a line.
  if (lines[lines.length - 1] === "") lines.pop();
  return lines;
}

function indent(s: string): string {
  return /^\s*/.exec(s)![0];
}

function wordCount(s: string): number {
  return s.split(/\s+/).filter(Boolean).length;
}

type Op = { kind: "same" | "removed" | "added"; text: string };

/** Edit script for the middle: an LCS table while it fits, else removed then added (`bounded`). */
function middleOps(a: string[], b: string[], maxCells: number): { ops: Op[]; bounded: boolean } {
  const n = a.length;
  const m = b.length;
  const ops: Op[] = [];
  if (n === 0 || m === 0 || (n + 1) * (m + 1) > maxCells) {
    for (const t of a) ops.push({ kind: "removed", text: t });
    for (const t of b) ops.push({ kind: "added", text: t });
    return { ops, bounded: n > 0 && m > 0 };
  }
  const w = m + 1;
  const dp = new Uint32Array((n + 1) * w);
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i * w + j] =
        a[i] === b[j] ? dp[(i + 1) * w + j + 1] + 1 : Math.max(dp[(i + 1) * w + j], dp[i * w + j + 1]);
    }
  }
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j]) {
      ops.push({ kind: "same", text: a[i] });
      i++;
      j++;
    } else if (i < n && (j >= m || dp[(i + 1) * w + j] >= dp[i * w + j + 1])) {
      ops.push({ kind: "removed", text: a[i] });
      i++;
    } else {
      ops.push({ kind: "added", text: b[j] });
      j++;
    }
  }
  return { ops, bounded: false };
}

/** Lines split on "\n" after "\r\n" -> "\n". An empty text has no lines. */
export function lineDiff(oldText: string, newText: string, maxCells: number = MAX_LCS_CELLS): LineRow[] {
  try {
    const a = toLines(oldText);
    const b = toLines(newText);
    let start = 0;
    while (start < a.length && start < b.length && a[start] === b[start]) start++;
    let endA = a.length;
    let endB = b.length;
    while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
      endA--;
      endB--;
    }
    const ops: Op[] = [];
    for (let k = 0; k < start; k++) ops.push({ kind: "same", text: a[k] });
    const middle = middleOps(a.slice(start, endA), b.slice(start, endB), maxCells);
    for (const op of middle.ops) ops.push(op);
    for (let k = endA; k < a.length; k++) ops.push({ kind: "same", text: a[k] });

    const rows: LineRow[] = [];
    let oldNo = 1;
    let newNo = 1;
    let p = 0;
    while (p < ops.length) {
      if (ops[p].kind === "same") {
        rows.push({ kind: "same", text: ops[p].text, oldNo: oldNo++, newNo: newNo++ });
        p++;
        continue;
      }
      const removed: string[] = [];
      const added: string[] = [];
      while (p < ops.length && ops[p].kind !== "same") {
        (ops[p].kind === "removed" ? removed : added).push(ops[p].text);
        p++;
      }
      // Past the size bound nothing is paired: removed lines, then added lines.
      const pairs = middle.bounded ? 0 : Math.min(removed.length, added.length);
      for (let k = 0; k < pairs; k++) {
        const o = removed[k];
        const nw = added[k];
        const pairable =
          o.trim() !== "" &&
          nw.trim() !== "" &&
          indent(o) === indent(nw) &&
          (wordCount(o) + 1) * (wordCount(nw) + 1) <= MAX_WORD_CELLS;
        if (pairable) {
          rows.push({ kind: "changed", old: o, new: nw, oldNo: oldNo++, newNo: newNo++, segments: inlineWordDiff(o, nw) });
        } else {
          rows.push({ kind: "removed", text: o, oldNo: oldNo++ });
          rows.push({ kind: "added", text: nw, newNo: newNo++ });
        }
      }
      for (let k = pairs; k < removed.length; k++) rows.push({ kind: "removed", text: removed[k], oldNo: oldNo++ });
      for (let k = pairs; k < added.length; k++) rows.push({ kind: "added", text: added[k], newNo: newNo++ });
    }
    return rows;
  } catch {
    // Never throw: fall back to the plain whole-text replacement.
    const rows: LineRow[] = [];
    toLines(oldText).forEach((text, i) => rows.push({ kind: "removed", text, oldNo: i + 1 }));
    toLines(newText).forEach((text, i) => rows.push({ kind: "added", text, newNo: i + 1 }));
    return rows;
  }
}

/** Runs of more than 2*context "same" rows keep `context` rows at each edge (at the start or end of the
 *  page, only the edge next to a change) and fold the rest into one fold holding them. */
export function foldUnchanged(rows: LineRow[], context = 3): DiffLine[] {
  if (!rows.some((r) => r.kind !== "same")) return rows;
  const out: DiffLine[] = [];
  let i = 0;
  while (i < rows.length) {
    if (rows[i].kind !== "same") {
      out.push(rows[i++]);
      continue;
    }
    let j = i;
    while (j < rows.length && rows[j].kind === "same") j++;
    const run = rows.slice(i, j);
    const atStart = i === 0;
    const atEnd = j === rows.length;
    const keepHead = atStart ? 0 : context;
    const keepTail = atEnd ? 0 : context;
    const hidden = run.length - keepHead - keepTail;
    // Only runs longer than 2*context fold, and never to hide fewer than 2 lines.
    if (run.length > 2 * context && hidden >= 2) {
      out.push(...run.slice(0, keepHead));
      out.push({ kind: "fold", count: hidden, rows: run.slice(keepHead, run.length - keepTail) });
      out.push(...run.slice(run.length - keepTail));
    } else {
      out.push(...run);
    }
    i = j;
  }
  return out;
}

export function diffCounts(rows: LineRow[]): { added: number; removed: number; changed: number } {
  const c = { added: 0, removed: 0, changed: 0 };
  for (const r of rows) {
    if (r.kind === "added") c.added++;
    else if (r.kind === "removed") c.removed++;
    else if (r.kind === "changed") c.changed++;
  }
  return c;
}
