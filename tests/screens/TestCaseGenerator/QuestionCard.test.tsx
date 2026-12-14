import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import QuestionCard from "../../../src/screens/TestCaseGenerator/QuestionCard";
import { readQuestions, type QuestionItem } from "../../../src/screens/TestCaseGenerator/questions";

const PAGE = readFileSync(
  resolve(__dirname, "../../../src-tauri/tests/fixtures/answers/questions-page.md"),
  "utf8",
);
const empty = { answer: "" };

test("an open card shows the question, its fields, its sources and the answer box", () => {
  const onDraft = vi.fn();
  render(<QuestionCard item={readQuestions(PAGE)[0]} draft={empty} onDraft={onDraft} disabled={false} readOnly={false} />);
  const card = screen.getByRole("article", { name: "Q1. Do half days count against the balance?" });
  expect(
    within(card).getByText("For BA · Open · Raised 2026-12-01 · On the diagram: Apply for leave, step 2"),
  ).toBeInTheDocument();
  expect(within(card).getByText("Leave is taken in whole days.")).toBeInTheDocument();
  fireEvent.change(within(card).getByRole("textbox", { name: "Answer to Q1" }), { target: { value: "Yes" } });
  expect(onDraft).toHaveBeenLastCalledWith({ answer: "Yes" });
  expect(within(card).queryByRole("textbox", { name: /Document updated/ })).toBeNull();
});

test("an answered card shows the current answer and who gave it", () => {
  render(<QuestionCard item={readQuestions(PAGE)[1]} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} />);
  expect(screen.getByText("Current answer")).toBeInTheDocument();
  expect(screen.getByText("Answered by Kim Perera (BA) on 2026-12-05")).toBeInTheDocument();
  expect(screen.getByRole("table", { name: "Edge cases for Q2" })).toBeInTheDocument();
});

test("the answer box is disabled when the card is", () => {
  render(<QuestionCard item={readQuestions(PAGE)[0]} draft={empty} onDraft={vi.fn()} disabled readOnly={false} />);
  expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toBeDisabled();
});

test("a read-only card keeps its answer box, read-only and not disabled", () => {
  render(<QuestionCard item={readQuestions(PAGE)[0]} draft={empty} onDraft={vi.fn()} disabled={false} readOnly />);
  const box = screen.getByRole("textbox", { name: "Answer to Q1" });
  expect(box).toHaveAttribute("readonly");
  expect(box).toBeEnabled();
});

test("there is no Document updated box, but an existing value shows under the answer", () => {
  const item: QuestionItem = { ...readQuestions(PAGE)[1], documentUpdated: "FRD 3" };
  render(<QuestionCard item={item} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} />);
  expect(screen.queryByLabelText(/Document updated for Q/)).toBeNull();
  expect(screen.getByText("Document updated: FRD 3")).toBeInTheDocument();
});

test("page text is drawn as text, never as markup", () => {
  const item: QuestionItem = {
    ...readQuestions(PAGE)[0],
    question: '<img src=x onerror="alert(1)">',
    sources: [{ source: "<i>src</i>", says: "<b>bold</b>" }],
    answered: true,
    answer: "<u>a</u>",
    answeredBy: "<s>who</s>",
    answeredOn: "today",
    documentUpdated: "<em>doc</em>",
  };
  const { container } = render(<QuestionCard item={item} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} />);
  for (const tag of ["img", "b", "i", "u", "s", "em"]) expect(container.querySelector(tag)).toBeNull();
  expect(screen.getByText("<b>bold</b>")).toBeInTheDocument();
});

test("the question is a level 4 heading, under the panel's level 3", () => {
  render(<QuestionCard item={readQuestions(PAGE)[0]} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} />);
  expect(screen.getByRole("heading", { level: 4, name: "Q1. Do half days count against the balance?" })).toBeInTheDocument();
});

test("a UAC cell in a Source or UACs column is a link only when onUac is given", () => {
  const item: QuestionItem = {
    ...readQuestions(PAGE)[0],
    tables: [{ header: ["Source", "What it says"], rows: [["UAC 1.2", "Whole days."], ["Solution 3.1", "Stored in hours."]] }],
  };
  const { rerender } = render(<QuestionCard item={item} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} />);
  expect(screen.queryByRole("button", { name: /in Documents/ })).toBeNull();
  const onUac = vi.fn();
  rerender(<QuestionCard item={item} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} onUac={onUac} />);
  fireEvent.click(screen.getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  expect(onUac).toHaveBeenCalledWith("UAC 1.2");
  expect(screen.getAllByRole("button", { name: /in Documents/ })).toHaveLength(1);
  expect(screen.getByText("Solution 3.1")).toBeInTheDocument();
});

test("the UACs column of an edge case table links too", () => {
  const onUac = vi.fn();
  render(<QuestionCard item={readQuestions(PAGE)[1]} draft={empty} onDraft={vi.fn()} disabled={false} readOnly={false} onUac={onUac} />);
  fireEvent.click(screen.getAllByRole("button", { name: /^Show UAC .* in Documents$/ })[0]);
  expect(onUac).toHaveBeenCalledTimes(1);
});
