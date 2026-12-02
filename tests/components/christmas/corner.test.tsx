import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ChristmasCorner } from "../../../src/components/ChristmasDecor";
import { countdownText } from "../../../src/components/christmas/CountdownTag";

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

beforeEach(() => {
  capture.on = false;
  root.setAttribute("data-theme", "christmas");
});
afterEach(() => {
  root.removeAttribute("data-theme");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("countdownText: the days, the day before, Christmas Day, the holidays, and nothing outside December", () => {
  expect(countdownText(local(12, 1))).toBe("24 days to go");
  expect(countdownText(local(12, 23))).toBe("2 days to go");
  expect(countdownText(local(12, 24))).toBe("1 day to go");
  expect(countdownText(local(12, 25))).toBe("Merry Christmas");
  expect(countdownText(local(12, 26))).toBe("Happy holidays");
  expect(countdownText(local(12, 31))).toBe("Happy holidays");
  expect(countdownText(local(11, 30))).toBeNull();
  expect(countdownText(local(1, 1))).toBeNull();
});

test("the corner has a star, a robin, footprints and the tag, only with the theme on", async () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelectorAll(".christmas-tree .christmas-star")).toHaveLength(1);
  expect(container.querySelectorAll(".christmas-robin")).toHaveLength(1);
  expect(container.querySelectorAll(".christmas-footprints")).toHaveLength(1);
  expect(container.querySelector(".christmas-tag")?.textContent).toBe("15 days to go");
  await act(async () => root.setAttribute("data-theme", "halloween"));
  expect(container.innerHTML).toBe("");
});

test("nothing renders in a docs capture, and the tag is absent outside December", () => {
  capture.on = true;
  const a = render(<ChristmasCorner />);
  expect(a.container.innerHTML).toBe("");
  a.unmount();
  capture.on = false;
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(local(11, 30));
  const b = render(<ChristmasCorner />);
  expect(b.container.querySelector(".christmas-tag")).toBeNull();
  expect(b.container.querySelector(".christmas-robin")).not.toBeNull();
});

test("the tag rolls over at midnight: once a minute and on focus", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(new Date(2026, 11, 24, 23, 59, 30));
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelector(".christmas-tag")?.textContent).toBe("1 day to go");
  act(() => void vi.advanceTimersByTime(60_000));
  expect(container.querySelector(".christmas-tag")?.textContent).toBe("Merry Christmas");
  vi.setSystemTime(new Date(2026, 11, 26, 8, 0, 0));
  act(() => void window.dispatchEvent(new Event("focus")));
  expect(container.querySelector(".christmas-tag")?.textContent).toBe("Happy holidays");
});

test("a glint lights one ornament for a moment, then ends; the robin hops and turns", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  const { container } = render(<ChristmasCorner random={() => 0} />);
  expect(container.querySelectorAll(".christmas-glint")).toHaveLength(0);
  act(() => void vi.advanceTimersByTime(5000));
  expect(container.querySelectorAll(".christmas-glint")).toHaveLength(1);
  expect(container.querySelector(".christmas-glint")?.classList.contains("christmas-ornament")).toBe(true);
  act(() => void vi.advanceTimersByTime(800));
  expect(container.querySelectorAll(".christmas-glint")).toHaveLength(0);
  const robin = container.querySelector(".christmas-robin")!;
  const body = container.querySelector(".christmas-robin-body")!;
  expect(body.classList.contains("is-left")).toBe(false);
  act(() => void vi.advanceTimersByTime(14_300));
  expect(robin.classList.contains("is-hop")).toBe(true);
  expect(body.classList.contains("is-left")).toBe(true);
  act(() => void vi.advanceTimersByTime(700));
  expect(robin.classList.contains("is-hop")).toBe(false);
});

test("under reduced motion nothing glints and the robin never hops", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: q.includes("reduce"),
    media: q,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
  const { container } = render(<ChristmasCorner random={() => 0} />);
  act(() => void vi.advanceTimersByTime(120_000));
  expect(container.querySelectorAll(".christmas-glint")).toHaveLength(0);
  expect(container.querySelector(".christmas-robin")!.classList.contains("is-hop")).toBe(false);
});

test("unmounting leaves no timer running", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  const { unmount } = render(<ChristmasCorner random={() => 0.5} />);
  act(() => void vi.advanceTimersByTime(5800));
  expect(vi.getTimerCount()).toBeGreaterThan(0);
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

test("the footprints hide on a narrow column", () => {
  const seen: { cb?: () => void } = {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(cb: () => void) {
        seen.cb = cb;
      }
      observe() {}
      disconnect() {}
    },
  );
  const host = document.createElement("div");
  document.body.appendChild(host);
  let width = 800;
  Object.defineProperty(host, "clientWidth", { get: () => width });
  const { container } = render(<ChristmasCorner />, { container: host });
  const prints = container.querySelector(".christmas-footprints")!;
  expect(prints.classList.contains("is-narrow")).toBe(false);
  width = 500;
  act(() => seen.cb?.());
  expect(prints.classList.contains("is-narrow")).toBe(true);
  expect(rule(".christmas-footprints.is-narrow")).toContain("display: none");
  host.remove();
});

test("every new class takes no click and no layout height, and reduced motion stills the movers", () => {
  for (const sel of [".christmas-star", ".christmas-glint", ".christmas-robin", ".christmas-footprints", ".christmas-tag"]) {
    expect(rule(sel), sel).toContain("pointer-events: none");
  }
  for (const sel of [".christmas-robin", ".christmas-footprints", ".christmas-tag"]) {
    expect(rule(sel), sel).toContain("position: absolute");
    expect(rule(sel), sel).toContain("z-index: 10");
  }
  for (const sel of [".christmas-star", ".christmas-glint", ".christmas-robin"]) {
    expect(reduce).toContain(sel);
  }
  expect(reduce).toMatch(/\.christmas-glint[^{}]*\{[^}]*animation: none/);
  expect(reduce).toMatch(/\.christmas-robin[^{}]*\{[^}]*animation: none/);
});

test("the prints keep a fixed size: no stretched viewBox, only their positions spread", () => {
  const { container } = render(<ChristmasCorner />);
  const svg = container.querySelector(".christmas-footprints")!;
  expect(svg.getAttribute("preserveAspectRatio")).toBeNull();
  expect(svg.getAttribute("viewBox")).toBeNull();
  const spots = [...svg.querySelectorAll("svg")];
  expect(spots.length).toBeGreaterThan(4);
  expect(spots.every((s) => /%$/.test(s.getAttribute("x") ?? ""))).toBe(true);
  expect(new Set(spots.map((s) => s.getAttribute("x"))).size).toBe(spots.length);
  const rx = [...svg.querySelectorAll("ellipse")].map((e) => e.getAttribute("rx"));
  expect(new Set(rx).size).toBe(1);
});

test("a glint brightens: lighter fill, never less opaque", () => {
  expect(rule(".christmas-glint")).toContain("fill: var(--color-text)");
  const at = css.indexOf("@keyframes christmas-glint {");
  const body = css.slice(at, css.indexOf("\n}\n", at));
  expect(body).not.toContain("opacity");
});

test("the first measure happens before paint, so a narrow column never flashes the prints", () => {
  const seen: { cb?: () => void } = {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(cb: () => void) {
        seen.cb = cb;
      }
      observe() {}
      disconnect() {}
    },
  );
  const host = document.createElement("div");
  document.body.appendChild(host);
  Object.defineProperty(host, "clientWidth", { get: () => 400 });
  // No act() flush of passive effects is needed: a layout effect has already run.
  const { container } = render(<ChristmasCorner />, { container: host });
  expect(container.querySelector(".christmas-footprints")!.classList.contains("is-narrow")).toBe(true);
  host.remove();
});
