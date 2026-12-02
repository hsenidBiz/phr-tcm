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
const rule = (sel: string) => {
  const at = css.lastIndexOf(`\n${sel} {`);
  return at < 0 ? "" : css.slice(at, css.indexOf("}", at));
};

const ITEMS = ["pbi", "queue", "upload", "settings"];

/** A stand-in for the rail: the same nav, data-tour and aria-current the
 * Sidebar gives its screen buttons. */
function mountRail(current: string) {
  const nav = document.createElement("nav");
  for (const id of ITEMS) {
    const b = document.createElement("button");
    b.setAttribute("data-tour", `nav-${id}`);
    if (id === current) b.setAttribute("aria-current", "page");
    nav.appendChild(b);
  }
  const close = document.createElement("button");
  close.setAttribute("aria-label", "Close sidebar");
  nav.appendChild(close);
  document.body.appendChild(nav);
  return nav;
}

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
  const at = css.indexOf(".christmas-snowcaps .t-modal::before," + String.fromCharCode(10) + ".christmas-snowcaps nav::before {");
  expect(at).toBeGreaterThan(-1);
  const shared = css.slice(at, css.indexOf("}", at));
  expect(shared).toContain("pointer-events: none");
  expect(shared).toContain("position: absolute");
  expect(shared).toContain('content: ""');
});

test("one stocking per rail screen button, exactly one current, none for the close button", () => {
  mountRail("queue");
  const { container } = render(<ChristmasCorner />);
  const stockings = container.querySelectorAll(".christmas-stocking");
  expect(stockings).toHaveLength(ITEMS.length);
  const current = container.querySelectorAll(".christmas-stocking.is-current");
  expect(current).toHaveLength(1);
  expect(stockings[1]).toBe(current[0]);
  expect(current[0].querySelector(".christmas-stocking-gift")).not.toBeNull();
  expect(container.querySelectorAll(".christmas-stocking-gift")).toHaveLength(1);
});

test("the current stocking follows the active screen", async () => {
  const nav = mountRail("pbi");
  const { container } = render(<ChristmasCorner />);
  expect(container.querySelector(".christmas-stocking.is-current")).toBe(container.querySelectorAll(".christmas-stocking")[0]);
  await act(async () => {
    nav.querySelector('[data-tour="nav-pbi"]')?.removeAttribute("aria-current");
    nav.querySelector('[data-tour="nav-upload"]')?.setAttribute("aria-current", "page");
    await new Promise((r) => setTimeout(r, 50));
  });
  expect(container.querySelector(".christmas-stocking.is-current")).toBe(container.querySelectorAll(".christmas-stocking")[2]);
  expect(container.querySelectorAll(".christmas-stocking.is-current")).toHaveLength(1);
});

test("stockings are decoration: aria-hidden, no clicks, fixed so they take no layout", () => {
  mountRail("pbi");
  const { container } = render(<ChristmasCorner />);
  const layer = container.querySelector(".christmas-stockings");
  expect(layer?.getAttribute("aria-hidden")).toBe("true");
  for (const s of container.querySelectorAll(".christmas-stocking")) expect(s.closest("[aria-hidden='true']")).not.toBeNull();
  for (const sel of [".christmas-stockings", ".christmas-stocking"]) {
    expect(rule(sel), sel).toContain("pointer-events: none");
  }
  expect(rule(".christmas-stocking")).toContain("position: fixed");
});

test("no stockings with the theme off or in a capture, and no animation on them", async () => {
  mountRail("pbi");
  capture.on = true;
  const a = render(<ChristmasCorner />);
  expect(a.container.querySelector(".christmas-stocking")).toBeNull();
  a.unmount();
  capture.on = false;
  const b = render(<ChristmasCorner />);
  expect(b.container.querySelectorAll(".christmas-stocking").length).toBeGreaterThan(0);
  await act(async () => root.setAttribute("data-theme", "halloween"));
  expect(b.container.querySelector(".christmas-stocking")).toBeNull();
  expect(rule(".christmas-stocking")).not.toContain("animation");
});
