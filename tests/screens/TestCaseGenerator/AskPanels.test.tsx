import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { PendingAsk } from "../../../src/bindings";
import AskPanels from "../../../src/screens/TestCaseGenerator/AskPanels";

vi.mock("../../../src/lib/toast", () => ({ toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() } }));
import { toast } from "../../../src/lib/toast";

afterEach(() => { clearMocks(); vi.clearAllMocks(); });

const DRY = {
  dry_run: true, stage: "analysis", parent_page: { path: "/HR/Leave/Test Analysis", action: "exists" },
  attachments: [{ file: "test-analysis/journeys.svg", name: "journeys-1a2b.svg", action: "upload", n: 1 }],
  pages: [
    { file: "test-analysis/test-analysis.md", path: "/HR/Leave/Test Analysis/Test analysis", action: "create", new_text: "# Analysis\nEC1", old_text: null, diff_omitted: null },
    { file: "test-analysis/questions-and-answers.md", path: "/HR/Leave/Test Analysis/Questions and answers", action: "update", new_text: "Q1 open\nQ2 closed", old_text: "Q1 open\nQ2 open", diff_omitted: null },
  ],
  links_left_as_they_are: [], comment: { task: 77, title: "Analyse leave", type: "Task", text: "Test analysis published." },
  changed: true, wiki: { project: "HR", wiki: "HR.wiki", parent_page: "/HR/Leave/Test Analysis" },
};
const publish: PendingAsk = { id: 7, feature: "leave", kind: "publish", title: "Upload the test analysis to the wiki?", text: "2 pages, 1 file.", files: [], payload: DRY };
const review: PendingAsk = { id: 8, feature: "leave", kind: "review", title: "Review the analysis", text: "Please review these files.", files: ["test-analysis/test-analysis.md"], payload: null };
const other: PendingAsk = { ...review, id: 9, feature: "payroll" };
const general: PendingAsk = { id: 10, feature: null, kind: "confirm", title: "Use the newer page?", text: "The wiki has a newer page.", files: [], payload: null };

function answers(fail?: string) {
  const sent: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skill_ask_answer") { sent.push(args); if (fail) throw fail; }
    return null;
  });
  return sent;
}

test("nothing is answered until a button is pressed", async () => {
  const sent = answers();
  const { rerender } = render(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="payroll" ask={publish} onShowFeature={() => {}} />);
  rerender(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  expect(sent).toEqual([]);
  fireEvent.click(within(screen.getByRole("region", { name: publish.title })).getByRole("button", { name: "No" }));
  await waitFor(() => expect(sent).toEqual([{ id: 7, answer: { yes: false, text: null } }]));
});

test("the publish question shows every page's changes before the yes", () => {
  answers();
  render(<AskPanels feature="leave" ask={publish} onShowFeature={() => {}} />);
  const created = screen.getByRole("region", { name: "Changes to /HR/Leave/Test Analysis/Test analysis" });
  expect(within(created).getByText("New page, 2 lines.")).toBeInTheDocument();
  expect(within(created).getByText("# Analysis").closest("[data-kind]")).toHaveAttribute("data-kind", "added");
  const updated = screen.getByRole("region", { name: "Changes to /HR/Leave/Test Analysis/Questions and answers" });
  expect(updated.querySelectorAll('[data-kind="changed"]')).toHaveLength(1);
  expect(screen.getByRole("table", { name: "Files attached" })).toHaveTextContent("journeys-1a2b.svg");
  expect(screen.getByText("Test analysis published.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Yes, upload to the wiki" })).toBeEnabled();
});

test("a publish question whose details cannot be read offers only No", () => {
  answers();
  render(<AskPanels feature="leave" ask={{ ...publish, payload: null }} onShowFeature={() => {}} />);
  expect(screen.getByText("The details of this upload could not be read, so it cannot be checked here.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Yes, upload to the wiki" })).toBeNull();
  expect(screen.getByRole("button", { name: "No" })).toBeEnabled();
});

test("another feature's question is pointed at, never answered here", () => {
  const sent = answers();
  const show = vi.fn();
  render(<AskPanels feature="leave" ask={other} onShowFeature={show} />);
  expect(screen.getByText("A step for payroll is waiting for you.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Looks right" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show it" }));
  expect(show).toHaveBeenCalledWith("payroll");
  expect(sent).toEqual([]);
});

test("a question that names no feature is answered from any feature", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(sent).toEqual([{ id: 10, answer: { yes: true, text: null } }]));
});

test("a review can ask for changes with a note", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={review} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Needs changes" }));
  fireEvent.change(screen.getByRole("textbox", { name: "What needs to change" }), { target: { value: "EC3 is missing." } });
  fireEvent.click(screen.getByRole("button", { name: "Send" }));
  await waitFor(() => expect(sent).toEqual([{ id: 8, answer: { yes: false, text: "EC3 is missing." } }]));
});

test("a stale answer says so and the panel stays", async () => {
  answers("That question is no longer waiting.");
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("That question is no longer waiting."));
  expect(screen.getByRole("region", { name: general.title })).toBeInTheDocument();
});

test("a double press sends one answer", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  const yes = screen.getByRole("button", { name: "Yes" });
  fireEvent.click(yes);
  fireEvent.click(yes);
  await waitFor(() => expect(sent).toHaveLength(1));
  await new Promise((r) => setTimeout(r, 20));
  expect(sent).toHaveLength(1);
});

test("a successful answer leaves the panel disabled", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(sent).toHaveLength(1));
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.getByRole("button", { name: "Yes" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "No" })).toBeDisabled();
});

test("buttons are disabled while the answer is in flight", async () => {
  let release: () => void = () => {};
  mockIPC((cmd) => (cmd === "skill_ask_answer" ? new Promise<null>((r) => { release = () => r(null); }) : null));
  render(<AskPanels feature="leave" ask={general} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "No" })).toBeDisabled());
  release();
});

test("Looks right sends a yes", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={review} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Looks right" }));
  await waitFor(() => expect(sent).toEqual([{ id: 8, answer: { yes: true, text: null } }]));
});

test("a blank note sends no text", async () => {
  const sent = answers();
  render(<AskPanels feature="leave" ask={review} onShowFeature={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Needs changes" }));
  fireEvent.change(screen.getByRole("textbox", { name: "What needs to change" }), { target: { value: "   " } });
  fireEvent.click(screen.getByRole("button", { name: "Send" }));
  await waitFor(() => expect(sent).toEqual([{ id: 8, answer: { yes: false, text: null } }]));
});

test("an omitted page shows its sentence in the panel that holds the yes", () => {
  answers();
  const payload = { ...DRY, pages: [{ ...DRY.pages[0], new_text: null, diff_omitted: "too large" }] };
  render(<AskPanels feature="leave" ask={{ ...publish, payload }} onShowFeature={() => {}} />);
  const panel = screen.getByRole("region", { name: publish.title });
  expect(within(panel).getByText("The changes to this page are too large to show here.")).toBeInTheDocument();
  expect(within(panel).getByRole("button", { name: "Yes, upload to the wiki" })).toBeInTheDocument();
});

test("an update page with the same text reads Saved again, not Changes", () => {
  answers();
  const same = { ...DRY, pages: [{ file: "x.md", path: "/HR/Leave/Same", action: "update", old_text: "a\r\nb\n", new_text: "a\nb", diff_omitted: null }] };
  render(<AskPanels feature="leave" ask={{ ...publish, payload: same }} onShowFeature={() => {}} />);
  const sec = screen.getByRole("region", { name: "Changes to /HR/Leave/Same" });
  expect(within(sec).getByText("Saved again")).toBeInTheDocument();
  expect(within(sec).queryByText("Changes")).toBeNull();
  expect(within(sec).getByText("Saved again with the same text.")).toBeInTheDocument();
});

test("a publish that removes or changes answers given on the wiki says so above that page's changes", () => {
  answers();
  const payload = {
    ...DRY,
    pages: [
      DRY.pages[0],
      { ...DRY.pages[1], answers_removed: ["Q1", "Q4"] },
    ],
  };
  render(<AskPanels feature="leave" ask={{ ...publish, payload }} onShowFeature={() => {}} />);
  const section = screen.getByRole("region", { name: "Changes to /HR/Leave/Test Analysis/Questions and answers" });
  expect(within(section).getByText("This removes or changes answers given on the wiki: Q1, Q4.")).toBeInTheDocument();
  const other = screen.getByRole("region", { name: "Changes to /HR/Leave/Test Analysis/Test analysis" });
  expect(within(other).queryByText(/answers given on the wiki/)).toBeNull();
  expect(screen.getByRole("button", { name: "Yes, upload to the wiki" })).toBeEnabled();
});

test("a markdown table in the ask text renders as a table", () => {
  answers();
  const ask: PendingAsk = { ...review, text: "Intro.\n\n| Folder | File | Version |\n|---|---|---|\n| requirement | FRD 169813.md | V.1.2 |" };
  const { container } = render(<AskPanels feature="leave" ask={ask} onShowFeature={() => {}} />);
  const region = screen.getByRole("region", { name: ask.title });
  expect(within(region).getByRole("table")).toBeTruthy();
  expect(within(region).getByRole("cell", { name: "FRD 169813.md" })).toBeTruthy();
  expect(container.textContent).not.toContain("|---|");
});

test("script in the ask text is not run or kept", () => {
  answers();
  const ask: PendingAsk = { ...review, text: "<script>window.__x=1</script>hi" };
  render(<AskPanels feature="leave" ask={ask} onShowFeature={() => {}} />);
  const region = screen.getByRole("region", { name: ask.title });
  expect(region.querySelector("script")).toBeNull();
  expect((window as unknown as { __x?: number }).__x).toBeUndefined();
  expect(within(region).getByText("hi")).toBeTruthy();
});
