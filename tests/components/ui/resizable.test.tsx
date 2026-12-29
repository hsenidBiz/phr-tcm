import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import {
  ResizableHandle,
  ResizablePanel,
  ResizablePanelGroup,
  shiftPanes,
} from "../../../src/components/ui/resizable";

const LIMITS = [
  { min: 20, max: 60 },
  { min: 0, max: 100 },
];

test("shiftPanes moves the line inside both panes' limits", () => {
  expect(shiftPanes([32, 68], LIMITS, 0, 10)).toEqual([42, 58]);
  expect(shiftPanes([32, 68], LIMITS, 0, -50)).toEqual([20, 80]);
  expect(shiftPanes([32, 68], LIMITS, 0, 90)).toEqual([60, 40]);
  // The neighbour's own limit counts too.
  expect(shiftPanes([50, 50], [{ min: 0, max: 100 }, { min: 40, max: 100 }], 0, 30)).toEqual([60, 40]);
});

function Split({ onLayout }: { onLayout?: (sizes: number[]) => void }) {
  return (
    <ResizablePanelGroup onLayout={onLayout}>
      <ResizablePanel defaultSize={32} minSize={20} maxSize={60}>
        left
      </ResizablePanel>
      <ResizableHandle aria-label="Resize" />
      <ResizablePanel>right</ResizablePanel>
    </ResizablePanelGroup>
  );
}

const line = () => screen.getByRole("separator", { name: "Resize" });
const sizes = () => [...document.querySelectorAll<HTMLElement>("[data-panel]")].map((p) => p.style.flexGrow);

test("arrow keys, Home, End and a double-click move the line", () => {
  const onLayout = vi.fn();
  render(<Split onLayout={onLayout} />);
  expect(sizes()).toEqual(["32", "68"]);
  expect(line()).toHaveAttribute("aria-valuenow", "32");

  fireEvent.keyDown(line(), { key: "ArrowRight" });
  expect(sizes()).toEqual(["37", "63"]);
  expect(onLayout).toHaveBeenLastCalledWith([37, 63]);
  fireEvent.keyDown(line(), { key: "ArrowLeft", shiftKey: true });
  expect(sizes()).toEqual(["27", "73"]);
  fireEvent.keyDown(line(), { key: "End" });
  expect(line()).toHaveAttribute("aria-valuenow", "60");
  fireEvent.keyDown(line(), { key: "Home" });
  expect(line()).toHaveAttribute("aria-valuenow", "20");
  fireEvent.doubleClick(line());
  expect(sizes()).toEqual(["32", "68"]);
});

test("stacked panes use the up and down arrows", () => {
  render(
    <ResizablePanelGroup direction="vertical">
      <ResizablePanel defaultSize={50}>top</ResizablePanel>
      <ResizableHandle aria-label="Resize" />
      <ResizablePanel>bottom</ResizablePanel>
    </ResizablePanelGroup>,
  );
  expect(line()).toHaveAttribute("aria-orientation", "horizontal");
  fireEvent.keyDown(line(), { key: "ArrowDown" });
  expect(sizes()).toEqual(["55", "45"]);
});

/** A group 1000 px wide, so ten pixels are one percent. */
function draggable(onLayout = vi.fn()) {
  render(<Split onLayout={onLayout} />);
  line().parentElement!.getBoundingClientRect = () => ({ width: 1000, height: 500 }) as DOMRect;
  return onLayout;
}

test.each(["pointerUp", "lostPointerCapture"] as const)(
  "a drag follows the pointer, selects no text, and settles once on %s",
  (end) => {
    const onLayout = draggable();
    fireEvent.pointerDown(line(), { button: 0, clientX: 320, pointerId: 1 });
    expect(document.body.style.userSelect).toBe("none");
    fireEvent.pointerMove(line(), { clientX: 420, pointerId: 1 });
    fireEvent.pointerMove(line(), { clientX: 470, pointerId: 1 });
    expect(sizes()).toEqual(["47", "53"]);
    // Nothing is stored while it moves.
    expect(onLayout).not.toHaveBeenCalled();

    fireEvent[end](line(), { pointerId: 1 });
    fireEvent.lostPointerCapture(line(), { pointerId: 1 });
    expect(onLayout).toHaveBeenCalledExactlyOnceWith([47, 53]);
    expect(document.body.style.userSelect).toBe("");
    fireEvent.pointerMove(line(), { clientX: 900, pointerId: 1 });
    expect(sizes()).toEqual(["47", "53"]);
  },
);

test("the line sits above the panes, so both halves of its grab strip work", () => {
  render(<Split />);
  expect(line().className).toContain("z-10");
});

test("a double-click goes to the pane's reset size, and each direction keeps its own", () => {
  const view = (direction: "horizontal" | "vertical") => (
    <ResizablePanelGroup direction={direction}>
      <ResizablePanel defaultSize={direction === "horizontal" ? 45 : 40} resetSize={32}>
        a
      </ResizablePanel>
      <ResizableHandle aria-label="Resize" />
      <ResizablePanel>b</ResizablePanel>
    </ResizablePanelGroup>
  );
  const { rerender } = render(view("horizontal"));
  fireEvent.doubleClick(line());
  expect(sizes()).toEqual(["32", "68"]);
  rerender(view("vertical"));
  expect(sizes()).toEqual(["40", "60"]);
  rerender(view("horizontal"));
  expect(sizes()).toEqual(["32", "68"]);
});
