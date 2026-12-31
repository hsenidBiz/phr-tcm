// Pure helpers over the journeys geometry Rust returns: folding a lane, the
// chips on a step, the UAC text match, and which questions are still open.
// No React, no I/O. Journeys content is untrusted, so every function here
// tolerates odd numbers (reversed rows, a row past the end, a negative size).

import type { JourneyEdge, JourneyGeometry, JourneyNode, QuestionsRead } from "../../../bindings";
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

/** A connector's points where they are drawn (folded rows taken out), or null when it cannot be drawn. */
export function edgePoints(e: JourneyEdge, bands: readonly Band[]): { x: number; y: number }[] | null {
  if (e.points.length < 2 || !e.points.every((p) => p.x !== null && p.y !== null && Number.isFinite(p.x) && Number.isFinite(p.y))) return null;
  return e.points.map((p) => ({ x: p.x as number, y: shiftY(p.y as number, bands) }));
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

export type Route = { edges: Set<number>; steps: Set<string>; depth: Map<number, number> };

/** Every step reachable from `start` along `next` (the start itself only if a cycle returns to it). */
function reach(start: string, next: ReadonlyMap<string, string[]>): Set<string> {
  const seen = new Set<string>();
  const todo = [start];
  while (todo.length > 0) {
    for (const to of next.get(todo.pop() as string) ?? []) {
      if (!seen.has(to)) {
        seen.add(to);
        todo.push(to);
      }
    }
  }
  return seen;
}

/**
 * The route to a step: the step and every step that leads to it, and the
 * edges between them (nothing after the step is on it), and each
 * route edge's depth, the longest distance of its `from` step from a source.
 * Edges that close a cycle are dropped from that count, so it always ends.
 */
export function routeTo(g: JourneyGeometry, id: string): Route {
  const into = new Map<string, string[]>();
  for (const e of g.edges) {
    (into.get(e.to) ?? into.set(e.to, []).get(e.to)!).push(e.from);
  }
  const before = reach(id, into).add(id);
  const edges = new Set<number>();
  const steps = new Set<string>(before);
  g.edges.forEach((e, i) => {
    if (before.has(e.from) && before.has(e.to)) edges.add(i);
  });

  const next = new Map<string, number[]>();
  const hasIncoming = new Set<string>();
  for (const i of edges) {
    const e = g.edges[i];
    next.set(e.from, [...(next.get(e.from) ?? []), i]);
    if (e.from !== e.to) hasIncoming.add(e.to);
  }
  let sources = [...steps].filter((s) => !hasIncoming.has(s));
  if (sources.length === 0) sources = [id];

  // Depth-first from the sources (then from anything left): an edge into a step still on the stack closes a cycle.
  const state = new Map<string, 1 | 2>();
  const back = new Set<number>();
  const post: string[] = [];
  for (const root of [...sources, ...steps]) {
    if (state.has(root)) continue;
    state.set(root, 1);
    const stack: { s: string; k: number }[] = [{ s: root, k: 0 }];
    while (stack.length > 0) {
      const top = stack[stack.length - 1];
      const list = next.get(top.s) ?? [];
      if (top.k >= list.length) {
        state.set(top.s, 2);
        post.push(top.s);
        stack.pop();
        continue;
      }
      const i = list[top.k++];
      const to = g.edges[i].to;
      const seen = state.get(to);
      if (seen === 1) back.add(i);
      else if (seen === undefined) {
        state.set(to, 1);
        stack.push({ s: to, k: 0 });
      }
    }
  }
  const dist = new Map<string, number>();
  for (const s of post.reverse()) {
    const d = dist.get(s) ?? 0;
    dist.set(s, d);
    for (const i of next.get(s) ?? []) {
      if (back.has(i)) continue;
      const to = g.edges[i].to;
      dist.set(to, Math.max(dist.get(to) ?? 0, d + 1));
    }
  }
  const depth = new Map<number, number>();
  for (const i of edges) depth.set(i, dist.get(g.edges[i].from) ?? 0);
  return { edges, steps, depth };
}
