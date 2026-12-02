import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ChristmasCorner } from "../../../src/components/ChristmasDecor";
import { setSnowOff } from "../../../src/lib/snow";

const capture = vi.hoisted(() => ({ on: false }));
vi.mock("../../../src/dev/capture", () => ({ isCaptureMode: () => capture.on }));

const root = document.documentElement;
const css = readFileSync(resolve(__dirname, "../../../src/index.css"), "utf8").split(String.fromCharCode(13)).join("");

beforeEach(() => {
  capture.on = false;
  localStorage.clear();
  root.setAttribute("data-theme", "christmas");
});
afterEach(() => {
  root.removeAttribute("data-theme");
  root.classList.remove("christmas-snowcaps");
  document.body.innerHTML = "";
  localStorage.clear();
});

test("the snow-caps root class is on only with the theme on and snow on, and goes with them", async () => {
  const { unmount } = render(<ChristmasCorner />);
  expect(root.classList.contains("christmas-snowcaps")).toBe(true);
  await act(async () => setSnowOff(true));
  expect(root.classList.contains("christmas-snowcaps")).toBe(false);
  await act(async () => setSnowOff(false));
  expect(root.classList.contains("christmas-snowcaps")).toBe(true);
  await act(async () => root.setAttribute("data-theme", "halloween"));
  expect(root.classList.contains("christmas-snowcaps")).toBe(false);
  await act(async () => root.setAttribute("data-theme", "christmas"));
  expect(root.classList.contains("christmas-snowcaps")).toBe(true);
  unmount();
  expect(root.classList.contains("christmas-snowcaps")).toBe(false);
});

test("no root class in a docs capture", () => {
  capture.on = true;
  render(<ChristmasCorner />);
  expect(root.classList.contains("christmas-snowcaps")).toBe(false);
});

test("the caps are pseudo-elements that take no click and sit out of the layout", () => {
  // One shared rule for both caps: the dialog's and the rail's.
  const at = css.indexOf(".christmas-snowcaps .t-modal::before," + String.fromCharCode(10) + ".christmas-snowcaps nav:has(button[data-tour^=\"nav-\"])::before {");
  expect(at).toBeGreaterThan(-1);
  const shared = css.slice(at, css.indexOf("}", at));
  expect(shared).toContain("pointer-events: none");
  expect(shared).toContain("position: absolute");
  expect(shared).toContain('content: ""');
});

test("the rail's cap is scoped to the rail, not to every nav", () => {
  expect(css).not.toMatch(/\.christmas-snowcaps nav(::before)? \{/);
  expect(css).toContain('.christmas-snowcaps nav:has(button[data-tour^="nav-"]) {');
});

test("there are no stockings: no element and no style for one", () => {
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelector("[class*='stocking']")).toBeNull();
  expect(css).not.toMatch(/stocking/i);
});
