import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "vitest";
import type { JourneyGeometry, JourneyNode, QuestionsRead } from "../../../../src/bindings";
import {
  badgesOf,
  carriesUac,
  foldBands,
  hiddenNodes,
  linkedTo,
  notesTitle,
  openQuestionNumbers,
  routeTo,
  shiftY,
  uacOptions,
  uacPattern,
} from "../../../../src/screens/TestCaseGenerator/journeys/journeyModel";
import { GEOMETRY } from "./geometry.fixture";
import { WORKSPACE_READS, generatorKeys } from "../../../../src/screens/TestCaseGenerator/queries";

const PAGE = readFileSync(
  resolve(__dirname, "../../../../src-tauri/tests/fixtures/answers/questions-page.md"),
  "utf8",
);

function node(id: string, over: Partial<JourneyNode> = {}): JourneyNode {
  return {
    id, kind: "human", label: id, x: 0, y: 0, w: 10, h: 10, col: 0, row: 0, lane: null,
    uac: [], q: [], existing: null, note: [], ...over,
  };
}

function geo(over: Partial<JourneyGeometry> = {}): JourneyGeometry {
  return {
    title: "t", subtitle: null, width: 500, height: 500,
    rows: [{ y: 0, h: 100 }, { y: 100, h: 100 }, { y: 200, h: 100 }],
    lanes: [{ number: 1, title: "L", x: 0, y: 0, w: 100, h: 200, head: 0, first_row: 0, last_row: 1 }],
    nodes: [
      node("s", { row: 0, lane: null }),
      node("m0", { row: 0, lane: 0 }),
      node("m1", { row: 1, lane: 0 }),
      node("o", { row: 2, lane: null }),
    ],
    edges: [],
    ...over,
  };
}

test("shiftY removes the bands above and snaps a point inside one to its start", () => {
  const one = [{ start: 100, end: 250 }];
  expect([50, 100, 180, 250, 300].map((y) => shiftY(y, one))).toEqual([50, 100, 100, 100, 150]);
  const two = [...one, { start: 400, end: 550 }];
  expect(shiftY(450, two)).toBe(250);
  expect(shiftY(600, two)).toBe(300);
});

test("foldBands covers only rows with no visible node; hiddenNodes lists the lane members", () => {
  const g = geo();
  const folded = new Set([0]);
  expect(foldBands(g, folded)).toEqual([{ start: 100, end: 200 }]);
  expect([...hiddenNodes(g, folded)].sort()).toEqual(["m0", "m1"]);
  expect(foldBands(g, new Set())).toEqual([]);
  expect(hiddenNodes(g, new Set()).size).toBe(0);
});

test("a lane with reversed rows, rows past the end or negative heights yields no NaN and no crash", () => {
  const g = geo({
    rows: [{ y: 0, h: -40 }, { y: 100, h: 100 }],
    lanes: [
      { number: 1, title: "A", x: 0, y: 0, w: -5, h: -9, head: 0, first_row: 1, last_row: 0 },
      { number: 2, title: "B", x: 0, y: 0, w: 0, h: 0, head: 0, first_row: 7, last_row: 9 },
      { number: 3, title: "C", x: 0, y: 0, w: 0, h: 0, head: 0, first_row: 0, last_row: 1 },
    ],
    nodes: [node("a", { row: 0, lane: 0 }), node("b", { row: 1, lane: 1 }), node("c", { row: 1, lane: 2 })],
  });
  const bands = foldBands(g, new Set([0, 1, 2]));
  for (const b of bands) {
    expect(Number.isFinite(b.start) && Number.isFinite(b.end)).toBe(true);
    expect(b.end).toBeGreaterThan(b.start);
  }
  expect(bands).toEqual([{ start: 100, end: 200 }]);
  expect(Number.isNaN(shiftY(150, bands))).toBe(false);
});

test("linkedTo gives every edge in or out and the steps at their other ends", () => {
  const pts = [{ x: 0, y: 0 }];
  const e = (from: string, to: string) => ({ from, to, points: pts, label: null });
  const g = geo({ edges: [e("a", "b"), e("b", "c"), e("b", "c")] });
  const r = linkedTo(g, "b");
  expect([...r.edges].sort()).toEqual([0, 1, 2]);
  expect([...r.steps].sort()).toEqual(["a", "c"]);
});

test("uacOptions is unique and numerically ordered", () => {
  const nodes = [["UAC 1.10"], ["UAC 1.2"], ["UAC 2.1", "UAC 1.2"]].map((u, i) => node(`n${i}`, { uac: u }));
  expect(uacOptions(nodes)).toEqual(["UAC 1.2", "UAC 1.10", "UAC 2.1"]);
});

test("carriesUac: null means every step", () => {
  const n = node("n", { uac: ["UAC 1.2"] });
  expect(carriesUac(n, null)).toBe(true);
  expect(carriesUac(n, "UAC 1.2")).toBe(true);
  expect(carriesUac(n, "UAC 1.3")).toBe(false);
});

test("badgesOf: UAC chips share their first word, then Q badges", () => {
  expect(badgesOf(node("n", { uac: ["UAC 1.2", "UAC 1.3"], q: ["2"] }))).toEqual([
    { kind: "uac", label: "UAC 1.2", text: "UAC 1.2" },
    { kind: "uac", label: "UAC 1.3", text: "1.3" },
    { kind: "question", q: "2", num: 2 },
  ]);
  expect(badgesOf(node("n", { kind: "question", uac: ["UAC 1.2"], q: ["2"] }))).toEqual([{ kind: "question", q: "2", num: 2 }]);
  expect(badgesOf(node("n", { kind: "question", q: ["1a"] }))).toEqual([{ kind: "question", q: "1a", num: null }]);
  expect(badgesOf(node("n"))).toEqual([]);
});

test("badgesOf shortens only when every label splits in two on the same first word", () => {
  const texts = (uac: string[]) =>
    badgesOf(node("n", { uac })).map((b) => (b.kind === "uac" ? b.text : ""));
  expect(texts(["UAC 1.2", "UAC 1.3", "NFR 2"])).toEqual(["UAC 1.2", "UAC 1.3", "NFR 2"]);
  expect(texts(["UAC", "UAC 1.2"])).toEqual(["UAC", "UAC 1.2"]);
  expect(texts(["UAC 1.2"])).toEqual(["UAC 1.2"]);
  expect(texts(["UAC 1.2", "UAC 1.3"])).toEqual(["UAC 1.2", "1.3"]);
});

test("an existing step keeps its Q badges and loses its UAC badges", () => {
  expect(badgesOf(node("n", { existing: "Views/History.cshtml", uac: ["UAC 1.2"], q: ["3"] }))).toEqual([
    { kind: "question", q: "3", num: 3 },
  ]);
});

test("notesTitle joins the notes and the existing screen", () => {
  expect(notesTitle(node("n", { note: ["drop or browse"], existing: "Views/History.cshtml" }))).toBe(
    "drop or browse · In the product today: Views/History.cshtml",
  );
  expect(notesTitle(node("n"))).toBeUndefined();
});

test("uacPattern matches the whole label only", () => {
  const re = uacPattern("UAC 1.2");
  expect(re.test("see UAC 1.2.")).toBe(true);
  expect(re.test("(uac1.2)")).toBe(true);
  for (const bad of ["UAC 1.20", "UAC 1.2.1", "XUAC 1.2"]) expect(re.test(bad)).toBe(false);
  expect(uacPattern("UAC (a)").test("see UAC (a) here")).toBe(true);
});

test("openQuestionNumbers reads the unanswered questions of a page", () => {
  const page: QuestionsRead = {
    state: "page", title: "t", page_path: "/p", text: PAGE, version: "v", answering_as: null, newer_on_wiki: false, store: "wiki",
  };
  expect(openQuestionNumbers(page)).toEqual(new Set([1, 4]));
  expect(openQuestionNumbers({ state: "no_questions_yet" }).size).toBe(0);
  expect(openQuestionNumbers(undefined).size).toBe(0);
});

test("the journeys read is a workspace read", () => {
  expect(WORKSPACE_READS.has("skill-journeys")).toBe(true);
  expect(generatorKeys.journeys("o", "f", null)).toEqual(["skill-journeys", "o", "f", null]);
});

const E = (from: string, to: string) => ({ from, to, points: [{ x: 0, y: 0 }, { x: 1, y: 1 }], label: null });
const graph = (edges: [string, string][]): JourneyGeometry => ({
  ...GEOMETRY,
  nodes: [...new Set(edges.flat())].map((id) => ({ ...GEOMETRY.nodes[0], id })),
  edges: edges.map(([a, b]) => E(a, b)),
});

test("routeTo keeps the steps that lead to the clicked step and nothing on a sibling branch", () => {
  const r = routeTo(GEOMETRY, "done");
  expect([...r.steps].sort()).toEqual(["done", "type"]);
  expect(r.steps.has("refuse")).toBe(false);
  expect(r.steps.has("ask")).toBe(false);
  const names = [...r.edges].map((i) => `${GEOMETRY.edges[i].from}>${GEOMETRY.edges[i].to}`).sort();
  expect(names).toContain("type>done");
  expect(names).toContain("type>type");
  expect(names).not.toContain("done>ask");
  expect(names).not.toContain("type>refuse");
});

test("routeTo lights only the steps that lead to the clicked step", () => {
  const g = graph([["a", "b"], ["b", "c"], ["c", "d"]]);
  const r = routeTo(g, "c");
  expect([...r.steps].sort()).toEqual(["a", "b", "c"]);
  expect([...r.edges].sort()).toEqual([0, 1]);
  expect(r.steps.has("d")).toBe(false);
  expect(r.edges.has(2)).toBe(false);
  expect([0, 1].map((i) => r.depth.get(i))).toEqual([0, 1]);
});

test("branches after the clicked step are not lit", () => {
  const g = graph([["a", "b"], ["b", "c"], ["b", "d"]]);
  const r = routeTo(g, "b");
  expect([...r.steps].sort()).toEqual(["a", "b"]);
  expect([...r.edges]).toEqual([0]);
});

test("a step reached by two branches lights both", () => {
  const g = graph([["a", "b"], ["a", "c"], ["b", "d"], ["c", "d"]]);
  const r = routeTo(g, "d");
  expect([...r.steps].sort()).toEqual(["a", "b", "c", "d"]);
  expect([...r.edges].sort()).toEqual([0, 1, 2, 3]);
});

test("a first step lights only itself", () => {
  const g = graph([["a", "b"], ["b", "c"]]);
  const r = routeTo(g, "a");
  expect([...r.steps]).toEqual(["a"]);
  expect(r.edges.size).toBe(0);
});

test("an edge that skips the chosen step is on no route to it", () => {
  const g = graph([["a", "b"], ["b", "c"], ["a", "c"]]);
  expect([...routeTo(g, "b").edges]).toEqual([0]);
});

test("routeTo depth is the longest way in, so a merge never runs backwards", () => {
  const g = graph([["s", "a"], ["a", "b"], ["b", "m"], ["s", "m"], ["m", "e"]]);
  const r = routeTo(g, "m");
  expect(r.depth.get(2)).toBe(2);
  expect(r.depth.get(3)).toBe(0);
  expect(r.edges.has(4)).toBe(false);
});

test("a cycle through the clicked step ends", () => {
  const g = graph([["a", "b"], ["b", "c"], ["c", "b"]]);
  const r = routeTo(g, "c");
  expect([...r.steps].sort()).toEqual(["a", "b", "c"]);
  expect(r.edges.size).toBe(3);
  for (const d of r.depth.values()) expect(Number.isFinite(d)).toBe(true);
  const closed = graph([["a", "b"], ["b", "c"], ["c", "a"]]);
  const rc = routeTo(closed, "b");
  expect(rc.edges.size).toBe(3);
  expect(rc.depth.get(1)).toBe(0);
  const back = graph([["s", "m"], ["m", "e"], ["e", "s"]]);
  const rb = routeTo(back, "m");
  expect(rb.edges.size).toBe(3);
  expect([...rb.depth.values()].every((d) => Number.isFinite(d))).toBe(true);
});
