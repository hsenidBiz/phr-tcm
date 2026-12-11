import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { GEOMETRY } from "./journeys/geometry.fixture";
import AnalysisPanel from "../../../src/screens/TestCaseGenerator/AnalysisPanel";

beforeEach(() => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }));
});
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const FILES: Record<string, string> = {
  "test-analysis/journeys-1.svg": "<svg/>",
  "test-analysis/journeys-2.svg": "<svg/>",
  "test-analysis/test-analysis.md": "### Apply\n#### Edge cases\n| No. | Edge case | UACs | Derived or stated |\n|---|---|---|---|\n| EC1 | No balance. | UAC 1.2 | Stated |\n\n![User journeys](journeys-1.svg)",
  "test-analysis/questions-and-answers.md": "## Summary\n\n| No. | Question | For | Status |\n|---|---|---|---|\n| Q1 | Half days? | BA | Open |\n| Q2 | Which API? | Solution Engineer | Closed |\n",
};

function renderPanel(files = Object.keys(FILES), overrides: Record<string, string> = {}, layout: unknown = null) {
  const all = { ...FILES, ...overrides };
  mockIPC((cmd, args) => {
    if (cmd === "skill_journeys_layout") return layout;
    if (cmd === "skill_questions_read") return { state: "local_only" };
    return cmd === "skill_workspace_file" ? all[(args as { path: string }).path] : null;
  });
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AnalysisPanel org="acme" feature="leave" files={files} />
    </QueryClientProvider>,
  );
}

test("journeys, edge cases and questions come from the analysis files", async () => {
  renderPanel();
  expect(await screen.findByRole("img", { name: "User journeys, part 2" })).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "User journeys" })).toBeInTheDocument();
  const edge = await screen.findByRole("table", { name: "Edge cases" });
  expect(within(edge).getByText("No balance.")).toBeInTheDocument();
  expect(within(edge).getByText("Apply")).toBeInTheDocument();
  expect(await screen.findByText("1 open question: 1 for the BA.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Show the full test analysis" }));
  expect(screen.getByRole("button", { name: "Show the full test analysis" })).toHaveAttribute("aria-expanded", "true");
});

test("no analysis yet says what to do", () => {
  renderPanel([]);
  expect(screen.getByText("No test analysis yet. Copy the analysis command from the table above and paste it into the assistant.")).toBeInTheDocument();
});

test("open questions are counted by owner, BA first", async () => {
  renderPanel(Object.keys(FILES), {
    "test-analysis/questions-and-answers.md":
      "## Summary\n\n| No. | Question | For | Status |\n|---|---|---|---|\n| Q1 | A? | Solution Engineer | Open |\n| Q2 | B? | BA | Open |\n| Q3 | C? | BA | Open |\n",
  });
  expect(await screen.findByText("3 open questions: 2 for the BA, 1 for the Solution Engineer.")).toBeInTheDocument();
});

test("no open question and no edge cases say so, and the questions open in full", async () => {
  renderPanel(["test-analysis/test-analysis.md", "test-analysis/questions-and-answers.md"], {
    "test-analysis/test-analysis.md": "### Apply\nNothing.",
    "test-analysis/questions-and-answers.md": "## Summary\n\n| No. | Question | For | Status |\n|---|---|---|---|\n| Q1 | A? | BA | Closed |\n",
  });
  expect(await screen.findByText("No edge cases listed.")).toBeInTheDocument();
  expect(await screen.findByText("No open questions.")).toBeInTheDocument();
  const btn = screen.getByRole("button", { name: "Show the questions and answers in full" });
  expect(btn).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(btn);
  expect(btn).toHaveAttribute("aria-expanded", "true");
});

test("a questions file with no table does not claim there are no open questions", async () => {
  renderPanel(["test-analysis/questions-and-answers.md"], {
    "test-analysis/questions-and-answers.md": "Just some notes, no table here.",
  });
  expect(await screen.findByText("No question table found in the questions file. Open it in full below.")).toBeInTheDocument();
  expect(screen.queryByText("No open questions.")).toBeNull();
  expect(screen.getByRole("button", { name: "Show the questions and answers in full" })).toBeInTheDocument();
});

test("with a journeys layout the journeys are drawn natively", async () => {
  renderPanel([...Object.keys(FILES), "test-analysis/journeys.json", "test-analysis/journeys.svg"], { "test-analysis/journeys.svg": "<svg/>" },
    { geometry: GEOMETRY, reason: null, problems: [] });
  expect(await screen.findByText("Pick a file")).toBeInTheDocument();
  expect(screen.queryByRole("img", { name: "User journeys" })).toBeNull();
  expect(screen.getByRole("img", { name: "User journeys, part 2" })).toBeInTheDocument();
});

test("a layout that fails its checks shows the picture with the check's sentences", async () => {
  renderPanel([...Object.keys(FILES), "test-analysis/journeys.json", "test-analysis/journeys.svg"], { "test-analysis/journeys.svg": "<svg/>" },
    { geometry: null, reason: "The journeys did not pass their checks.", problems: ["no nodes"] });
  expect(await screen.findByText("The journeys did not pass their checks.")).toBeInTheDocument();
  expect(within(screen.getByRole("list", { name: "Journeys layout checks" })).getByText("no nodes")).toBeInTheDocument();
  expect(await screen.findByRole("img", { name: "User journeys" })).toBeInTheDocument();
});

test("a UAC in the edge cases opens its source through onBadge", async () => {
  const onBadge = vi.fn();
  mockIPC((cmd, args) => (cmd === "skill_workspace_file" ? FILES[(args as { path: string }).path] : null));
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AnalysisPanel org="acme" feature="leave" files={["test-analysis/test-analysis.md"]} onBadge={onBadge} />
    </QueryClientProvider>,
  );
  const edge = await screen.findByRole("table", { name: "Edge cases" });
  fireEvent.click(within(edge).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  expect(onBadge).toHaveBeenCalledWith({ kind: "uac", label: "UAC 1.2", text: "UAC 1.2" });
});
