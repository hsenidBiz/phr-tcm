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

test("northern lights sit behind the page, drawn from the two aurora tokens", () => {
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelectorAll(".christmas-aurora")).toHaveLength(1);
  const aurora = rule(".christmas-aurora");
  expect(aurora).toContain("z-index: -1");
  expect(aurora).toContain("pointer-events: none");
  expect(aurora).toContain("position: absolute");
  expect(css).toMatch(/:root\[data-theme="christmas"\] \{[^}]*--christmas-aurora-1:/);
  expect(css).toMatch(/:root\[data-theme="christmas"\] \{[^}]*--christmas-aurora-2:/);
  const band = rule(".christmas-aurora-band");
  expect(band).toContain("--christmas-aurora-1");
  expect(band).toContain("--christmas-aurora-2");
  expect(reduce).toMatch(/\.christmas-aurora-band[^{}]*\{[^}]*animation: none/);
  expect(rule(".christmas-aurora-anchor")).toContain("position: relative");
  expect(rule(".christmas-aurora-anchor")).toContain("height: 0");
  expect(rule(".christmas-aurora-anchor")).not.toContain("z-index");
  const fainter = (sel: string, base: number) => {
    const m = reduce.match(new RegExp(`${sel} \{[^}]*opacity: ([0-9.]+)`));
    expect(m, sel).not.toBeNull();
    expect(Number(m![1]), sel).toBeLessThan(base);
  };
  fainter("\.christmas-aurora-band", 0.22);
  fainter("\.christmas-aurora-band-2", 0.14);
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
