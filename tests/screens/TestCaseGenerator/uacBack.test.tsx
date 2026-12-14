import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, createEvent, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { setGeneratorFeature } from "../../../src/lib/generatorFeature";
import TestCaseGenerator from "../../../src/screens/TestCaseGenerator";
import { GEOMETRY } from "./journeys/geometry.fixture";

afterEach(() => {
  Element.prototype.scrollIntoView = SCROLL_INTO_VIEW;
  vi.useRealTimers();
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
  files: [] as string[], module: null, local_only: false, names: { module: null, feature: null, area: null }, note: null,
};
const PAGE = readFileSync(resolve(__dirname, "../../../src-tauri/tests/fixtures/answers/questions-page.md"), "utf8");
const PAGE_READ = {
  state: "page", title: "Leave", page_path: "/HR/Leave/Test Analysis/Questions and answers", text: PAGE, version: '"v1"',
  answering_as: "Avin Alwis", newer_on_wiki: false, store: "wiki",
};
const ANALYSIS_MD = "### Apply\n#### Edge cases\n| No. | Edge case | UACs | Derived or stated |\n|---|---|---|---|\n| EC1 | No balance. | UAC 1.2 | Stated |\n";

const SCROLL_INTO_VIEW = Element.prototype.scrollIntoView;
function setup(files: string[], extra: Record<string, unknown> = {}) {
  Element.prototype.scrollIntoView = vi.fn();
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return "workspaces" in extra ? extra.workspaces : ONE;
    if (cmd === "skill_workspace_status") return { ...STATUS, files };
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") return PAGE_READ;
    if (cmd === "skill_journeys_layout") return { geometry: (extra.geometry as typeof GEOMETRY | undefined) ?? GEOMETRY, reason: null, problems: [] };
    if (cmd === "skill_workspace_file") return (args as { path: string }).path.startsWith("requirement") ? "# Doc A\n\nUAC 1.2 is whole days." : ANALYSIS_MD;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
}

/** A press as a person makes it: the element takes focus, then clicks. */
function press(el: HTMLElement) {
  el.focus();
  fireEvent.click(el);
}
const openAnalysis = async () => fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
const selected = (name: string | RegExp) => expect(screen.getByRole("tab", { name })).toHaveAttribute("aria-selected", "true");

test("back from the Edge cases table: same open disclosure, focus on the same link, a short highlight", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await openAnalysis();
  const disclosure = await screen.findByRole("button", { name: "Show the full test analysis" });
  fireEvent.click(disclosure);
  expect(disclosure).toHaveAttribute("aria-expanded", "true");
  const link = within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" });
  press(link);
  selected("Documents");
  const back = await screen.findByRole("button", { name: "Back to Edge cases" });
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  fireEvent.click(back);
  selected(/^Analysis/);
  expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  expect(screen.getByRole("button", { name: "Show the full test analysis" })).toBe(disclosure);
  expect(disclosure).toHaveAttribute("aria-expanded", "true");
  expect(document.activeElement).toBe(link);
  expect(link).toHaveClass("ring-2", "ring-accent");
  act(() => { vi.advanceTimersByTime(1600); });
  expect(link).not.toHaveClass("ring-2");
  expect(link).not.toHaveClass("ring-accent");
});

test("back from a question card is named for the question", async () => {
  setup([]);
  await openAnalysis();
  fireEvent.change(await screen.findByRole("textbox", { name: "Answer to Q1" }), { target: { value: "Yes, half days count" } });
  fireEvent.click(screen.getByRole("combobox", { name: "Show" }));
  fireEvent.click(await screen.findByRole("option", { name: "Answered" }));
  const link = (await screen.findAllByRole("button", { name: /^Show UAC .* in Documents$/ }))[0];
  press(link);
  fireEvent.click(await screen.findByRole("button", { name: "Back to Q2" }));
  selected(/^Analysis/);
  expect(document.activeElement).toBe(link);
  fireEvent.click(screen.getByRole("combobox", { name: "Show" }));
  fireEvent.click(await screen.findByRole("option", { name: "Open" }));
  expect(await screen.findByRole("textbox", { name: "Answer to Q1" })).toHaveValue("Yes, half days count");
});

test("back from a journeys badge keeps the zoom and returns to the same badge", async () => {
  setup(["test-analysis/journeys.json"]);
  await openAnalysis();
  const badge = await screen.findAllByRole("button", { name: "Open UAC 1.2 in the documents" });
  fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
  const zoom = screen.getByText(/^\d+%$/).textContent;
  expect(zoom).not.toBe("100%");
  press(badge[0]);
  selected("Documents");
  fireEvent.click(await screen.findByRole("button", { name: "Back to the journeys chart" }));
  selected(/^Analysis/);
  expect(screen.getByText(/^\d+%$/).textContent).toBe(zoom);
  expect(document.activeElement).toBe(badge[0]);
});

test("from journeys full screen the label is the same and focus lands on the inline badge", async () => {
  setup(["test-analysis/journeys.json"]);
  await openAnalysis();
  const inline = await screen.findAllByRole("button", { name: "Open UAC 1.2 in the documents" });
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  press(within(dialog).getAllByRole("button", { name: "Open UAC 1.2 in the documents" })[0]);
  fireEvent.click(await screen.findByRole("button", { name: "Back to the journeys chart" }));
  selected(/^Analysis/);
  expect(document.activeElement).toBe(inline[0]);
});

test("Alt+Left goes back while the button shows and stops the webview navigating; in a textarea it does nothing", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await openAnalysis();
  press(within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  await screen.findByRole("button", { name: "Back to Edge cases" });

  const area = document.body.appendChild(document.createElement("textarea"));
  area.focus();
  const typed = createEvent.keyDown(area, { key: "ArrowLeft", altKey: true });
  fireEvent(area, typed);
  expect(typed.defaultPrevented).toBe(false);
  expect(screen.getByRole("button", { name: "Back to Edge cases" })).toBeInTheDocument();
  area.remove();

  const ev = createEvent.keyDown(document.body, { key: "ArrowLeft", altKey: true });
  fireEvent(document.body, ev);
  expect(ev.defaultPrevented).toBe(true);
  selected(/^Analysis/);
  expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();

  const after = createEvent.keyDown(document.body, { key: "ArrowLeft", altKey: true });
  fireEvent(document.body, after);
  expect(after.defaultPrevented).toBe(false);
});

test("picking a tab yourself removes the button, and Analysis is let go", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await openAnalysis();
  press(within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  await screen.findByRole("button", { name: "Back to Edge cases" });
  fireEvent.click(screen.getByRole("tab", { name: "Design" }));
  expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: "Documents" }));
  expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  expect(screen.queryByRole("table", { name: "Edge cases", hidden: true })).toBeNull();
});

test("a change of feature removes the button", async () => {
  setGeneratorFeature("leave");
  setup(["test-analysis/test-analysis.md"], { workspaces: [...ONE, { feature: "pay", title: "Pay", feature_path: "/HR/Pay" }] });
  await openAnalysis();
  press(within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  await screen.findByRole("button", { name: "Back to Edge cases" });
  act(() => setGeneratorFeature("pay"));
  await waitFor(() => expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull());
});

test("Analysis is not mounted when you never jumped", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await screen.findByRole("tab", { name: "Documents" });
  selected("Documents");
  expect(screen.queryByRole("table", { name: "Edge cases", hidden: true })).toBeNull();
  expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
});

test("a second jump replaces the remembered origin", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await openAnalysis();
  press(within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  fireEvent.click(await screen.findByRole("button", { name: "Back to Edge cases" }));
  fireEvent.click(screen.getByRole("combobox", { name: "Show" }));
  fireEvent.click(await screen.findByRole("option", { name: "Answered" }));
  const card = await screen.findByRole("article", { name: /^Q2\./ });
  press(within(card).getAllByRole("button", { name: /^Show UAC .* in Documents$/ })[0]);
  expect(await screen.findByRole("button", { name: "Back to Q2" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Back to Edge cases" })).toBeNull();
});

test("Back puts the screen's scroll position back", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await openAnalysis();
  const scroller = screen.getByRole("tablist", { name: "Workspace" }).parentElement as HTMLElement;
  scroller.style.overflowY = "auto";
  let top = 480;
  const sets: number[] = [];
  Object.defineProperty(scroller, "scrollTop", { configurable: true, get: () => top, set: (v: number) => { sets.push(v); top = v; } });
  press(within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  await screen.findByRole("button", { name: "Back to Edge cases" });
  top = 0; // Documents is shorter: the browser clamped it.
  fireEvent.click(screen.getByRole("button", { name: "Back to Edge cases" }));
  expect(sets).toContain(480);
  expect(top).toBe(480);
});

const TWICE = { ...GEOMETRY, nodes: GEOMETRY.nodes.map((n) => (n.id === "check" ? { ...n, uac: ["UAC 1.2"] } : n)) };

test("from full screen, a badge on a later card returns to that card's badge, not the first with the name", async () => {
  setup(["test-analysis/journeys.json"], { geometry: TWICE });
  await openAnalysis();
  await screen.findAllByRole("button", { name: "Open UAC 1.2 in the documents" });
  const inlineCheck = document.querySelector<HTMLElement>('[data-uac-origin]:not([data-uac-full]) [data-step="check"]') as HTMLElement;
  const want = within(inlineCheck).getByRole("button", { name: "Open UAC 1.2 in the documents" });
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  const fullCheck = dialog.querySelector('[data-step="check"]') as HTMLElement;
  press(within(fullCheck).getByRole("button", { name: "Open UAC 1.2 in the documents" }));
  fireEvent.click(await screen.findByRole("button", { name: "Back to the journeys chart" }));
  expect(document.activeElement).toBe(want);
});

test("from full screen, Enter on a card returns to the matching inline card", async () => {
  setup(["test-analysis/journeys.json"], { geometry: TWICE });
  await openAnalysis();
  await screen.findAllByRole("button", { name: "Open UAC 1.2 in the documents" });
  const inlineCheck = document.querySelector<HTMLElement>('[data-uac-origin]:not([data-uac-full]) [data-step="check"]') as HTMLElement;
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  const fullCheck = dialog.querySelector('[data-step="check"]') as HTMLElement;
  fullCheck.focus();
  fireEvent.keyDown(fullCheck, { key: "Enter" });
  fireEvent.click(await screen.findByRole("button", { name: "Back to the journeys chart" }));
  expect(document.activeElement).toBe(inlineCheck);
});

test("the Back button is a floating pill in the window, not inside the workspace, and goes with the tab", async () => {
  setup(["test-analysis/test-analysis.md"]);
  await openAnalysis();
  press(within(await screen.findByRole("table", { name: "Edge cases" })).getByRole("button", { name: "Show UAC 1.2 in Documents" }));
  const back = await screen.findByRole("button", { name: "Back to Edge cases" });
  const pill = back.parentElement as HTMLElement;
  expect(pill.parentElement).toBe(document.body);
  expect(pill).toHaveClass("fixed", "bottom-6");
  expect(screen.getByRole("tablist", { name: "Workspace" }).parentElement).not.toContainElement(back);
  fireEvent.click(screen.getByRole("tab", { name: "Design" }));
  expect(screen.queryByRole("button", { name: /^Back to/ })).toBeNull();
  expect(pill.isConnected).toBe(false);
});
