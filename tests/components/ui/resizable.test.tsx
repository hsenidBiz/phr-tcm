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
