import { fireEvent, render, screen } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, test, vi } from "vitest";
import { BLOCK_COMPONENTS, PREVIEW_BLOCKS } from "../../../src/screens/SkillPreviews/blocks";
import CaseList from "../../../src/screens/SkillPreviews/blocks/CaseList";
import ConfirmDialog from "../../../src/screens/SkillPreviews/blocks/ConfirmDialog";
import DiagramArea from "../../../src/screens/SkillPreviews/blocks/DiagramArea";
import DocumentViewer from "../../../src/screens/SkillPreviews/blocks/DocumentViewer";
import FilePicker from "../../../src/screens/SkillPreviews/blocks/FilePicker";
import MarkdownBlock from "../../../src/screens/SkillPreviews/blocks/MarkdownBlock";
import QuestionList from "../../../src/screens/SkillPreviews/blocks/QuestionList";
import ReviewPanel from "../../../src/screens/SkillPreviews/blocks/ReviewPanel";
import StageTable from "../../../src/screens/SkillPreviews/blocks/StageTable";

afterEach(() => {
  clearMocks();
  vi.unstubAllGlobals();
});

test("DocumentViewer renders markdown", () => {
  render(<DocumentViewer label="Doc" data={{ block: "document_viewer", text: "# Heading one\n\nBody text" }} />);
  expect(screen.getByText("Heading one")).toBeTruthy();
  expect(screen.getByText("Body text")).toBeTruthy();
});

test("MarkdownBlock renders markdown", () => {
  render(<MarkdownBlock label="Notes" data={{ block: "markdown", text: "Some **bold** words" }} />);
  expect(screen.getByText("bold")).toBeTruthy();
});

test("FilePicker marks one file and opens nothing", () => {
  render(<FilePicker label="Files" data={{ block: "file_picker", files: ["a.md", "b.json"] }} />);
  fireEvent.click(screen.getByRole("button", { name: "b.json" }));
  expect(screen.getByRole("button", { name: "b.json" }).getAttribute("aria-pressed")).toBe("true");
  expect(screen.getByRole("button", { name: "a.md" }).getAttribute("aria-pressed")).toBe("false");
  expect(screen.getByText("In a preview, picking a file opens nothing.")).toBeTruthy();
});

test("DiagramArea draws an image, never the SVG itself", () => {
  const made: Blob[] = [];
  vi.stubGlobal("URL", Object.assign(URL, {
    createObjectURL: vi.fn((b: Blob) => { made.push(b); return "blob:tcm/x"; }),
    revokeObjectURL: vi.fn(),
  }));
  const { container } = render(
    <DiagramArea label="Journeys" data={{ block: "diagram_area", svg: `<svg xmlns="http://www.w3.org/2000/svg"><circle id="dot"/></svg>` }} />,
  );
  expect(screen.getByRole("img", { name: "Journeys" }).getAttribute("src")).toBe("blob:tcm/x");
  expect(made[0].type).toBe("image/svg+xml");
  expect(container.querySelector("svg circle#dot")).toBeNull();
});

test("CaseList shows a case, its priority, and steps once expanded", () => {
  render(
    <CaseList label="Cases" data={{ block: "case_list", cases: [
      { title: "Carry forward", priority: 2, tags: ["leave"], preconditions: null, steps: [{ action: "Open", expected: "It opens" }] },
    ] }} />,
  );
  expect(screen.getByText("Carry forward")).toBeTruthy();
  expect(screen.getByText("P2")).toBeTruthy();
  expect(screen.queryByText("Open")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /Show steps of Carry forward/ }));
  expect(screen.getByText("Open")).toBeTruthy();
});

test("QuestionList shows answers and unanswered ones", () => {
  render(<QuestionList label="Q" data={{ block: "question_list", questions: [
    { question: "Which module?", answer: "Leave" }, { question: "Which role?", answer: null },
  ] }} />);
  expect(screen.getByText("Leave")).toBeTruthy();
  expect(screen.getByText("Not answered yet").className).toContain("text-muted");
});

test("StageTable lists stages with state and note", () => {
  render(<StageTable label="Stages" data={{ block: "stage_table", stages: [{ stage: "analysis", state: "drafted", note: null }] }} />);
  const row = screen.getByRole("row", { name: /analysis/ });
  expect(row.textContent).toContain("drafted");
});

test("ConfirmDialog answering calls no command", () => {
  const spy = vi.fn();
  mockIPC(spy);
  render(<ConfirmDialog label="Confirm" data={{ block: "confirm_dialog", question: "Go on?", detail: "More" }} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  expect(screen.getByText("You answered: Yes. In a preview this answer stays on this screen.")).toBeTruthy();
  expect(spy).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Change answer" }));
  expect(screen.getByRole("button", { name: "No" })).toBeTruthy();
});

test("ReviewPanel needs-changes with a note calls no command", () => {
  const spy = vi.fn();
  mockIPC(spy);
  render(<ReviewPanel label="Review" data={{ block: "review_panel", prompt: "Check these", items: ["one", "two"] }} />);
  fireEvent.click(screen.getByRole("button", { name: "Needs changes" }));
  fireEvent.change(screen.getByRole("textbox", { name: "What needs changing" }), { target: { value: "fix it" } });
  fireEvent.click(screen.getByRole("button", { name: "Save answer" }));
  expect(screen.getByText(/You answered: Needs changes \(fix it\)\. In a preview this answer stays on this screen\./)).toBeTruthy();
  expect(spy).not.toHaveBeenCalled();
});

test("every block kind has a component", () => {
  expect(Object.keys(BLOCK_COMPONENTS).sort()).toEqual([...PREVIEW_BLOCKS].sort());
});

test("FilePicker with repeated names marks only the one clicked", () => {
  render(<FilePicker label="Files" data={{ block: "file_picker", files: ["a.md", "a.md", "b.json"] }} />);
  const same = screen.getAllByRole("button", { name: "a.md" });
  fireEvent.click(same[1]);
  expect(screen.getAllByRole("button", { name: "a.md" }).map((b) => b.getAttribute("aria-pressed"))).toEqual(["false", "true"]);
});

test("ConfirmDialog and ReviewPanel start unanswered when their question changes", () => {
  const { rerender } = render(<ConfirmDialog label="C" data={{ block: "confirm_dialog", question: "One?", detail: null }} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  rerender(<ConfirmDialog label="C" data={{ block: "confirm_dialog", question: "Two?", detail: null }} />);
  expect(screen.queryByText(/You answered/)).toBeNull();
  const r = render(<ReviewPanel label="R" data={{ block: "review_panel", prompt: "Check one", items: [] }} />);
  fireEvent.click(r.getAllByRole("button", { name: "Looks right" })[0]);
  r.rerender(<ReviewPanel label="R" data={{ block: "review_panel", prompt: "Check two", items: [] }} />);
  expect(r.queryByText(/You answered/)).toBeNull();
});

test("DiagramArea sizes a viewBox-only drawing from its viewBox", () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/y"), revokeObjectURL: vi.fn() }));
  render(<DiagramArea label="Boxed" data={{ block: "diagram_area", svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200"><rect/></svg>` }} />);
  const img = screen.getByRole("img", { name: "Boxed" });
  expect(img.getAttribute("width")).toBe("320");
  expect(img.getAttribute("height")).toBe("200");
});
