import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import ChristmasDecor, { ChristmasCorner } from "../../../src/components/ChristmasDecor";
import { isNewYearsEve } from "../../../src/components/christmas/Fireworks";

const capture = vi.hoisted(() => ({ on: false }));
vi.mock("../../../src/dev/capture", () => ({ isCaptureMode: () => capture.on }));

const root = document.documentElement;
const css = readFileSync(resolve(__dirname, "../../../src/index.css"), "utf8").split(String.fromCharCode(13)).join("");
const rule = (sel: string) => {
  const at = css.lastIndexOf(`\n${sel} {`);
  return at < 0 ? "" : css.slice(at, css.indexOf("}", at));
};
const blockStart = css.indexOf("/* Christmas decorations");
const block = css.slice(blockStart, css.indexOf("/* ── Motion", blockStart));
const reduce = block.match(/@media \(prefers-reduced-motion: reduce\) \{(?:[^{}]|\{[^{}]*\})*\}/)?.[0] ?? "";

const local = (month: number, day: number) => new Date(2026, month - 1, day, 12, 0, 0);
const FAKE = ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] as const;
const stillMotion = () =>
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: q.includes("reduce"),
    media: q,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));

beforeEach(() => {
  capture.on = false;
  root.setAttribute("data-theme", "christmas");
});
afterEach(() => {
  root.removeAttribute("data-theme");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("isNewYearsEve is true on 31 December only", () => {
  expect(isNewYearsEve(local(12, 31))).toBe(true);
  expect(isNewYearsEve(local(12, 30))).toBe(false);
  expect(isNewYearsEve(local(1, 1))).toBe(false);
  expect(isNewYearsEve(local(11, 30))).toBe(false);
});

test("icicles hang with the lights, uneven, between the bulbs", () => {
  const { container } = render(<ChristmasDecor />);
  const lights = container.querySelector(".christmas-lights")!;
  const icicles = [...lights.querySelectorAll<HTMLElement>(".christmas-icicle")];
  expect(icicles.length).toBeGreaterThan(8);
  const heights = icicles.map((i) => parseFloat(i.style.height));
  expect(heights.every((h) => h >= 4 && h <= 12)).toBe(true);
  expect(new Set(heights).size).toBeGreaterThan(2);
  const bulbs = [...lights.querySelectorAll<HTMLElement>(".christmas-bulb")].map((b) => b.style.left);
  expect(icicles.some((i) => bulbs.includes(i.style.left))).toBe(false);
});

test("a drop falls from an icicle every 15-30 s and is gone after", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  const { container } = render(<ChristmasDecor random={() => 0} />);
  expect(container.querySelectorAll(".christmas-drop")).toHaveLength(0);
  act(() => void vi.advanceTimersByTime(15_000));
  expect(container.querySelectorAll(".christmas-drop")).toHaveLength(1);
  act(() => void vi.advanceTimersByTime(2000));
  expect(container.querySelectorAll(".christmas-drop")).toHaveLength(0);
});

test("under reduced motion the icicles stay but no drop is ever scheduled", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  stillMotion();
  const { container } = render(<ChristmasDecor random={() => 0} />);
  expect(container.querySelectorAll(".christmas-icicle").length).toBeGreaterThan(8);
  act(() => void vi.advanceTimersByTime(120_000));
  expect(container.querySelectorAll(".christmas-drop")).toHaveLength(0);
});

test("northern lights: four curtains and a haze behind the page, drawn from the three aurora tokens", () => {
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelectorAll(".christmas-aurora")).toHaveLength(1);
  expect(container.querySelectorAll(".christmas-curtain")).toHaveLength(4);
  expect(container.querySelectorAll(".christmas-aurora-haze")).toHaveLength(1);
  expect(container.querySelector(".christmas-aurora-anchor")?.getAttribute("aria-hidden")).toBe("true");
  const aurora = rule(".christmas-aurora");
  expect(aurora).toContain("z-index: -1");
  expect(aurora).toContain("pointer-events: none");
  expect(aurora).toContain("position: absolute");
  for (const n of [1, 2, 3]) {
    expect(css).toMatch(new RegExp(`:root\\[data-theme="christmas"\\] \\{[^}]*--christmas-aurora-${n}:`));
  }
  const curtain = rule(".christmas-curtain") + rule(".christmas-curtain::before");
  for (const n of [1, 2, 3]) expect(curtain).toContain(`--christmas-aurora-${n}`);
  expect(rule(".christmas-aurora-haze")).toContain("--christmas-aurora-3");
  // The cost stays modest: no animated filter, no big blur.
  expect(rule(".christmas-curtain::before")).toMatch(/filter: blur\([0-9.]+px\)/);
  expect(rule(".christmas-aurora-haze")).not.toContain("filter");
  expect(rule(".christmas-curtain")).not.toContain("filter");
  for (const n of ["christmas-aurora-sway", "christmas-aurora-shimmer"]) {
    const body = css.slice(css.indexOf(`@keyframes ${n} {`), css.indexOf("\n}\n", css.indexOf(`@keyframes ${n} {`)));
    const props = [...body.matchAll(/^\s+([a-z-]+):/gm)].map((m) => m[1]);
    expect(props.length, n).toBeGreaterThan(0);
    for (const p of props) expect(["transform", "opacity"], `${n} ${p}`).toContain(p);
  }
  expect(rule(".christmas-aurora-anchor")).toContain("position: relative");
  expect(rule(".christmas-aurora-anchor")).toContain("height: 0");
  expect(rule(".christmas-aurora-anchor")).not.toContain("z-index");
});

test("under reduced motion the curtains stand still and fainter", () => {
  expect(reduce).toMatch(/\.christmas-curtain[^{}]*\{[^}]*animation: none/);
  const m = reduce.match(/\.christmas-curtain \{[^}]*opacity: ([0-9.]+)/);
  expect(m).not.toBeNull();
  expect(Number(m![1])).toBeLessThan(0.4);
});

test("fireworks appear on 31 December, not on 30 December or 1 January", () => {
  for (const [m, d, shown] of [[12, 31, true], [12, 30, false], [1, 1, false]] as const) {
    vi.useFakeTimers({ toFake: [...FAKE] });
    vi.setSystemTime(local(m, d));
    const { container, unmount } = render(<ChristmasDecor random={() => 0.5} />);
    expect(container.querySelectorAll(".christmas-fireworks").length, `${m}/${d}`).toBe(shown ? 1 : 0);
    unmount();
    vi.useRealTimers();
  }
});

test("the first firework bursts about 10 s in, then every 40-60 s, each removed when over", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 31));
  const { container } = render(<ChristmasDecor random={() => 0} />);
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(0);
  act(() => void vi.advanceTimersByTime(10_000));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(1);
  expect(container.querySelectorAll(".christmas-burst .christmas-spark").length).toBeGreaterThan(6);
  act(() => void vi.advanceTimersByTime(3000));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(0);
  act(() => void vi.advanceTimersByTime(38_000));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(1);
});

test("fireworks start when the app, opened on 30 December, passes into 31 December", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(new Date(2026, 11, 30, 23, 59, 30));
  const { container } = render(<ChristmasDecor random={() => 0} />);
  expect(container.querySelectorAll(".christmas-fireworks")).toHaveLength(0);
  act(() => void vi.advanceTimersByTime(60_000));
  expect(container.querySelectorAll(".christmas-fireworks")).toHaveLength(1);
  act(() => void vi.advanceTimersByTime(10_000));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(1);
});

test("fireworks also notice the new day when the window regains focus", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 30));
  const { container } = render(<ChristmasDecor random={() => 0} />);
  vi.setSystemTime(local(12, 31));
  act(() => void window.dispatchEvent(new Event("focus")));
  expect(container.querySelectorAll(".christmas-fireworks")).toHaveLength(1);
});

test("no fireworks under reduced motion", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 31));
  stillMotion();
  const { container } = render(<ChristmasDecor random={() => 0} />);
  act(() => void vi.advanceTimersByTime(180_000));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(0);
});

test("unmounting mid-burst leaves no timer running", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 31));
  const { container, unmount } = render(<ChristmasDecor random={() => 0} />);
  act(() => void vi.advanceTimersByTime(51_000));
  expect(container.querySelectorAll(".christmas-burst").length + container.querySelectorAll(".christmas-drop").length).toBeGreaterThan(0);
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

test("every new class takes no click and no layout height", () => {
  for (const sel of [".christmas-icicle", ".christmas-drop", ".christmas-fireworks", ".christmas-aurora"]) {
    expect(rule(sel), sel).toContain("pointer-events: none");
    expect(rule(sel), sel).toContain("position:");
  }
  expect(reduce).toContain(".christmas-drop");
  expect(reduce).toContain(".christmas-fireworks");
});

test("the fireworks stop when midnight rolls into 1 January", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(new Date(2026, 11, 31, 23, 59, 30));
  const { container } = render(<ChristmasDecor random={() => 0.5} />);
  act(() => void vi.advanceTimersByTime(10_100));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(1);
  // Past midnight: the minute check turns them off and clears every burst.
  act(() => void vi.advanceTimersByTime(60_000));
  expect(new Date().getDate()).toBe(1);
  expect(container.querySelector(".christmas-fireworks")).toBeNull();
  act(() => void vi.advanceTimersByTime(300_000));
  expect(container.querySelectorAll(".christmas-burst")).toHaveLength(0);
});
