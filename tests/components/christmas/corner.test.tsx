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
  expect(countdownText(local(12, 1))).toBe("24 days to go till Christmas");
  expect(countdownText(local(12, 2))).toBe("23 days to go till Christmas");
  expect(countdownText(local(12, 23))).toBe("2 days to go till Christmas");
  expect(countdownText(local(12, 24))).toBe("1 day to go till Christmas");
  expect(countdownText(local(12, 25))).toBe("Merry Christmas");
  expect(countdownText(local(12, 26))).toBe("Happy holidays");
  expect(countdownText(local(12, 31))).toBe("Happy holidays");
  expect(countdownText(local(11, 30))).toBeNull();
  expect(countdownText(local(1, 1))).toBeNull();
});

test("the corner has a star, a robin and a bank of snow, only with the theme on; no tag until a press", async () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 10));
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelectorAll(".christmas-tree .christmas-star")).toHaveLength(1);
  expect(container.querySelectorAll(".christmas-robin")).toHaveLength(1);
  expect(container.querySelectorAll(".christmas-snowbank")).toHaveLength(1);
  expect(container.querySelector(".christmas-tag")).toBeNull();
  expect(container.querySelector(".christmas-footprints")).toBeNull();
  await act(async () => root.setAttribute("data-theme", "halloween"));
  expect(container.innerHTML).toBe("");
});

test("nothing renders in a docs capture", () => {
  capture.on = true;
  const a = render(<ChristmasCorner />);
  expect(a.container.innerHTML).toBe("");
});

test("the snow bank is decoration: aria-hidden, no clicks, no height of its own, thin, the drift colour", () => {
  const { container } = render(<ChristmasCorner />);
  const bank = container.querySelector(".christmas-snowbank")!;
  expect(bank.getAttribute("aria-hidden")).toBe("true");
  const r = rule(".christmas-snowbank");
  expect(r).toContain("pointer-events: none");
  expect(r).toContain("position: absolute");
  expect(r).toContain("bottom: 0");
  expect(r).toContain("z-index: 10");
  expect(r).not.toContain("animation");
  const height = Number(r.match(/height: (\d+)px/)?.[1]);
  expect(height).toBeGreaterThanOrEqual(10);
  expect(height).toBeLessThanOrEqual(16);
  // The same fill as the snowman's and the tree's drifts, not a colour of its own.
  expect(bank.querySelector("path")?.getAttribute("class")).toBe("christmas-drift");
  expect(rule(".christmas-drift")).toContain("fill: var(--color-text)");
  expect(rule(".christmas-snowbank-spark")).toContain("pointer-events: none");
  expect(bank.querySelectorAll(".christmas-snowbank-spark").length).toBeGreaterThan(0);
  // No timer, observer or listener belongs to it.
  expect(bank.querySelector("animate, animateTransform")).toBeNull();
});

// A press at (x, y) on `target`, as the browser would send it.
function press(target: Element, x: number, y: number, button = 0) {
  const e = new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: x, clientY: y, button });
  act(() => void target.dispatchEvent(e));
  return e;
}
const SNOWMAN_AT = { left: 100, top: 400, w: 90, h: 90 };
function mountWithSnowman(now?: () => Date) {
  const view = render(<ChristmasCorner now={now} />);
  const snowman = view.container.querySelector(".christmas-snowman")!;
  const { left, top, w, h } = SNOWMAN_AT;
  vi.spyOn(snowman, "getBoundingClientRect").mockReturnValue({
    left, top, right: left + w, bottom: top + h, width: w, height: h, x: left, y: top, toJSON: () => ({}),
  } as DOMRect);
  const plain = document.body.appendChild(document.createElement("div"));
  return { ...view, plain, onSnowman: () => press(plain, 140, 450), elsewhere: () => press(plain, 600, 100) };
}
const tag = (c: HTMLElement) => c.querySelector(".christmas-tag");

test("the tag is hidden until the snowman is pressed, then shows the exact words and goes after 5 s", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 2));
  const { container, plain, onSnowman } = mountWithSnowman();
  expect(tag(container)).toBeNull();
  onSnowman();
  expect(tag(container)?.textContent).toBe("23 days to go till Christmas");
  expect(tag(container)?.classList.contains("is-in")).toBe(true);
  act(() => void vi.advanceTimersByTime(4900));
  expect(tag(container)?.classList.contains("is-in")).toBe(true);
  act(() => void vi.advanceTimersByTime(200));
  // Fading out, then gone.
  expect(tag(container)?.classList.contains("is-out")).toBe(true);
  act(() => void vi.advanceTimersByTime(400));
  expect(tag(container)).toBeNull();
  plain.remove();
});

test("a press while the tag shows restarts the 5 seconds; a press during the fade brings it back", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 2));
  const { container, plain, onSnowman } = mountWithSnowman();
  onSnowman();
  act(() => void vi.advanceTimersByTime(4000));
  onSnowman();
  act(() => void vi.advanceTimersByTime(4000));
  expect(tag(container)?.classList.contains("is-in")).toBe(true);
  act(() => void vi.advanceTimersByTime(1100));
  expect(tag(container)?.classList.contains("is-out")).toBe(true);
  onSnowman();
  expect(tag(container)?.classList.contains("is-in")).toBe(true);
  act(() => void vi.advanceTimersByTime(1000));
  expect(tag(container)?.classList.contains("is-in")).toBe(true);
  plain.remove();
});

test("a press anywhere else, or on a control over the snowman, shows nothing", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 2));
  const { container, plain, elsewhere } = mountWithSnowman();
  elsewhere();
  press(plain, 140, 450, 2);
  expect(tag(container)).toBeNull();
  const button = document.body.appendChild(document.createElement("button"));
  press(button, 140, 450);
  expect(tag(container)).toBeNull();
  button.remove();
  plain.remove();
});

test("the words follow the local date at the press: the day before, Christmas Day, the holidays", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(new Date(2026, 11, 24, 23, 59, 30));
  const { container, plain, onSnowman } = mountWithSnowman();
  onSnowman();
  expect(tag(container)?.textContent).toBe("1 day to go till Christmas");
  act(() => void vi.advanceTimersByTime(5100));
  act(() => void vi.advanceTimersByTime(400));
  expect(tag(container)).toBeNull();
  vi.setSystemTime(new Date(2026, 11, 25, 0, 0, 5));
  onSnowman();
  expect(tag(container)?.textContent).toBe("Merry Christmas");
  act(() => void vi.advanceTimersByTime(5100));
  act(() => void vi.advanceTimersByTime(400));
  vi.setSystemTime(new Date(2026, 11, 26, 8, 0, 0));
  onSnowman();
  expect(tag(container)?.textContent).toBe("Happy holidays");
  plain.remove();
});

test("outside December a press on the snowman shows nothing", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(11, 30));
  const { container, plain, onSnowman } = mountWithSnowman();
  onSnowman();
  expect(tag(container)).toBeNull();
  expect(container.querySelector(".christmas-robin")).not.toBeNull();
  plain.remove();
});

test("under reduced motion the tag appears and disappears at once, with no fade", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 2));
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: q.includes("reduce"),
    media: q,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
  const { container, plain, onSnowman } = mountWithSnowman();
  onSnowman();
  expect(tag(container)?.textContent).toBe("23 days to go till Christmas");
  act(() => void vi.advanceTimersByTime(5001));
  expect(tag(container)).toBeNull();
  expect(reduce).toMatch(/\.christmas-tag \{[^}]*transition: none/);
  plain.remove();
});

test("the tag's timers go when the corner unmounts, and its press listener with it", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 2));
  const { onSnowman, unmount, plain } = mountWithSnowman();
  onSnowman();
  expect(vi.getTimerCount()).toBeGreaterThan(0);
  unmount();
  expect(vi.getTimerCount()).toBe(0);
  plain.remove();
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

test("every new class takes no click and no layout height, and reduced motion stills the movers", () => {
  for (const sel of [".christmas-star", ".christmas-glint", ".christmas-robin", ".christmas-snowbank", ".christmas-tag"]) {
    expect(rule(sel), sel).toContain("pointer-events: none");
  }
  for (const sel of [".christmas-robin", ".christmas-snowbank", ".christmas-tag"]) {
    expect(rule(sel), sel).toContain("position: absolute");
    expect(rule(sel), sel).toContain("z-index: 10");
  }
  for (const sel of [".christmas-star", ".christmas-glint", ".christmas-robin"]) {
    expect(reduce).toContain(sel);
  }
  expect(reduce).toMatch(/\.christmas-glint[^{}]*\{[^}]*animation: none/);
  expect(reduce).toMatch(/\.christmas-robin[^{}]*\{[^}]*animation: none/);
});

test("a glint brightens: lighter fill, never less opaque", () => {
  expect(rule(".christmas-glint")).toContain("fill: var(--color-text)");
  const at = css.indexOf("@keyframes christmas-glint {");
  const body = css.slice(at, css.indexOf("\n}\n", at));
  expect(body).not.toContain("opacity");
});

// The bank's drawn height (px) at fraction f of its width, from its declared
// path (M / L / C / Q segments, absolute, in a 400 x 14 box drawn 13px tall).
function bankThickness(d: string): (f: number) => number {
  const tokens = d.match(/[MLCQz]|-?\d+(?:\.\d+)?/g)!;
  const segs: { x0: number; y0: number; pts: number[][] }[] = [];
  let i = 0;
  let cx = 0;
  let cy = 0;
  while (i < tokens.length) {
    const c = tokens[i++];
    if (c === "z") break;
    const n = c === "C" ? 3 : c === "Q" ? 2 : 1;
    const pts: number[][] = [];
    for (let k = 0; k < n; k++) pts.push([Number(tokens[i++]), Number(tokens[i++])]);
    if (c !== "M") segs.push({ x0: cx, y0: cy, pts });
    [cx, cy] = pts[n - 1];
  }
  const h = Number(rule(".christmas-snowbank").match(/height: (\d+)px/)![1]);
  return (f) => {
    const x = f * 400;
    let best = 14;
    for (const { x0, y0, pts } of segs) {
      const all = [[x0, y0], ...pts];
      for (let t = 0; t <= 1; t += 0.01) {
        let p = all;
        while (p.length > 1) p = p.slice(1).map((q, j) => [p[j][0] + (q[0] - p[j][0]) * t, p[j][1] + (q[1] - p[j][1]) * t]);
        if (Math.abs(p[0][0] - x) < 2) best = Math.min(best, p[0][1]);
      }
    }
    return ((14 - best) * h) / 14;
  };
}

test("the snow bank is drawn with explicit segments (no reflected T), at least 3px thick across its width", () => {
  const { container } = render(<ChristmasCorner />);
  const d = container.querySelector(".christmas-snowbank path")!.getAttribute("d")!;
  expect(d).not.toMatch(/[Tt]/);
  const thick = bankThickness(d);
  for (let f = 0.01; f <= 0.99; f += 0.01) expect(thick(f), `at ${f.toFixed(2)}`).toBeGreaterThanOrEqual(3);
  // Between the ends it stands clearly: 5px or more.
  for (let f = 0.1; f <= 0.9; f += 0.01) expect(thick(f), `at ${f.toFixed(2)}`).toBeGreaterThanOrEqual(5);
});

test("the bank ends under the drifts' tails, not through them, and every sparkle is inside the snow", () => {
  const r = rule(".christmas-snowbank");
  expect(r).not.toMatch(/left: 0[;p]/);
  expect(r).not.toMatch(/right: 0[;p]/);
  expect(r).toMatch(/left: \d+px/);
  expect(r).toMatch(/right: \d+px/);
  const { container } = render(<ChristmasCorner />);
  const thick = bankThickness(container.querySelector(".christmas-snowbank path")!.getAttribute("d")!);
  for (const s of container.querySelectorAll<HTMLElement>(".christmas-snowbank-spark")) {
    const f = parseFloat(s.style.left) / 100;
    expect(parseFloat(s.style.bottom) + 2, s.style.left).toBeLessThanOrEqual(thick(f));
  }
});

test("the northern lights' field is 120% of the column wide, clipped by the column-wide box", () => {
  const { container } = render(<ChristmasCorner />);
  const field = container.querySelector(".christmas-aurora > .christmas-aurora-field");
  expect(field).not.toBeNull();
  expect(field!.querySelectorAll(".christmas-curtain")).toHaveLength(4);
  expect(rule(".christmas-aurora-field")).toMatch(/left: -10%/);
  expect(rule(".christmas-aurora-field")).toMatch(/right: -10%/);
  expect(rule(".christmas-aurora")).toContain("overflow: hidden");
  expect(rule(".christmas-aurora")).toMatch(/left: 0/);
});

test("a press during the tag's fade-out reverses the same fade: no keyframe restarts it from transparent", () => {
  vi.useFakeTimers({ toFake: [...FAKE] });
  vi.setSystemTime(local(12, 2));
  expect(css).not.toContain("christmas-tag-in");
  expect(rule(".christmas-tag")).toContain("opacity: 0");
  expect(rule(".christmas-tag.is-in")).toContain("opacity: 1");
  expect(rule(".christmas-tag")).toContain("transition: opacity");
  const { container, plain, onSnowman } = mountWithSnowman();
  onSnowman();
  const el = tag(container)!;
  act(() => void vi.advanceTimersByTime(5100));
  expect(tag(container)).toBe(el);
  expect(el.classList.contains("is-out")).toBe(true);
  onSnowman();
  // The same element goes back to is-in: the transition reverses from where it is.
  expect(tag(container)).toBe(el);
  expect(el.classList.contains("is-in")).toBe(true);
  plain.remove();
});
