import { describe, expect, test, vi } from "vitest";
import { Scene, type ScenePalette } from "../../../src/components/christmas2027/scene";
import { fakeContext, seeded } from "./seeded";

const PALETTE: ScenePalette = { g: "g", G: "G", y: "y", r: "r", b: "b", w: "w", n: "n", N: "N", s: "s" };
const W = 1200;
const H = 700;
const LEFT = 200;

type Over = Partial<Parameters<Scene["step"]>[1]>;
const frame = (over: Over = {}) => ({ wind: 0, pile: [] as number[], w: W, h: H, left: LEFT, snowOn: true, ...over });
const run = (s: Scene, seconds: number, over: Over = {}) => {
  for (let i = 0; i < seconds * 10; i++) s.step(0.1, frame(over));
};
const full = Array.from({ length: 200 }, () => 6);

describe("the sleigh", () => {
  test("rises with the drift under it and settles back when the drift goes", () => {
    const s = new Scene(seeded());
    run(s, 1);
    expect(s.sleighRest).toBe(0);
    run(s, 10, { pile: full });
    expect(s.sleighRest).toBeGreaterThan(45);
    run(s, 10, { pile: full.map(() => 0) });
    expect(s.sleighRest).toBeLessThan(1);
  });

  test("goes back to the ground when snow is off, whatever the drift says", () => {
    const s = new Scene(seeded());
    run(s, 10, { pile: full });
    run(s, 10, { pile: full, snowOn: false });
    expect(s.sleighRest).toBeLessThan(1);
  });
});

describe("snow on the tree and the roof", () => {
  test("is shaken off once by the pointer", () => {
    const s = new Scene(seeded());
    run(s, 80);
    const tree = vi.fn();
    s.hover(W - 96, H - 60, tree);
    expect(tree.mock.calls.length).toBeGreaterThan(0);
    tree.mockClear();
    s.hover(W - 96, H - 60, tree);
    expect(tree).not.toHaveBeenCalled();

    const roof = vi.fn();
    const c = s.cabinBox();
    s.hover(c.x + c.w / 2, c.y + 30, roof);
    expect(roof.mock.calls.length).toBeGreaterThan(0);
    roof.mockClear();
    s.hover(c.x + c.w / 2, c.y + 30, roof);
    expect(roof).not.toHaveBeenCalled();
  });

  test("does not settle with snow off", () => {
    const s = new Scene(seeded());
    run(s, 80, { snowOn: false });
    const shed = vi.fn();
    s.hover(W - 96, H - 60, shed);
    const c = s.cabinBox();
    s.hover(c.x + c.w / 2, c.y + 30, shed);
    expect(shed).not.toHaveBeenCalled();
  });
});

describe("a narrow window", () => {
  test("under 420 px of content there is the tree and no cabin", () => {
    const s = new Scene(seeded());
    run(s, 2, { w: LEFT + 419 });
    expect(s.cabinBox()).toEqual({ x: 0, y: 0, w: 0, h: 0 });
    const { g, rects } = fakeContext();
    s.draw(g, PALETTE);
    // Wood lightness "N" is only in the cabin and the sleigh.
    expect(rects.some((r) => r.colour === "N")).toBe(false);
    expect(rects.some((r) => r.colour === "G")).toBe(true);
    run(s, 2, { w: LEFT + 420 });
    expect(s.cabinBox().w).toBeGreaterThan(0);
    s.draw(g, PALETTE);
    expect(rects.some((r) => r.colour === "N")).toBe(true);
  });

  test("zero and tiny sizes draw without a NaN", () => {
    const s = new Scene(seeded());
    for (const size of [0, 1, 40]) {
      run(s, 1, { w: size, h: size, left: 0, pile: [1] });
      s.celebrate();
      s.firework();
      s.hover(0, 0, () => {});
      const { g, rects } = fakeContext();
      s.draw(g, PALETTE);
      expect(rects.every((r) => Number.isFinite(r.x) && Number.isFinite(r.y))).toBe(true);
    }
    expect(Number.isFinite(s.sleighRest)).toBe(true);
  });
});

describe("the lights along the top", () => {
  // Everything the scene draws in the top 24 px: the title bar's height.
  const top = (w: number, left = LEFT) => {
    const s = new Scene(seeded());
    run(s, 1, { w, left });
    const { g, rects } = fakeContext();
    s.draw(g, PALETTE);
    return rects.filter((r) => r.y <= 24).map((r) => r.x);
  };

  test("clear the badge on the left and the window buttons on the right", () => {
    const xs = top(W, 400);
    expect(Math.min(...xs)).toBe(440);
    expect(Math.max(...xs)).toBeLessThanOrEqual(W - 150);
    expect(Math.max(...xs)).toBeGreaterThan(W - 160);
  });

  test("with the rail collapsed, still start past the window's title and badges", () => {
    expect(Math.min(...top(W, 56))).toBe(300);
    expect(Math.min(...top(W))).toBe(300);
  });

  test("are left out when there is under 80 px for them", () => {
    expect(top(400 + 40 + 150 + 80, 400).length).toBeGreaterThan(0);
    expect(top(400 + 40 + 150 + 79, 400)).toEqual([]);
    expect(top(300 + 150 + 79, 56)).toEqual([]);
  });
});

describe("bursts", () => {
  test("a celebration and a firework end by themselves", () => {
    const s = new Scene(seeded());
    run(s, 1);
    s.celebrate();
    expect(s.bursts).toBe(1);
    run(s, 2);
    expect(s.bursts).toBe(0);
    s.firework();
    run(s, 2);
    expect(s.bursts).toBe(1);
    run(s, 1);
    expect(s.bursts).toBe(0);
  });

  test("a firework opens in the top band and a celebration rises from the content's bottom centre", () => {
    const s = new Scene(seeded());
    run(s, 1);
    const paint = () => {
      const { g, rects } = fakeContext();
      s.draw(g, PALETTE);
      return rects;
    };
    s.firework();
    run(s, 1);
    // The bursts are drawn last: the sparks are the end of the list.
    const sparks = paint().slice(-16);
    expect(sparks).toHaveLength(16);
    expect(sparks.every((r) => r.y > 0 && r.y < 170)).toBe(true);
    run(s, 2);
    s.celebrate();
    run(s, 0.5);
    const centre = LEFT + (W - LEFT) / 2;
    const risen = paint().filter((r) => Math.abs(r.x - centre) <= 100 && r.y > H - 200);
    expect(risen.length).toBeGreaterThan(5);
  });
});
