import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setAnswerRole } from "../../../src/lib/answerRole";
import { setGeneratorFeature } from "../../../src/lib/generatorFeature";
import TestCaseGenerator from "../../../src/screens/TestCaseGenerator";

const SCROLL_INTO_VIEW = Element.prototype.scrollIntoView;
beforeEach(() => setAnswerRole("ba"));
afterEach(() => {
  Element.prototype.scrollIntoView = SCROLL_INTO_VIEW;
  clearMocks();
  localStorage.clear();
  setGeneratorFeature(null);
});

const INSTALLED = [{ kit: "qa-kit", name: "phx-test-case-generation", source: "Foundry", commit: null, installed: true,
  update_available: false, tcm: null, missing: false, description: null, screen: "test-case-generator", tools: [], ui_blocks: [] }];
const ONE = [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }];
const STATUS = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "pending", because: null }, design: { state: "pending", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "analysis", blocked: [], inputs: [{ kind: "requirement", page: "/HR/Leave/Requirement/Doc A", file: "requirement/Doc A.md", version: null }],
  files: ["test-analysis/test-analysis.md"], module: null, local_only: false, names: { module: null, feature: null, area: null }, note: null,
};
const PAGE = readFileSync(resolve(__dirname, "../../../src-tauri/tests/fixtures/answers/questions-page.md"), "utf8");
const FILLED = readFileSync(resolve(__dirname, "../../../src-tauri/tests/fixtures/answers/questions-page.filled.md"), "utf8");
const read = (text: string) => ({
  state: "page", title: "Leave", page_path: "/HR/Leave/Test Analysis/Questions and answers", text, version: '"v1"',
  answering_as: "Avin Alwis", newer_on_wiki: false, store: "wiki",
});

function setup(text: string = PAGE) {
  Element.prototype.scrollIntoView = vi.fn();
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_workspace_status") return STATUS;
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") return read(text);
    if (cmd === "skill_workspace_file") return "### Apply\n";
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
}

const analysisTab = () => screen.findByRole("tab", { name: /^Analysis/ });

test("Waiting on an answer comes after the analysis content", async () => {
  setup();
  fireEvent.click(await analysisTab());
  const section = await screen.findByRole("region", { name: "Waiting on an answer" });
  const analysis = await screen.findByRole("button", { name: "Show the full test analysis" });
  expect(analysis.compareDocumentPosition(section) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test("the Analysis tab counts the chosen role's open questions, from any tab", async () => {
  setup();
  expect(await screen.findByRole("tab", { name: "Analysis, 1 question waiting" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Documents" })).toBeInTheDocument();
});

test("with no role the tab counts every open question", async () => {
  setAnswerRole(null);
  setup();
  expect(await screen.findByRole("tab", { name: "Analysis, 2 questions waiting" })).toBeInTheDocument();
});

test("no count at zero, and answered questions are not counted", async () => {
  setup(FILLED);
  expect(await analysisTab()).toHaveAccessibleName("Analysis");
});

test("the jump line names the count and scrolls the section into view", async () => {
  setAnswerRole(null);
  setup();
  fireEvent.click(await analysisTab());
  await screen.findByRole("region", { name: "Waiting on an answer" });
  const jump = await screen.findByRole("button", { name: "2 questions are waiting on an answer" });
  const scroll = Element.prototype.scrollIntoView as ReturnType<typeof vi.fn>;
  scroll.mockClear();
  fireEvent.click(jump);
  expect(scroll).toHaveBeenCalledTimes(1);
  const target = scroll.mock.contexts[0] as HTMLElement;
  expect(target).toContainElement(screen.getByRole("region", { name: "Waiting on an answer" }));
});

test("one waiting question reads in the singular", async () => {
  setup();
  fireEvent.click(await analysisTab());
  expect(await screen.findByRole("button", { name: "1 question is waiting on an answer" })).toBeInTheDocument();
});
