import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ChristmasCorner } from "../../../src/components/ChristmasDecor";

vi.mock("../../../src/dev/capture", () => ({ isCaptureMode: () => false }));
const renders = vi.hoisted(() => ({ snow: 0 }));
vi.mock("../../../src/components/Snowfall", () => ({
  default: () => {
    renders.snow++;
    return null;
  },
}));

const root = document.documentElement;
beforeEach(() => {
  root.setAttribute("data-theme", "christmas");
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
  vi.setSystemTime(new Date(2026, 5, 10, 12));
});
afterEach(() => {
  root.removeAttribute("data-theme");
  vi.useRealTimers();
});

test("a glint re-renders the ornaments only, not the whole corner scene", () => {
  const { container } = render(<ChristmasCorner random={() => 0} />);
  const before = renders.snow;
  act(() => void vi.advanceTimersByTime(5100));
  expect(container.querySelectorAll(".christmas-glint")).toHaveLength(1);
  act(() => void vi.advanceTimersByTime(800));
  expect(container.querySelectorAll(".christmas-glint")).toHaveLength(0);
  expect(renders.snow).toBe(before);
});
