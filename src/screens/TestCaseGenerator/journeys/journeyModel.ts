// Pure helpers over the journeys geometry Rust returns: folding a lane, the
// chips on a step, the UAC text match, and which questions are still open.
// No React, no I/O. Journeys content is untrusted, so every function here
// tolerates odd numbers (reversed rows, a row past the end, a negative size).

import type { JourneyGeometry, JourneyNode, QuestionsRead } from "../../../bindings";
import { readQuestions } from "../questions";

export type Band = { start: number; end: number };
export type Badge =
  | { kind: "uac"; label: string; text: string }
  | { kind: "question"; q: string; num: number | null };
export type Seek = { kind: "uac"; label: string; n: number } | { kind: "question"; q: number; n: number };

/** The ids of every member of a folded lane (lanes are named by their index). */
export function hiddenNodes(g: JourneyGeometry, folded: ReadonlySet<number>): Set<string> {
  const out = new Set<string>();
  for (const n of g.nodes) if (n.lane !== null && folded.has(n.lane)) out.add(n.id);
  return out;
}

/** The vertical spans of folded lanes' rows that hold no visible node, ascending and merged. */
export function foldBands(g: JourneyGeometry, folded: ReadonlySet<number>): Band[] {
  if (folded.size === 0) return [];
  const hidden = hiddenNodes(g, folded);
  const shown = new Set<number>();
  for (const n of g.nodes) if (!hidden.has(n.id)) shown.add(n.row);
  const candidate = new Set<number>();
  for (const idx of folded) {
    const lane = g.lanes[idx];
    if (!lane) continue;
    const last = Math.min(lane.last_row, g.rows.length - 1);
    for (let r = Math.max(lane.first_row, 0); r <= last; r++) if (!shown.has(r)) candidate.add(r);
  }
  const bands: Band[] = [];
  for (const r of [...candidate].sort((a, b) => a - b)) {
    const row = g.rows[r];
    if (row.y === null || row.h === null || !Number.isFinite(row.y) || !Number.isFinite(row.h)) continue;
    const start = row.y;
    const end = row.y + Math.max(row.h, 0);
    if (end <= start) continue;
    const prev = bands[bands.length - 1];
    if (prev && start <= prev.end) prev.end = Math.max(prev.end, end);
    else bands.push({ start, end });
  }
  return bands;
}

/** `y` minus every band wholly above it; a point inside a band lands on that band's (shifted) start. */
export function shiftY(y: number, bands: readonly Band[]): number {
  let shifted = y;
  let at = y;
  for (const b of bands) {
    if (b.end < at) shifted -= b.end - b.start;
    else if (b.start <= at) {
      at = b.start;
      shifted = b.start;
      for (const o of bands) if (o.end < b.start) shifted -= o.end - o.start;
      return shifted;
    }
  }
  return shifted;
}

/** Every edge into or out of a step (by index) and the steps at their other ends. */
export function linkedTo(g: JourneyGeometry, id: string): { edges: Set<number>; steps: Set<string> } {
  const edges = new Set<number>();
  const steps = new Set<string>();
  g.edges.forEach((e, i) => {
    if (e.from === id) {
      edges.add(i);
      steps.add(e.to);
    } else if (e.to === id) {
      edges.add(i);
      steps.add(e.from);
    }
  });
  return { edges, steps };
}

export function uacOptions(nodes: JourneyNode[]): string[] {
  const all = new Set<string>();
  for (const n of nodes) for (const u of n.uac) all.add(u);
  return [...all].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
}

export function carriesUac(node: JourneyNode, uac: string | null): boolean {
  return uac === null || node.uac.includes(uac);
}

/** Rust's rule (uac_text): shorten only if there are several labels and every one splits on its first space into two parts sharing one first word. */
function sharesFirstWord(labels: string[]): boolean {
  if (labels.length < 2) return false;
  const split = labels.map((l) => {
    const i = l.indexOf(" ");
    return i < 0 ? null : [l.slice(0, i), l.slice(i + 1)];
  });
  const first = split[0]?.[0];
  return split.every((w) => w !== null && w[0] === first);
}

/** UAC chips (a shared first word shown once), then question badges. An existing step and a question step have no UAC chips. */
export function badgesOf(node: JourneyNode): Badge[] {
  const out: Badge[] = [];
  if (node.existing === null && node.kind !== "question") {
    const shorten = sharesFirstWord(node.uac);
    node.uac.forEach((label, i) => {
      out.push({ kind: "uac", label, text: shorten && i > 0 ? label.slice(label.indexOf(" ") + 1) : label });
    });
  }
  for (const q of node.q) out.push({ kind: "question", q, num: /^\d+$/.test(q) ? Number(q) : null });
  return out;
}

export function notesTitle(node: JourneyNode): string | undefined {
  const parts = [...node.note];
  if (node.existing !== null) parts.push(`In the product today: ${node.existing}`);
  return parts.length > 0 ? parts.join(" · ") : undefined;
}

/** Matches a UAC label as written in a document, never as part of a longer number or word. */
export function uacPattern(label: string): RegExp {
  const body = label
    .trim()
    .replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
    .replace(/\s+/g, "\\s*");
  return new RegExp(`(?<![\\w.])${body}(?![.\\d]*\\d)`, "i");
}

/** The numbers of the questions still waiting for an answer; anything but a page has none. */
export function openQuestionNumbers(read: QuestionsRead | undefined): Set<number> {
  if (!read || read.state !== "page") return new Set();
  return new Set(readQuestions(read.text).filter((q) => !q.answered).map((q) => q.q));
}
