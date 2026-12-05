// The group editor of an export area: the parent folder, one tick per folder
// under it, members the clone no longer has, and Tick matching.

import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import AreaGroupEditor from "../../../src/screens/Playwright/AreaGroupEditor";

const FEATURES = [
  "sl/admin/performance/DW-competencies",
  "sl/admin/performance/DW-goal-groups",
  "sl/admin/performance/strategic-objectives",
  "sl/admin/performance/PC-cycles",
  "sl/admin/leave/leave-types",
];
const PARENT = "sl/admin/performance";

function mount(members: string[], disabled = false) {
  const onChange = vi.fn();
  render(<AreaGroupEditor area="Wizard" group={{ parent: PARENT, members }} featurePaths={FEATURES} disabled={disabled} onChange={onChange} />);
  return onChange;
}

const box = (name: string) => screen.getByRole("checkbox", { name: `${name} in Wizard` });

test("lists the folders under the parent and ticks the members", () => {
  mount(["DW-competencies", "PC-cycles"]);
  const boxes = screen.getAllByRole("checkbox");
  const names = ["DW-competencies", "DW-goal-groups", "PC-cycles", "strategic-objectives"];
  expect(boxes).toHaveLength(names.length);
  names.forEach((n, i) => expect(boxes[i]).toHaveAccessibleName(`${n} in Wizard`));
  expect(box("DW-competencies")).toHaveAttribute("aria-checked", "true");
  expect(box("PC-cycles")).toHaveAttribute("aria-checked", "true");
  expect(box("DW-goal-groups")).toHaveAttribute("aria-checked", "false");
  expect(box("strategic-objectives")).toHaveAttribute("aria-checked", "false");
});

test("ticking a folder adds it, sorted", () => {
  const onChange = mount(["strategic-objectives"]);
  fireEvent.click(box("DW-goal-groups"));
  expect(onChange).toHaveBeenCalledWith({ parent: PARENT, members: ["DW-goal-groups", "strategic-objectives"] });
});

test("a member the clone no longer has shows as missing and stays until unticked", () => {
  const onChange = mount(["DW-old", "DW-preview"]);
  expect(box("DW-old")).toHaveAttribute("aria-checked", "true");
  expect(box("DW-preview")).toHaveAttribute("aria-checked", "true");
  expect(screen.getAllByText("not in the clone")).toHaveLength(2);
  fireEvent.click(box("DW-old"));
  expect(onChange).toHaveBeenCalledWith({ parent: PARENT, members: ["DW-preview"] });
});

test("changing the parent clears the ticks", () => {
  const onChange = mount(["DW-competencies"]);
  fireEvent.click(screen.getByRole("combobox", { name: `Parent folder for Wizard` }));
  fireEvent.click(within(screen.getByRole("listbox")).getByRole("option", { name: "sl/admin/leave" }));
  expect(onChange).toHaveBeenCalledWith({ parent: "sl/admin/leave", members: [] });
});

test("a parent with no feature folders says so", () => {
  render(<AreaGroupEditor area="Wizard" group={{ parent: "sl/nowhere", members: [] }} featurePaths={FEATURES} disabled={false} onChange={vi.fn()} />);
  expect(screen.getByText("This folder has no feature folders in the clone.")).toBeInTheDocument();
  expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
});

test("no hint about missing folders until a parent is picked", () => {
  render(<AreaGroupEditor area="Wizard" group={{ parent: "", members: [] }} featurePaths={FEATURES} disabled={false} onChange={vi.fn()} />);
  expect(screen.queryByText("This folder has no feature folders in the clone.")).not.toBeInTheDocument();
});

test("tick matching ticks every folder starting with the text and never unticks", () => {
  const onChange = mount(["strategic-objectives"]);
  const text = screen.getByRole("textbox", { name: "Tick folders in Wizard starting with" });
  const button = screen.getByRole("button", { name: "Tick matching" });
  expect(button).toBeDisabled();
  fireEvent.change(text, { target: { value: "  dw-  " } });
  fireEvent.click(button);
  expect(onChange).toHaveBeenCalledTimes(1);
  expect(onChange).toHaveBeenCalledWith({ parent: PARENT, members: ["DW-competencies", "DW-goal-groups", "strategic-objectives"] });
  fireEvent.change(text, { target: { value: "zz" } });
  fireEvent.click(button);
  expect(onChange).toHaveBeenCalledTimes(1);
  fireEvent.change(text, { target: { value: "  " } });
  expect(button).toBeDisabled();
});

test("tick matching is off while the editor is disabled", () => {
  mount([], true);
  fireEvent.change(screen.getByRole("textbox", { name: "Tick folders in Wizard starting with" }), { target: { value: "DW-" } });
  expect(screen.getByRole("button", { name: "Tick matching" })).toBeDisabled();
});
