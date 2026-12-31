import { describe, expect, test } from "vitest";
import { outlinePath, pathLength, type Pt } from "../../../../src/screens/TestCaseGenerator/journeys/shapeOutline";
import type { JourneyShape } from "../../../../src/screens/TestCaseGenerator/journeys/journeyKinds";

const pt = (x: number, y: number): Pt => ({ x, y });
const BOX = { x: 100, y: 200, w: 160, h: 56 };
const LEFT = pt(100, 228);
const RIGHT = pt(260, 228);
const TOP = pt(180, 200);
const BOTTOM = pt(180, 256);
const R = 6;

/** Distance from `p` to the true outline (not the polyline drawn for it). */
function off(shape: JourneyShape, p: Pt): number {
  const dx = Math.abs(p.x - (BOX.x + BOX.w / 2));
  const dy = Math.abs(p.y - (BOX.y + BOX.h / 2));
  const [a, b] = [BOX.w / 2, BOX.h / 2];
  if (shape === "diamond") return Math.abs(dx / a + dy / b - 1) * ((a * b) / Math.hypot(a, b));
  const r = shape === "pill" ? Math.min(a, b) : R;
  const qx = dx - (a - r);
  const qy = dy - (b - r);
  return Math.abs(Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r);
}

/** Every point, and the middle of every segment, sits on the outline. */
function expectOnOutline(shape: JourneyShape, path: Pt[]) {
  for (let i = 0; i < path.length; i++) {
    expect(off(shape, path[i])).toBeLessThan(1e-6);
    if (i === 0) continue;
    // A chord of an arc dips inside it, by under half a pixel.
    expect(off(shape, pt((path[i].x + path[i - 1].x) / 2, (path[i].y + path[i - 1].y) / 2))).toBeLessThan(0.5);
  }
}

describe("pathLength", () => {
  test("adds up the segments", () => {
    expect(pathLength([pt(0, 0), pt(3, 4), pt(3, 14)])).toBe(15);
    expect(pathLength([pt(1, 1)])).toBe(0);
    expect(pathLength([])).toBe(0);
  });
});

describe.each(["box", "pill", "diamond"] as const)("outlinePath round a %s", (shape) => {
  test("left to right: ends exact, every point on the outline, the tie goes clockwise (over the top)", () => {
    const path = outlinePath(shape, BOX, LEFT, RIGHT);
    expect(path[0]).toEqual(LEFT);
    expect(path[path.length - 1]).toEqual(RIGHT);
    expectOnOutline(shape, path);
    expect(Math.min(...path.map((p) => p.y))).toBeCloseTo(200, 6);
    expect(Math.max(...path.map((p) => p.y))).toBeCloseTo(228, 6);
    for (let i = 1; i < path.length; i++) expect(path[i].x).toBeGreaterThanOrEqual(path[i - 1].x - 1e-9);
  });

  test("left to bottom takes the shorter side", () => {
    const path = outlinePath(shape, BOX, LEFT, BOTTOM);
    expect(path[0]).toEqual(LEFT);
    expect(path[path.length - 1]).toEqual(BOTTOM);
    expectOnOutline(shape, path);
    for (const p of path) {
      expect(p.x).toBeLessThanOrEqual(180 + 1e-9);
      expect(p.y).toBeGreaterThanOrEqual(228 - 1e-9);
    }
  });

  test("reversed is the same way back", () => {
    const there = outlinePath(shape, BOX, LEFT, BOTTOM);
    const back = outlinePath(shape, BOX, BOTTOM, LEFT);
    expect(back[0]).toEqual(BOTTOM);
    expect(back[back.length - 1]).toEqual(LEFT);
    expect(back).toHaveLength(there.length);
    expect(pathLength(back)).toBeCloseTo(pathLength(there), 9);
  });

  test("the same point twice goes nowhere", () => {
    const path = outlinePath(shape, BOX, TOP, TOP);
    expect(path).toEqual([TOP, TOP]);
  });

  test("zero and non-finite sizes give just the two ends", () => {
    for (const box of [{ ...BOX, w: 0 }, { ...BOX, h: 0 }, { ...BOX, w: -1 }, { ...BOX, h: Number.NaN }, { ...BOX, w: Infinity }, { ...BOX, x: Number.NaN }]) {
      expect(outlinePath(shape, box, LEFT, RIGHT)).toEqual([LEFT, RIGHT]);
    }
  });
});

describe("outlinePath corners", () => {
  test("a diamond follows its vertices", () => {
    expect(outlinePath("diamond", BOX, LEFT, RIGHT)).toEqual([LEFT, TOP, RIGHT]);
    expect(outlinePath("diamond", BOX, LEFT, BOTTOM)).toEqual([LEFT, BOTTOM]);
  });

  test("a box's corner is rounded at 6 px, a pill's at half its height", () => {
    // Left middle to top middle: the straights plus a quarter circle.
    const quarter = (r: number) => 28 - r + (80 - r) + (Math.PI * r) / 2;
    expect(pathLength(outlinePath("box", BOX, LEFT, TOP))).toBeCloseTo(quarter(6), 0);
    expect(pathLength(outlinePath("pill", BOX, LEFT, TOP))).toBeCloseTo(quarter(28), 0);
  });

  test("an end off the outline joins it at the nearest point", () => {
    const from = pt(90, 228);
    expect(outlinePath("diamond", BOX, from, BOTTOM)).toEqual([from, LEFT, BOTTOM]);
  });
});
