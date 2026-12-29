import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, test, vi } from "vitest";
import { TreeView, type TreeNode } from "../../../src/components/ui/tree-view";

const ITEMS: TreeNode[] = [
  {
    id: "1",
    label: "Alpha",
    children: [
      { id: "1/0", label: "Build", children: [{ id: "1/0/0", label: "Compile" }] },
      { id: "1/1", label: "Test", meta: "5s", tone: "danger" },
    ],
  },
  { id: "2", label: "Beta", children: [{ id: "2/0", label: "Deploy" }] },
];

function Host({ onSelect = () => {} }: { onSelect?: (id: string) => void }) {
  const [open, setOpen] = useState<string[]>([]);
  const [picked, setPicked] = useState<string | null>(null);
  return (
    <TreeView
      aria-label="Things"
      items={ITEMS}
      expanded={open}
      onExpandedChange={setOpen}
      selected={picked}
      onSelect={(id) => {
        setPicked(id);
        onSelect(id);
      }}
    />
  );
}

const row = (name: string) => screen.getByRole("treeitem", { name });
const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key });
const focused = () => document.activeElement;

test("one tab stop, and the arrows move, open and close", () => {
  render(<Host />);
  expect(screen.getAllByRole("treeitem").filter((r) => r.tabIndex === 0)).toHaveLength(1);
  row("Alpha").focus();

  press("ArrowRight");
  expect(row("Alpha")).toHaveAttribute("aria-expanded", "true");
  press("ArrowRight");
  expect(focused()).toBe(row("Build"));
  press("ArrowDown");
  expect(focused()).toBe(row("Test"));
  press("ArrowUp");
  press("ArrowLeft");
  expect(focused()).toBe(row("Alpha"));
  press("ArrowLeft");
  expect(row("Alpha")).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("treeitem", { name: "Build" })).toBeNull();
});

test("Home, End, * and typing a name", () => {
  render(<Host />);
  row("Alpha").focus();
  press("End");
  expect(focused()).toBe(row("Beta"));
  press("Home");
  expect(focused()).toBe(row("Alpha"));
  press("*");
  expect(row("Alpha")).toHaveAttribute("aria-expanded", "true");
  expect(row("Beta")).toHaveAttribute("aria-expanded", "true");
  press("t");
  expect(focused()).toBe(row("Test"));
});

test("Enter picks and toggles, Space only picks, the chevron only toggles", () => {
  const onSelect = vi.fn();
  render(<Host onSelect={onSelect} />);
  row("Alpha").focus();
  press(" ");
  expect(onSelect).toHaveBeenLastCalledWith("1");
  expect(row("Alpha")).toHaveAttribute("aria-expanded", "false");
  press("Enter");
  expect(row("Alpha")).toHaveAttribute("aria-expanded", "true");
  expect(row("Alpha")).toHaveAttribute("aria-selected", "true");

  onSelect.mockClear();
  fireEvent.click(row("Beta").querySelector("[data-chevron]")!);
  expect(row("Beta")).toHaveAttribute("aria-expanded", "true");
  expect(onSelect).not.toHaveBeenCalled();
});

test("a row reads its meta as a description", () => {
  render(<Host />);
  fireEvent.click(screen.getByText("Alpha"));
  expect(row("Test")).toHaveAccessibleDescription("5s");
});
