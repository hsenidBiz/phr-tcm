// CountTo: rolls up like a wheel from 0 as it starts to play, never moves
// under prefers-reduced-motion or in capture mode, is plain text at rest, and
// a screen reader only ever gets the value.

import { act, render } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const capture = vi.hoisted(() => ({ on: false }));
vi.mock("../../src/dev/capture", () => ({ isCaptureMode: () => capture.on }));
import CountTo, { COUNT_MS } from "../../src/components/CountTo";

/** The frames asked for and not yet run. */
let frames: Map<number, FrameRequestCallback>;
let nextId = 0;

beforeEach(() => {
  frames = new Map();
  capture.on = false;
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    nextId += 1;
    frames.set(nextId, cb);
    return nextId;
  });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => frames.delete(id));
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Runs the frames waiting now, at time `at` (ms). */
const frame = (at: number) =>
  act(() => {
    const now = [...frames.values()];
    frames.clear();
    for (const cb of now) cb(at);
  });

function reduceMotion() {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        matches: query.includes("reduce"),
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: () => {},
        removeEventListener: () => {},
        dispatchEvent: () => false,
      }) as unknown as MediaQueryList,
  );
}

/** The digits the columns are positioned on (the moving strip, when rolling). */
const shown = (el: HTMLElement) =>
  [...el.querySelectorAll("[data-shown]")].map((n) => n.getAttribute("data-shown")).join("");
/** The strips' transforms, one per column. */
const offsets = (el: HTMLElement) =>
  [...el.querySelectorAll<HTMLElement>("[data-shown] > span")].map((n) => n.style.transform);
/** What assistive technology gets: the text with aria-hidden parts left out. */
function heard(el: HTMLElement) {
  const copy = el.cloneNode(true) as HTMLElement;
  for (const h of copy.querySelectorAll("[aria-hidden]")) h.remove();
  return copy.textContent;
}
/** The strips are painted at the start digits, then moved a frame later. */
const go = () => {
  frame(0);
  frame(0);
};
/** The roll is over. */
const finish = () => act(() => void vi.advanceTimersByTime(COUNT_MS + 200));

function mount(value: number, play = true) {
  const view = render(
    <StrictMode>
      <div data-testid="n">
        <CountTo value={value} play={play} />
      </div>
    </StrictMode>,
  );
  const el = () => view.getByTestId("n");
  const rerender = (v: number, p = play) =>
    view.rerender(
      <StrictMode>
        <div data-testid="n">
          <CountTo value={v} play={p} />
        </div>
      </StrictMode>,
    );
  return { el, rerender };
}

test("rolls from 0: a strip per digit, aria-hidden, each moving to its digit", () => {
  const { el } = mount(130);
  expect(shown(el())).toBe("000");
  expect(offsets(el())).toEqual(["translateY(0%)", "translateY(0%)", "translateY(0%)"]);
  const roll = el().querySelector("[data-roll]")!;
  expect(roll.getAttribute("aria-hidden")).toBe("true");
  expect(el().querySelectorAll("[data-shown]")).toHaveLength(3);
  // One frame later is too early; the transition starts on the second.
  frame(0);
  expect(shown(el())).toBe("000");
  frame(0);
  expect(shown(el())).toBe("130");
  // Digit N shows when its strip is moved up N tenths of its height.
  expect(offsets(el())).toEqual(["translateY(-10%)", "translateY(-30%)", "translateY(0%)"]);
  const styles = [...el().querySelectorAll<HTMLElement>("[data-shown] > span")].map((n) => n.style.transition);
  for (const t of styles) expect(t).toContain(`transform ${COUNT_MS}ms`);
  // The rightmost column starts first; the leftmost no more than 80ms later.
  const delay = (t: string) => Number(/ (\d+)ms$/.exec(t)![1]);
  expect(delay(styles[2])).toBe(0);
  expect(delay(styles[0])).toBeGreaterThan(delay(styles[1]));
  expect(delay(styles[0])).toBeLessThanOrEqual(80);
  // Each strip holds 0 to 9.
  expect(el().querySelector("[data-shown] > span")!.textContent).toBe("0123456789");
});

test("at rest it is the plain value as text, with no strip", () => {
  const { el } = mount(130);
  go();
  expect(el().querySelector("[data-roll]")).not.toBeNull();
  finish();
  expect(el().textContent).toBe("130");
  expect(el().querySelector("[aria-hidden]")).toBeNull();
  expect(el().querySelector(".sr-only")).toBeNull();
  expect(frames.size).toBe(0);
});

test("a screen reader hears only the value while it rolls", () => {
  const { el } = mount(42);
  go();
  expect(heard(el())).toBe("42");
  expect(el().querySelector(".sr-only")!.textContent).toBe("42");
});

test("a re-render with the same value does not roll again", () => {
  const { el, rerender } = mount(7);
  go();
  finish();
  rerender(7);
  expect(el().textContent).toBe("7");
  expect(el().querySelector("[data-roll]")).toBeNull();
  expect(frames.size).toBe(0);
});

test("a new value rolls on from the digits on screen", () => {
  const { el, rerender } = mount(10);
  go();
  finish();
  rerender(20);
  expect(shown(el())).toBe("10");
  go();
  expect(shown(el())).toBe("20");
  expect(offsets(el())).toEqual(["translateY(-20%)", "translateY(0%)"]);
  finish();
  expect(el().textContent).toBe("20");
});

test("more digits than before add a leading column that rolls in from 0", () => {
  const { el, rerender } = mount(9);
  go();
  finish();
  rerender(120);
  expect(el().querySelectorAll("[data-shown]")).toHaveLength(3);
  expect(shown(el())).toBe("009");
  go();
  expect(shown(el())).toBe("120");
});

test("fewer digits than before leave fewer columns", () => {
  const { el, rerender } = mount(120);
  go();
  finish();
  rerender(5);
  expect(el().querySelectorAll("[data-shown]")).toHaveLength(1);
  expect(shown(el())).toBe("0");
  go();
  expect(shown(el())).toBe("5");
});

test("not playing shows the value; playing again rolls from 0", () => {
  const { el, rerender } = mount(5, false);
  expect(el().textContent).toBe("5");
  expect(el().querySelector("[data-roll]")).toBeNull();
  rerender(5, true);
  expect(shown(el())).toBe("0");
  go();
  finish();
  expect(el().textContent).toBe("5");
  rerender(5, false);
  rerender(5, true);
  expect(shown(el())).toBe("0");
});

test("under prefers-reduced-motion the value is there at once, with no strip", () => {
  reduceMotion();
  const { el, rerender } = mount(12);
  expect(el().textContent).toBe("12");
  expect(el().querySelector("[data-roll]")).toBeNull();
  rerender(30);
  expect(el().textContent).toBe("30");
  expect(el().querySelector("[data-roll]")).toBeNull();
  expect(frames.size).toBe(0);
});

test("in the docs' capture mode the value is there at once, with no strip", () => {
  capture.on = true;
  const { el } = mount(12);
  expect(el().textContent).toBe("12");
  expect(el().querySelector("[data-roll]")).toBeNull();
  expect(frames.size).toBe(0);
});

test("0 needs no roll", () => {
  const { el } = mount(0);
  expect(el().textContent).toBe("0");
  expect(el().querySelector("[data-roll]")).toBeNull();
});

test("unmounting mid-roll cancels the frames and the timer it asked for", () => {
  const view = render(<CountTo value={50} play />);
  frame(0);
  expect(frames.size).toBe(1);
  view.unmount();
  expect(frames.size).toBe(0);
  go();
  expect(vi.getTimerCount()).toBe(0);
});

test("reduced motion switched on mid-roll shows the value at once", () => {
  let reduce = false;
  const listeners = new Set<(e: MediaQueryListEvent) => void>();
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        get matches() {
          return query.includes("reduce") && reduce;
        },
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: (_: string, cb: (e: MediaQueryListEvent) => void) => listeners.add(cb),
        removeEventListener: (_: string, cb: (e: MediaQueryListEvent) => void) => listeners.delete(cb),
        dispatchEvent: () => false,
      }) as unknown as MediaQueryList,
  );
  const { el } = mount(80);
  go();
  expect(el().querySelector("[data-roll]")).not.toBeNull();
  reduce = true;
  act(() => {
    for (const cb of [...listeners]) cb({ matches: true } as MediaQueryListEvent);
  });
  expect(el().textContent).toBe("80");
  expect(el().querySelector("[data-roll]")).toBeNull();
  expect(listeners.size).toBe(0);
});
