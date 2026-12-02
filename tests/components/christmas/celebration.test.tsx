import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ChristmasCorner } from "../../../src/components/ChristmasDecor";
import { celebrate } from "../../../src/lib/celebrate";

vi.mock("../../../src/dev/capture", () => ({ isCaptureMode: () => false }));

const root = document.documentElement;
const FAKE = ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] as const;

beforeEach(() => {
  root.setAttribute("data-theme", "christmas");
  vi.useFakeTimers({ toFake: [...FAKE] });
});
afterEach(() => {
  root.removeAttribute("data-theme");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("a burst appears on celebrate() with the theme on, and is gone after about 1.5 s", () => {
  const { container } = render(<ChristmasCorner random={() => 0.5} />);
  expect(container.querySelector(".christmas-celebrate")).toBeNull();
  act(() => celebrate());
  expect(container.querySelectorAll(".christmas-confetti").length).toBeGreaterThan(0);
  expect(container.querySelectorAll(".christmas-confetti-star").length).toBeGreaterThan(0);
  expect(container.querySelector(".christmas-celebrate")?.getAttribute("aria-hidden")).toBe("true");
  act(() => void vi.advanceTimersByTime(1700));
  expect(container.querySelector(".christmas-celebrate")).toBeNull();
});

test("nothing happens with the theme off", () => {
  root.setAttribute("data-theme", "halloween");
  const { container } = render(<ChristmasCorner random={() => 0.5} />);
  act(() => celebrate());
  expect(container.innerHTML).toBe("");
});

test("nothing happens under reduced motion", () => {
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: q.includes("reduce"),
    media: q,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
  const { container } = render(<ChristmasCorner random={() => 0.5} />);
  act(() => celebrate());
  expect(container.querySelector(".christmas-confetti")).toBeNull();
});

test("switching the theme off stops listening and leaves no timer", () => {
  const { container, unmount } = render(<ChristmasCorner random={() => 0.5} />);
  act(() => celebrate());
  unmount();
  expect(vi.getTimerCount()).toBe(0);
  act(() => celebrate());
  expect(container.querySelector(".christmas-confetti")).toBeNull();
});
