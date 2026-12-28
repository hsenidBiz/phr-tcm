import { describe, expect, test } from "vitest";
import { MAX_ROWS, SnowField } from "../../../src/components/christmas2027/snowField";
import { fakeContext, seeded } from "./seeded";

function field(w = 400, h = 300, seed = 3) {
  const f = new SnowField(seeded(seed));
  f.resize(w, h);
  return f;
}
const run = (f: SnowField, seconds: number) => {
  for (let i = 0; i < seconds * 10; i++) f.step(0.1);
};
const total = (p: readonly number[]) => p.reduce((a, b) => a + b, 0);

describe("the drifts", () => {
  test("fill, and never pass their own cap or 10 rows", () => {
    const f = field();
    expect(total(f.pile)).toBe(0);
    run(f, 900);
    expect(total(f.pile)).toBeGreaterThan(f.pile.length * 2);
    f.pile.forEach((rows, c) => {
      expect(rows).toBeLessThanOrEqual(f.cap[c]);
      expect(rows).toBeLessThanOrEqual(MAX_ROWS);
    });
    expect(new Set(f.cap).size).toBeGreaterThan(1);
  });

  test("a sweep lowers only the columns near the pointer, and they refill", () => {
    const f = field();
    run(f, 900);
    const before = [...f.pile];
    f.sweep(100, 297, 140, 297);
    const changed = f.pile.flatMap((rows, c) => (rows !== before[c] ? [c] : []));
    expect(changed.length).toBeGreaterThan(0);
    for (const c of changed) {
      expect(f.pile[c]).toBeLessThan(before[c]);
      expect(c * 8).toBeGreaterThanOrEqual(100 - 32);
      expect(c * 8).toBeLessThanOrEqual(140 + 32 + 4);
    }
    expect(f.puffs.length).toBeGreaterThan(0);
    const swept = total(f.pile);
    run(f, 120);
    expect(total(f.pile)).toBeGreaterThan(swept);
  });

  test("sweeping high above the drift changes nothing", () => {
    const f = field();
    run(f, 900);
    const before = [...f.pile];
    f.sweep(0, 20, 400, 20);
    expect(f.pile).toEqual(before);
    expect(f.puffs).toHaveLength(0);
  });

  test("clear empties the drifts and the loose dots at once", () => {
    const f = field();
    run(f, 300);
    f.shed(10, 10);
    f.clear();
    expect(total(f.pile)).toBe(0);
    expect(f.puffs).toHaveLength(0);
  });

  test("loose dots never pass 400, shed or swept", () => {
    const f = field(2000, 300);
    for (let i = 0; i < 1000; i++) f.shed(50, 50);
    expect(f.puffs).toHaveLength(400);
    run(f, 900);
    f.sweep(0, 299, 2000, 299);
    expect(f.puffs.length).toBeLessThanOrEqual(400);
  });
});

describe("the wind", () => {
  test("is still at first, then a gust starts and dies down", () => {
    const f = field();
    run(f, 7);
    expect(f.wind).toBe(0);
    let peak = 0;
    for (let i = 0; i < 200; i++) {
      f.step(0.1);
      peak = Math.max(peak, Math.abs(f.wind));
    }
    expect(peak).toBeGreaterThan(30);
    let calm = false;
    for (let i = 0; i < 300 && !calm; i++) {
      f.step(0.1);
      calm = Math.abs(f.wind) < 1;
    }
    expect(calm).toBe(true);
  });
});

describe("the edges", () => {
  test("flakes stay inside the width after 5 minutes", () => {
    const f = field(120, 200);
    run(f, 300);
    for (const k of f.flakes) {
      expect(k.x).toBeGreaterThanOrEqual(0);
      expect(k.x).toBeLessThan(120);
      expect(Number.isFinite(k.y)).toBe(true);
    }
  });

  test("zero and tiny sizes are harmless, and the drifts survive a zero size", () => {
    const empty = field(0, 0);
    run(empty, 30);
    empty.sweep(0, 0, 5, 5);
    empty.draw(fakeContext().g, "white");
    expect(empty.pile.every(Number.isFinite)).toBe(true);
    const f = field();
    run(f, 900);
    const before = [...f.pile];
    f.resize(0, 0);
    run(f, 30);
    f.resize(400, 300);
    expect(f.pile).toEqual(before);
    for (const size of [1, 3, 9]) {
      f.resize(size, size);
      run(f, 30);
      expect(f.pile.every(Number.isFinite)).toBe(true);
      expect(f.flakes.every((k) => Number.isFinite(k.x) && Number.isFinite(k.y))).toBe(true);
    }
  });

  test("a resize keeps the drift heights column by column", () => {
    const f = field();
    run(f, 900);
    const before = [...f.pile];
    f.resize(800, 300);
    expect(f.pile.slice(0, 40)).toEqual(before.slice(0, 40).map((v, c) => Math.min(v, f.cap[c])));
  });

  test("a long gap moves no more than a tenth of a second", () => {
    const f = field();
    const before = f.flakes.map((k) => k.y);
    f.step(3600);
    f.flakes.forEach((k, i) => {
      if (k.y >= before[i]) expect(k.y - before[i]).toBeLessThanOrEqual(5);
    });
  });

  test("draws its dots in the colour it is given", () => {
    const f = field();
    const { g, rects } = fakeContext();
    f.draw(g, "rgb(1, 2, 3)");
    expect(rects.length).toBe(f.flakes.length);
    expect(rects.every((r) => r.colour === "rgb(1, 2, 3)")).toBe(true);
    expect(g.globalAlpha).toBe(1);
  });
});
