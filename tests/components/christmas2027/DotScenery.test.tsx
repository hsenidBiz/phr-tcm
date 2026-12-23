import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { StrictMode } from "react";
import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import DotScenery from "../../../src/components/christmas2027/DotScenery";
import { Scene } from "../../../src/components/christmas2027/scene";
import { SnowField } from "../../../src/components/christmas2027/snowField";
import { celebrate } from "../../../src/lib/celebrate";
import { setSnowOff } from "../../../src/lib/snow";
import { fakeContext, seeded } from "./seeded";

const capture = vi.hoisted(() => ({ on: false }));
vi.mock("../../../src/dev/capture", () => ({ isCaptureMode: () => capture.on }));

const root = document.documentElement;
const FAKE = [
  "requestAnimationFrame",
  "cancelAnimationFrame",
  "setTimeout",
  "clearTimeout",
  "setInterval",
  "clearInterval",
  "Date",
] as const;
const at = (month: number, day: number) => new Date(2027, month - 1, day, 12);
const ahead = (ms: number) => act(() => void vi.advanceTimersByTime(ms));
const press = (x: number, y: number) =>
  act(() => void document.body.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, clientX: x, clientY: y })));
const move = (x: number, y: number) =>
  act(() => void window.dispatchEvent(new MouseEvent("pointermove", { clientX: x, clientY: y })));

let hidden = false;
function setHidden(value: boolean) {
  hidden = value;
  act(() => void document.dispatchEvent(new Event("visibilitychange")));
}
function reducedMotion() {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query.includes("reduce"),
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
}

let canvas = fakeContext();

beforeEach(() => {
  capture.on = false;
  hidden = false;
  canvas = fakeContext();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() => canvas.g as never);
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  // jsdom does no layout: a fixed element is where its own style puts it.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const s = (this as HTMLElement).style;
    const n = (v: string | undefined) => parseFloat(v ?? "") || 0;
    const [left, top, width, height] = [n(s?.left), n(s?.top), n(s?.width), n(s?.height)];
    return { left, top, width, height, right: left + width, bottom: top + height, x: left, y: top } as DOMRect;
  });
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(at(12, 10));
  root.setAttribute("data-theme", "christmas-2027");
});
afterEach(() => {
  root.removeAttribute("data-theme");
  setSnowOff(false);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const view = (now?: () => Date) => render(<DotScenery random={seeded(5)} now={now} />);

describe("where it shows", () => {
  test("only under its own theme, following the theme live, hidden from readers", async () => {
    root.setAttribute("data-theme", "christmas");
    const { container } = view();
    expect(container.innerHTML).toBe("");
    await act(async () => root.setAttribute("data-theme", "christmas-2027"));
    const el = container.querySelector("canvas.dots-canvas")!;
    expect(el.getAttribute("aria-hidden")).toBe("true");
    expect(container.querySelector(".dots-decor")!.getAttribute("aria-hidden")).toBe("true");
    await act(async () => root.removeAttribute("data-theme"));
    expect(container.innerHTML).toBe("");
  });

  test("never in a docs capture", () => {
    capture.on = true;
    const step = vi.spyOn(Scene.prototype, "step");
    const { container } = view();
    ahead(1000);
    expect(container.innerHTML).toBe("");
    expect(step).not.toHaveBeenCalled();
  });

  test("the canvas takes no click and sits where the other scenery does", () => {
    const css = readFileSync(resolve(__dirname, "../../../src/index.css"), "utf8").replace(/\r/g, "");
    const rule = css.slice(css.indexOf("\n.dots-canvas {"), css.indexOf("}", css.indexOf("\n.dots-canvas {")));
    expect(rule).toContain("position: fixed");
    expect(rule).toContain("pointer-events: none");
    expect(rule).toContain("z-index: 10");
  });

  test("a canvas that cannot draw is harmless", () => {
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() => null);
    const { container } = view();
    ahead(1000);
    move(5, 5);
    expect(container.querySelector("canvas")).toBeTruthy();
    expect(vi.getTimerCount()).toBe(0);
  });

  test("the canvas is as sharp as the screen", () => {
    vi.stubGlobal("devicePixelRatio", 2);
    const { container } = view();
    expect(container.querySelector("canvas")!.width).toBe(window.innerWidth * 2);
    expect(container.querySelector("canvas")!.height).toBe(window.innerHeight * 2);
  });
});

describe("running and stopping", () => {
  test("draws at about 30 frames a second", () => {
    view();
    const step = vi.spyOn(Scene.prototype, "step");
    ahead(1000);
    expect(step.mock.calls.length).toBeGreaterThan(20);
    expect(step.mock.calls.length).toBeLessThanOrEqual(32);
  });

  test("schedules nothing while the window is hidden, and picks up without a jump", () => {
    view();
    ahead(200);
    setHidden(true);
    expect(vi.getTimerCount()).toBe(0);
    const step = vi.spyOn(Scene.prototype, "step");
    ahead(3 * 3600 * 1000);
    expect(step).not.toHaveBeenCalled();
    setHidden(false);
    ahead(100);
    expect(step.mock.calls.length).toBeGreaterThan(0);
    expect(step.mock.calls.length).toBeLessThanOrEqual(4);
    for (const [dt] of step.mock.calls) expect(dt).toBeLessThanOrEqual(0.1);
  });

  test("leaving the theme stops every frame, timer and listener", async () => {
    render(
      <StrictMode>
        <DotScenery random={seeded(5)} />
      </StrictMode>,
    );
    ahead(200);
    await act(async () => root.removeAttribute("data-theme"));
    const step = vi.spyOn(Scene.prototype, "step");
    const sweep = vi.spyOn(SnowField.prototype, "sweep");
    const burst = vi.spyOn(Scene.prototype, "celebrate");
    expect(vi.getTimerCount()).toBe(0);
    move(10, 700);
    move(60, 700);
    act(() => celebrate());
    setHidden(false);
    act(() => void window.dispatchEvent(new Event("resize")));
    ahead(1000);
    expect(step).not.toHaveBeenCalled();
    expect(sweep).not.toHaveBeenCalled();
    expect(burst).not.toHaveBeenCalled();
  });
});

describe("the snow", () => {
  test("the pointer sweeps it", () => {
    view();
    const sweep = vi.spyOn(SnowField.prototype, "sweep");
    move(10, 700);
    move(60, 700);
    expect(sweep).toHaveBeenCalledWith(10, 700, 60, 700);
  });

  test("the Snow switch takes the flakes and drifts at once and leaves the scene", () => {
    view();
    ahead(500);
    const draw = vi.spyOn(SnowField.prototype, "draw");
    const clear = vi.spyOn(SnowField.prototype, "clear");
    const sweep = vi.spyOn(SnowField.prototype, "sweep");
    const scene = vi.spyOn(Scene.prototype, "draw");
    act(() => setSnowOff(true));
    expect(clear).toHaveBeenCalled();
    ahead(500);
    move(10, 700);
    move(60, 700);
    expect(draw).not.toHaveBeenCalled();
    expect(sweep).not.toHaveBeenCalled();
    expect(scene).toHaveBeenCalled();
    act(() => setSnowOff(false));
    ahead(100);
    expect(draw).toHaveBeenCalled();
  });

  test("reduced motion: one still picture, redrawn on resize, and no snow", () => {
    reducedMotion();
    const draw = vi.spyOn(Scene.prototype, "draw");
    const snow = vi.spyOn(SnowField.prototype, "draw");
    view(() => at(12, 31));
    expect(draw).toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
    const burst = vi.spyOn(Scene.prototype, "celebrate");
    const firework = vi.spyOn(Scene.prototype, "firework");
    draw.mockClear();
    act(() => celebrate());
    ahead(60_000);
    expect(draw).not.toHaveBeenCalled();
    act(() => void window.dispatchEvent(new Event("resize")));
    expect(draw).toHaveBeenCalledTimes(1);
    expect(snow).not.toHaveBeenCalled();
    expect(burst).not.toHaveBeenCalled();
    expect(firework).not.toHaveBeenCalled();
  });
});

describe("the extras", () => {
  test("a press on the cabin shows the days to Christmas above it, reduced motion or not", () => {
    for (const reduced of [false, true]) {
      if (reduced) reducedMotion();
      const { container, unmount } = view(() => at(12, 10));
      const cabin = container.querySelector<HTMLElement>(".dots-cabin")!;
      expect(cabin.style.width).toBe("108px");
      expect(container.querySelector(".christmas-tag")).toBeNull();
      press(parseFloat(cabin.style.left) + 20, parseFloat(cabin.style.top) + 40);
      expect(container.querySelector(".dots-tag-anchor .christmas-tag")!.textContent).toBe(
        "15 days to go till Christmas",
      );
      const anchor = container.querySelector<HTMLElement>(".dots-tag-anchor")!;
      expect(anchor.style.top).toBe(cabin.style.top);
      unmount();
    }
  });

  test("a full upload sets off the burst, unless the window is hidden", () => {
    view();
    const burst = vi.spyOn(Scene.prototype, "celebrate");
    act(() => celebrate());
    expect(burst).toHaveBeenCalledTimes(1);
    setHidden(true);
    act(() => celebrate());
    expect(burst).toHaveBeenCalledTimes(1);
  });

  test("New Year's Eve: a firework after 10 s, then every 40-60 s", () => {
    const firework = vi.spyOn(Scene.prototype, "firework");
    view(() => at(12, 31));
    ahead(9000);
    expect(firework).not.toHaveBeenCalled();
    ahead(2000);
    expect(firework).toHaveBeenCalledTimes(1);
    ahead(38_000);
    expect(firework).toHaveBeenCalledTimes(1);
    ahead(24_000);
    expect(firework).toHaveBeenCalledTimes(2);
  });

  test("the date is re-read: none on the 30th, and they start when the 31st comes", () => {
    let today = at(12, 30);
    const now = () => today;
    const firework = vi.spyOn(Scene.prototype, "firework");
    view(now);
    ahead(30_000);
    expect(firework).not.toHaveBeenCalled();
    today = at(12, 31);
    ahead(11_000);
    expect(firework).toHaveBeenCalledTimes(1);
  });
});
