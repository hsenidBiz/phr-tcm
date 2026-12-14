import { describe, expect, it } from "vitest";
import type { MapCase, MapNode, MapTree } from "../../../../src/bindings";
import {
  depthOneIds,
  foldableIds,
  layoutMap,
  litBy,
} from "../../../../src/screens/TestCaseGenerator/mindmap/mindMapModel";

function kase(id: string, kind = "positive"): MapCase {
  return { id, title: `T ${id}`, kind, priority: "1", ado: null, tags: [], uac: [] };
}
function node(label: string, children: MapNode[] = [], cases: MapCase[] = []): MapNode {
  return { label, uac: [], children, cases };
}
function tree(root: MapNode): MapTree {
  return {
    root,
    columns: { x: [30, 350, 670], w: [150, 170, 190], leaf_x: 1050, leaf_w: 560, width: 1700 },
    total: 3,
  };
}
// root -> T1 (2 cases), T2 (1 case)
const small = () =>
  tree(
    node("Root", [
      node("T1", [], [kase("A", "positive"), kase("B", "weird")]),
      node("T2", [], [kase("C", "negative")]),
    ]),
  );

describe("layoutMap", () => {
  it("places nodes and cases like the Rust drawer", () => {
    const l = layoutMap(small(), new Set());
    const by = Object.fromEntries(l.nodes.map((n) => [n.id, n]));
    expect(by["n.0"].cy).toBe(52);
    expect(by["n.1"].cy).toBe(132);
    expect(by["n"].cy).toBe(92);
    expect(by["n.0"].h).toBe(56);
    expect(by["n.1"].h).toBe(52);
    expect(l.cases.map((c) => c.cy)).toEqual([38, 66, 132]);
    expect(l.cases[0].x).toBe(1050);
    expect(by["n.0"].x).toBe(350);
    expect(l.height).toBe(198);
    expect(l.width).toBe(1700);
    expect(by["n.0"].count).toBe(2);
    expect(by["n"].foldable).toBe(false);
    expect(by["n.0"].foldable).toBe(true);
  });

  it("routes lines through the trunk and carries case kinds", () => {
    const l = layoutMap(small(), new Set());
    const toT1 = l.lines.find((x) => x.to === "n.0")!;
    expect(toT1.from).toBe("n");
    expect(toT1.kind).toBe("branch");
    // root right edge 180, trunk at 196, child column x 350
    expect(toT1.points).toEqual([[180, 92], [196, 92], [196, 52], [350, 52]]);
    const toA = l.lines.find((x) => x.id === "line:n.0/c0")!;
    expect(toA.kind).toBe("positive");
    expect(toA.points).toEqual([[536, 38], [1050, 38]]);
    const trunkA = l.lines.find((x) => x.id === "line:n.0/c0:trunk")!;
    expect(trunkA.kind).toBe("branch");
    expect(trunkA.points[trunkA.points.length - 1]).toEqual([536, 38]);
    expect(l.lines.find((x) => x.id === "line:n.0/c1")!.kind).toBe("branch");
    expect(l.lines.find((x) => x.id === "line:n.1/c0")!.kind).toBe("negative");
    const coloured = l.lines.filter((x) => x.kind !== "branch" || x.id.endsWith("/c1"));
    for (const c of l.lines.filter((x) => !x.id.endsWith(":trunk") && x.to.includes("/"))) {
      expect(c.points).toHaveLength(2);
    }
    expect(coloured.length).toBeGreaterThan(0);
  });

  it("folding drops descendants and moves later nodes up", () => {
    const l = layoutMap(small(), new Set(["n.0"]));
    const ids = l.nodes.map((n) => n.id);
    expect(ids).toEqual(["n", "n.0", "n.1"]);
    expect(l.cases.map((c) => c.id)).toEqual(["n.1/c0"]);
    expect(l.lines.some((x) => x.to.startsWith("n.0/"))).toBe(false);
    expect(l.lines.some((x) => x.to === "n.0")).toBe(true);
    const by = Object.fromEntries(l.nodes.map((n) => [n.id, n]));
    expect(by["n.0"].folded).toBe(true);
    expect(by["n.0"].h).toBe(52);
    expect(by["n.0"].count).toBe(2);
    expect(by["n.1"].cy).toBe(128);
    expect(l.height).toBeLessThan(198);
  });

  it("lays out only the cases when a node has both", () => {
    const t = tree(node("Root", [node("T", [node("Kid", [], [kase("K")])], [kase("A")])]));
    const l = layoutMap(t, new Set());
    expect(l.nodes.map((n) => n.id)).toEqual(["n", "n.0"]);
    expect(l.cases.map((c) => c.id)).toEqual(["n.0/c0"]);
    expect(l.cases[0].cy).toBe(50);
    expect(l.nodes[1].cy).toBe(50);
  });

  it("puts 12 between grandchildren", () => {
    const t = tree(
      node("Root", [node("A", [node("B1", [], [kase("x")]), node("B2", [], [kase("y")])])]),
    );
    const by = Object.fromEntries(layoutMap(t, new Set()).nodes.map((n) => [n.id, n]));
    expect(by["n.0.0"].cy).toBe(48);
    expect(by["n.0.1"].cy).toBe(108);
    expect(by["n.0"].cy).toBe(78);
  });

  it("puts an unfolded empty node at the start y", () => {
    const l = layoutMap(tree(node("Root", [node("Empty")])), new Set());
    expect(l.nodes[1].cy).toBe(24);
    expect(l.lines.some((x) => x.id.endsWith(":stub"))).toBe(false);
  });

  it("gives a folded node a neutral stub", () => {
    const l = layoutMap(small(), new Set(["n.0"]));
    const stub = l.lines.find((x) => x.id === "line:n.0:stub")!;
    expect(stub.kind).toBe("branch");
    expect(stub.points).toEqual([[520, 50], [536, 50]]);
  });
});

describe("litBy", () => {
  it("is null with nothing hovered", () => {
    expect(litBy(layoutMap(small(), new Set()), null)).toBeNull();
  });
  it("lights a case's ancestors and lines, not siblings", () => {
    const s = litBy(layoutMap(small(), new Set()), "n.0/c0")!;
    for (const id of ["n", "n.0", "n.0/c0"]) expect(s.has(id)).toBe(true);
    expect(s.has("n.0/c1")).toBe(false);
    expect(s.has("n.1")).toBe(false);
  });
  it("lights a node's whole subtree", () => {
    const s = litBy(layoutMap(small(), new Set()), "n.0")!;
    for (const id of ["n", "n.0", "n.0/c0", "n.0/c1"]) expect(s.has(id)).toBe(true);
    expect(s.has("n.1/c0")).toBe(false);
    expect(s.has("line:n.0/c0")).toBe(true);
    expect(s.has("line:n.0/c0:trunk")).toBe(true);
    expect(s.has("line:n")).toBe(false);
  });
  it("lights nested nodes and their cases under a depth-1 node", () => {
    const t = tree(node("R", [node("A", [node("B", [], [kase("x")])]), node("Z", [], [kase("z")])]));
    const s = litBy(layoutMap(t, new Set()), "n.0")!;
    for (const id of ["n.0.0", "n.0.0/c0", "line:n.0.0", "line:n.0.0/c0"]) expect(s.has(id)).toBe(true);
    expect(s.has("n.1")).toBe(false);
  });
});

describe("fold id lists", () => {
  it("lists foldable and depth-one ids", () => {
    const t = tree(node("R", [node("A", [node("B", [], [kase("x")])]), node("Empty")]));
    expect(foldableIds(t)).toEqual(["n.0", "n.0.0"]);
    expect(depthOneIds(t)).toEqual(["n.0"]);
  });
});
