// The layout of the native mind map: a pure port of the Rust drawer's
// `height` / `place` (skills/draw/mindmap/layout.rs) and its line routes
// (svg.rs `trunk` / `draw`), plus folds and hover paths.
import type { MapCase, MapNode, MapTree } from "../../../bindings";

const ROOT_W = 150;
const LAYER_H = 44;
const SCEN_H = 40;
const LEAF_H = 22;
const PITCH = LEAF_H + 6;
const STUB = 16;
const TOP = 24;
const BOTTOM = 40;
const DEFAULT_X = 30;
const DEFAULT_W = 190;

export type PlacedNode = {
  id: string;
  depth: number;
  label: string;
  uac: string[];
  x: number;
  w: number;
  h: number;
  cy: number;
  foldable: boolean;
  folded: boolean;
  count: number;
};
export type PlacedCase = { id: string; nodeId: string; case: MapCase; x: number; cy: number };
export type MapLine = {
  id: string;
  from: string;
  to: string;
  points: [number, number][];
  kind: "branch" | "positive" | "negative" | "edge";
};
export type MapLayout = {
  nodes: PlacedNode[];
  cases: PlacedCase[];
  lines: MapLine[];
  width: number;
  height: number;
};

type Work = {
  id: string;
  depth: number;
  src: MapNode;
  folded: boolean;
  kids: Work[];
  showCases: boolean;
  inner: number;
  h: number;
  cy: number;
  caseYs: number[];
};

function countCases(n: MapNode, depth: number): number {
  if (depth > 0 && n.cases.length > 0) return n.cases.length;
  return n.children.reduce((s, k) => s + countCases(k, depth + 1), 0);
}

function build(src: MapNode, id: string, depth: number, folded: ReadonlySet<string>): Work {
  const isFolded = depth > 0 && folded.has(id) && (src.children.length > 0 || src.cases.length > 0);
  const showCases = depth > 0 && src.cases.length > 0;
  const kids =
    isFolded || showCases
      ? []
      : src.children.map((k, i) => build(k, `${id}.${i}`, depth + 1, folded));
  return { id, depth, src, folded: isFolded, kids, showCases: showCases && !isFolded, inner: 0, h: 0, cy: 0, caseYs: [] };
}

function gapFor(n: Work): number {
  if (n.src.cases.length > 0) return 0;
  return n.depth === 0 ? 26 : 12;
}

function minHeight(depth: number): number {
  return (depth === 1 ? LAYER_H : SCEN_H) + 8;
}

function height(n: Work): number {
  if (n.folded) n.inner = 0;
  else if (n.showCases) n.inner = PITCH * n.src.cases.length;
  else {
    let sum = 0;
    for (const k of n.kids) sum += height(k);
    n.inner = sum + gapFor(n) * Math.max(n.kids.length - 1, 0);
  }
  n.h = Math.max(n.inner, minHeight(n.depth));
  return n.h;
}

function place(n: Work, y0: number): void {
  if (n.folded) {
    n.cy = y0 + n.h / 2;
    return;
  }
  let y = y0 + (n.h - n.inner) / 2;
  let ys: number[];
  if (n.showCases) {
    n.caseYs = n.src.cases.map(() => {
      const c = y + PITCH / 2;
      y += PITCH;
      return c;
    });
    ys = n.caseYs;
  } else {
    for (const k of n.kids) {
      place(k, y);
      y += k.h + gapFor(n);
    }
    ys = n.kids.map((k) => k.cy);
  }
  n.cy = ys.length > 0 ? (ys[0] + ys[ys.length - 1]) / 2 : y0;
}

function caseKind(kind: string): MapLine["kind"] {
  return kind === "positive" || kind === "negative" || kind === "edge" ? kind : "branch";
}

export function layoutMap(tree: MapTree, folded: ReadonlySet<string>): MapLayout {
  const cols = tree.columns;
  const xAt = (d: number) => cols.x[d] ?? DEFAULT_X;
  const wAt = (d: number) => cols.w[d] ?? DEFAULT_W;
  const root = build(tree.root, "n", 0, folded);
  height(root);
  place(root, TOP);

  const out: MapLayout = {
    nodes: [],
    cases: [],
    lines: [],
    width: cols.width,
    height: Math.round(TOP + root.h + BOTTOM),
  };

  const walk = (n: Work): void => {
    const x = xAt(n.depth);
    const w = n.depth === 0 ? (cols.w[0] ?? ROOT_W) : wAt(n.depth);
    out.nodes.push({
      id: n.id,
      depth: n.depth,
      label: n.src.label,
      uac: n.src.uac,
      x,
      w,
      h: n.h,
      cy: n.cy,
      foldable: n.depth > 0 && (n.src.children.length > 0 || n.src.cases.length > 0),
      folded: n.folded,
      count: countCases(n.src, n.depth),
    });
    const xFrom = x + w;
    const xTrunk = xFrom + STUB;
    if (n.showCases) {
      n.src.cases.forEach((c, i) => {
        const y = n.caseYs[i];
        const id = `${n.id}/c${i}`;
        out.cases.push({ id, nodeId: n.id, case: c, x: cols.leaf_x, cy: y });
        out.lines.push({
          id: `line:${id}:trunk`,
          from: n.id,
          to: id,
          points: [[xFrom, n.cy], [xTrunk, n.cy], [xTrunk, y]],
          kind: "branch",
        });
        out.lines.push({
          id: `line:${id}`,
          from: n.id,
          to: id,
          points: [[xTrunk, y], [cols.leaf_x, y]],
          kind: caseKind(c.kind),
        });
      });
      return;
    }
    if (n.folded) {
      out.lines.push({
        id: `line:${n.id}:stub`,
        from: n.id,
        to: n.id,
        points: [[xFrom, n.cy], [xTrunk, n.cy]],
        kind: "branch",
      });
    }
    const kx = xAt(n.depth + 1);
    for (const k of n.kids) {
      out.lines.push({
        id: `line:${k.id}`,
        from: n.id,
        to: k.id,
        points: [[xFrom, n.cy], [xTrunk, n.cy], [xTrunk, k.cy], [kx, k.cy]],
        kind: "branch",
      });
      walk(k);
    }
  };
  walk(root);
  return out;
}

/** The ids lit while `id` is hovered: root to it, plus everything under a node. */
export function litBy(layout: MapLayout, id: string | null): ReadonlySet<string> | null {
  if (id === null) return null;
  const known =
    layout.nodes.some((n) => n.id === id) || layout.cases.some((c) => c.id === id);
  if (!known) return null;
  const lit = new Set<string>();
  const parts = id.split("/")[0].split(".");
  for (let i = 1; i <= parts.length; i++) lit.add(parts.slice(0, i).join("."));
  lit.add(id);
  if (!id.includes("/")) {
    const under = (s: string) => s.startsWith(`${id}.`) || s.startsWith(`${id}/`);
    for (const n of layout.nodes) if (under(n.id)) lit.add(n.id);
    for (const c of layout.cases) if (under(c.id)) lit.add(c.id);
  }
  for (const l of layout.lines) if (lit.has(l.to)) lit.add(l.id);
  return lit;
}

function collect(n: MapNode, id: string, depth: number, out: string[], maxDepth: number): void {
  if (depth > 0 && depth <= maxDepth && (n.children.length > 0 || n.cases.length > 0)) out.push(id);
  if (depth >= maxDepth) return;
  if (depth > 0 && n.cases.length > 0) return;
  n.children.forEach((k, i) => collect(k, `${id}.${i}`, depth + 1, out, maxDepth));
}

export function foldableIds(tree: MapTree): string[] {
  const out: string[] = [];
  collect(tree.root, "n", 0, out, Number.POSITIVE_INFINITY);
  return out;
}

export function depthOneIds(tree: MapTree): string[] {
  const out: string[] = [];
  collect(tree.root, "n", 0, out, 1);
  return out;
}
