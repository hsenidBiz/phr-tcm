// The row View Test Cases draws, reused by the Test Case Generator for cases
// that have no work item yet: a label instead of "#id", its own summary,
// and no local comment.
import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import type { TestCaseFull } from "../../../src/bindings";
import { ViewRow } from "../../../src/screens/ViewCases/ViewRow";

const c = {
  id: 0, title: "Form opens", tags: "", automation_status: "", steps: [{ action: "Open Leave.", expected: "The form opens." }],
  step_ids: [], steps_xml: "", module_value: "", preconditions: "", priority: 2,
} as unknown as TestCaseFull;
const noop = () => {};

test("a label and a summary replace the id and the status, and no comment is offered", () => {
  render(
    <ul>
      <ViewRow c={c} selected={false} open note="" idLabel="TC01" meta="P2 · positive · 1 steps" onCardClick={noop} onToggleOpen={noop} />
    </ul>,
  );
  expect(screen.getByText("TC01")).toBeInTheDocument();
  expect(screen.queryByText("#0")).not.toBeInTheDocument();
  expect(screen.getByText("P2 · positive · 1 steps")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Expand TC01" })).toBeInTheDocument();
  expect(screen.getByText("Open Leave.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /comment/i })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("without the new props the row reads as it always has", () => {
  const toggled: number[] = [];
  render(
    <ul>
      <ViewRow c={{ ...c, id: 77, automation_status: "Not Automated" } as TestCaseFull} selected={false} open={false} note=""
        onCardClick={noop} onToggleOpen={(id) => toggled.push(id)} onComment={noop} onSaveNote={noop} />
    </ul>,
  );
  expect(screen.getByText("#77")).toBeInTheDocument();
  expect(screen.getByText("1 steps · Not Automated")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand #77" }));
  expect(toggled).toEqual([77]);
});

test("a note with no way to edit it draws no comment button and no text box", () => {
  render(
    <ul>
      <ViewRow c={c} selected={false} open note="x" onCardClick={noop} onToggleOpen={noop} />
    </ul>,
  );
  expect(screen.queryByRole("button", { name: /comment/i })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
});
