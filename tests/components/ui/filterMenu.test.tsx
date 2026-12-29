import { act, fireEvent, render, screen } from "@testing-library/react";
import { useRef, useState } from "react";
import { expect, test } from "vitest";
import {
  FilterChips,
  FilterMenu,
  type FilterGroup,
  type FilterValue,
} from "../../../src/components/ui/filter-menu";

const GROUPS: FilterGroup[] = [
  { id: "assignee", label: "Assignee", options: ["Ann", "Ben"] },
  { id: "type", label: "Type", options: ["Bug", "Task"] },
];

function Host({ groups = GROUPS, start = {} }: { groups?: FilterGroup[]; start?: FilterValue }) {
  const [value, setValue] = useState<FilterValue>(start);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      <FilterMenu groups={groups} value={value} onChange={setValue} buttonRef={button} />
      <FilterChips groups={groups} value={value} onChange={setValue} returnFocus={button} />
      <p>outside</p>
      <button type="button">elsewhere</button>
    </>
  );
}

const button = () => screen.getByRole("button", { name: /^Filters/ });
const box = (name: string) => screen.getByRole("checkbox", { name });
const head = (name: RegExp) => screen.getByRole("button", { name, expanded: false });
const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key });

test("the button opens the groups, counts what is picked, and chips name it", () => {
  render(<Host />);
  expect(button()).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(button());
  expect(button()).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(box("Ann"));
  expect(box("Ann")).toHaveAttribute("aria-checked", "true");
  expect(button()).toHaveTextContent("Filters1");
  expect(screen.getByRole("button", { name: "Remove Assignee: Ann" })).toBeInTheDocument();
  fireEvent.click(head(/^Type/));
  fireEvent.click(box("Bug"));
  expect(button()).toHaveTextContent("Filters2");
});

test("arrows move and fold, Home and End jump", () => {
  render(<Host />);
  fireEvent.click(button());
  const assignee = screen.getByRole("button", { name: "Assignee" });
  expect(document.activeElement).toBe(assignee);
  press("ArrowDown");
  expect(document.activeElement).toBe(box("Ann"));
  press("End");
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Type" }));
  press("ArrowRight");
  press("ArrowDown");
  expect(document.activeElement).toBe(box("Bug"));
  press("ArrowLeft");
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Type" }));
  expect(screen.queryByRole("checkbox", { name: "Bug" })).toBeNull();
  press("Home");
  expect(document.activeElement).toBe(assignee);
});

test("Escape closes and gives the button the focus; a press outside closes", () => {
  render(<Host />);
  fireEvent.click(button());
  press("Escape");
  expect(button()).toHaveAttribute("aria-expanded", "false");
  expect(document.activeElement).toBe(button());
  fireEvent.click(button());
  fireEvent.mouseDown(screen.getByText("outside"));
  expect(button()).toHaveAttribute("aria-expanded", "false");
});

test("a pick that is no longer offered still has a chip, and can be removed", () => {
  render(<Host start={{ assignee: ["Gone Person"], type: ["Epic"] }} />);
  fireEvent.click(screen.getByRole("button", { name: "Remove Assignee: Gone Person" }));
  expect(screen.queryByText("Assignee: Gone Person")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Remove Type: Epic" }));
  expect(screen.queryByRole("list", { name: "Active filters" })).toBeNull();
});

test("removing a chip focuses the next one, else the Filters button", () => {
  render(<Host start={{ assignee: ["Ann", "Ben"], type: ["Bug"] }} />);
  fireEvent.click(screen.getByRole("button", { name: "Remove Assignee: Ann" }));
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Remove Assignee: Ben" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove Type: Bug" }));
  expect(document.activeElement).toBe(button());
  fireEvent.click(screen.getByRole("button", { name: "Clear all" }));
  expect(screen.queryByRole("list", { name: "Active filters" })).toBeNull();
  expect(document.activeElement).toBe(button());
});

test("a group past eight options gets a search box", () => {
  const many = Array.from({ length: 9 }, (_, i) => `Person ${i}`);
  render(<Host groups={[{ id: "assignee", label: "Assignee", options: many }]} />);
  fireEvent.click(button());
  const search = screen.getByRole("textbox", { name: "Search assignee" });
  // Typing narrows at once: the box has the focus.
  expect(document.activeElement).toBe(search);
  fireEvent.keyDown(search, { key: "ArrowDown" });
  fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  expect(document.activeElement).toBe(search);
  fireEvent.change(search, { target: { value: "person 7" } });
  expect(screen.getAllByRole("checkbox")).toHaveLength(1);
  fireEvent.keyDown(search, { key: "ArrowDown" });
  expect(document.activeElement).toBe(box("Person 7"));
  fireEvent.change(search, { target: { value: "zzz" } });
  expect(screen.getByText("No matches")).toBeInTheDocument();
});

test("tabbing away closes; Escape elsewhere is not the menu's", () => {
  render(<Host />);
  fireEvent.click(button());
  const elsewhere = screen.getByRole("button", { name: "elsewhere" });
  fireEvent.keyDown(elsewhere, { key: "Escape" });
  expect(button()).toHaveAttribute("aria-expanded", "true");
  act(() => elsewhere.focus());
  expect(button()).toHaveAttribute("aria-expanded", "false");
  expect(document.activeElement).toBe(elsewhere);
});

test("Escape in the search box closes and returns to the button", () => {
  const many = Array.from({ length: 9 }, (_, i) => `Person ${i}`);
  render(<Host groups={[{ id: "assignee", label: "Assignee", options: many }]} />);
  fireEvent.click(button());
  fireEvent.keyDown(screen.getByRole("textbox", { name: "Search assignee" }), { key: "Escape" });
  expect(button()).toHaveAttribute("aria-expanded", "false");
  expect(document.activeElement).toBe(button());
});

test("Escape still closes when the focused option was taken away by a refresh", () => {
  render(<Host />);
  fireEvent.click(button());
  (document.activeElement as HTMLElement).blur();
  expect(document.body).toHaveFocus();
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(button()).toHaveAttribute("aria-expanded", "false");
  expect(button()).toHaveFocus();
});
