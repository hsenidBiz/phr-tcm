// A small journeys geometry as Rust would return it: two lanes, a shared
// start, one step of every kind, an existing step with a note, and the edges
// the canvas must survive (labelled, duplicate, self-link, into lane 2).
import type { JourneyGeometry, JourneyNode } from "../../../../src/bindings";

type Over = Partial<JourneyNode> & Pick<JourneyNode, "id" | "kind" | "label" | "x" | "y" | "row" | "col">;

function node(o: Over): JourneyNode {
  return { w: 160, h: 56, lane: null, uac: [], q: [], existing: null, note: [], ...o };
}

const pt = (x: number, y: number) => ({ x, y });

export const GEOMETRY: JourneyGeometry = {
  title: "Upload a file",
  subtitle: null,
  width: 1000,
  height: 620,
  rows: [
    { y: 0, h: 80 },
    { y: 140, h: 80 },
    { y: 240, h: 80 },
    { y: 400, h: 80 },
    { y: 500, h: 80 },
  ],
  lanes: [
    { number: 1, title: "Choose", x: 0, y: 100, w: 1000, h: 240, head: 40, first_row: 1, last_row: 2 },
    { number: 2, title: "Review", x: 0, y: 360, w: 1000, h: 240, head: 40, first_row: 3, last_row: 4 },
  ],
  nodes: [
    node({ id: "start", kind: "system", label: "Page opens", x: 40, y: 10, row: 0, col: 0 }),
    node({ id: "pick", kind: "human", label: "Pick a file", x: 40, y: 150, row: 1, col: 0, lane: 0, uac: ["UAC 1.2"] }),
    node({ id: "check", kind: "system", label: "Check the file", x: 260, y: 150, row: 1, col: 1, lane: 0 }),
    node({ id: "type", kind: "decision", label: "Allowed type?", x: 260, y: 250, row: 2, col: 1, lane: 0 }),
    node({ id: "done", kind: "outcome", label: "Uploaded", x: 40, y: 410, row: 3, col: 0, lane: 1 }),
    node({ id: "refuse", kind: "stop", label: "Not accepted", x: 260, y: 410, row: 3, col: 1, lane: 1 }),
    node({ id: "ask", kind: "question", label: "Size limit?", x: 40, y: 510, row: 4, col: 0, lane: 1, q: ["1"] }),
    node({
      id: "drop",
      kind: "system",
      label: "Drop area",
      x: 700,
      y: 510,
      row: 4,
      col: 3,
      lane: 1,
      note: ["drop or browse"],
      existing: "Upload box",
    }),
  ],
  edges: [
    { from: "start", to: "pick", points: [pt(120, 66), pt(120, 150)], label: { text: "opens", x: 130, y: 110, anchor: "start" } },
    { from: "pick", to: "check", points: [pt(200, 178), pt(260, 178)], label: null },
    { from: "pick", to: "check", points: [pt(200, 190), pt(260, 190)], label: null },
    { from: "type", to: "type", points: [pt(420, 278), pt(440, 278), pt(440, 300), pt(420, 300)], label: null },
    { from: "type", to: "refuse", points: [pt(340, 306), pt(340, 410)], label: { text: "no", x: 350, y: 360, anchor: "middle" } },
    { from: "type", to: "done", points: [pt(260, 278), pt(120, 278), pt(120, 410)], label: null },
    { from: "done", to: "ask", points: [pt(120, 466), pt(120, 510)], label: null },
  ],
};

/** `cols` x `rows` steps on a lane-less grid, each joined to the next in reading order. */
export function grid(cols: number, rows: number): JourneyGeometry {
  const nodes: JourneyNode[] = [];
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      nodes.push(node({ id: `n${r}-${c}`, kind: "human", label: `Step ${r}-${c}`, x: c * 200, y: r * 100, row: r, col: c }));
    }
  }
  const edges = nodes.slice(1).map((n, i) => ({
    from: nodes[i].id,
    to: n.id,
    points: [pt(nodes[i].x! + 160, nodes[i].y! + 28), pt(n.x!, n.y! + 28)],
    label: null,
  }));
  return {
    title: "Grid",
    subtitle: null,
    width: cols * 200,
    height: rows * 100,
    rows: Array.from({ length: rows }, (_, r) => ({ y: r * 100, h: 56 })),
    lanes: [],
    nodes,
    edges,
  };
}
