import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import TestCaseGenerator from "../../../src/screens/TestCaseGenerator";
import { setAnswerRole } from "../../../src/lib/answerRole";
import { setGeneratorFeature } from "../../../src/lib/generatorFeature";
import { stampDate } from "../../../src/screens/TestCaseGenerator/clearedCopy";
import { GEOMETRY } from "./journeys/geometry.fixture";

beforeEach(() => setAnswerRole("ba"));
afterEach(() => { clearMocks(); localStorage.clear(); setGeneratorFeature(null); });

const INSTALLED = [{ kit: "qa-kit", name: "phx-test-case-generation", source: "Foundry", commit: null, installed: true,
  update_available: false, tcm: null, missing: false, description: null, screen: "test-case-generator", tools: [], ui_blocks: [] }];
const STATUS = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "pending", because: null }, design: { state: "pending", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "analysis", blocked: [], inputs: [], files: [], module: null, local_only: false, names: { module: null, feature: null, area: null }, note: null,
};

function renderScreen(answers: Record<string, unknown>, over: Partial<Parameters<typeof TestCaseGenerator>[0]> = {}) {
  mockIPC((cmd) => (cmd in answers ? answers[cmd] : null));
  const props = { org: "acme", project: "HR", pbi: null, onOpenImport: vi.fn(), onOpenSettings: vi.fn(), ...over };
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator {...props} />
    </QueryClientProvider>,
  );
  return props;
}

const PAGE = readFileSync(resolve(__dirname, "../../../src-tauri/tests/fixtures/answers/questions-page.md"), "utf8");
const PAGE_READ = {
  state: "page", title: "Leave", page_path: "/HR/Leave/Test Analysis/Questions and answers", text: PAGE, version: '"v1"',
  answering_as: "Avin Alwis", newer_on_wiki: false, store: "wiki",
};
const HIT = { file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" };

test("with the skill not installed it offers the search and a quiet line to Settings", async () => {
  const props = renderScreen({ skills_list_installed: [], skill_ask_pending: null });
  expect(await screen.findByText("The test case generation skill is not installed.")).toBeInTheDocument();
  expect(screen.getByRole("textbox", { name: "Find the feature's wiki page" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Set up a skill folder" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
  expect(props.onOpenSettings).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
});

test("answer-only: picking a page opens only its questions", async () => {
  const reads: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return [];
    if (cmd === "search_wiki_pages") return [HIT];
    if (cmd === "skill_questions_read") { reads.push((args as { target: unknown }).target); return PAGE_READ; }
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.change(await screen.findByRole("textbox", { name: "Find the feature's wiki page" }), { target: { value: "Leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  const region = await screen.findByRole("region", { name: "Questions for Leave" });
  expect(await within(region).findByRole("article", { name: "Q1. Do half days count against the balance?" })).toBeInTheDocument();
  expect(reads).toEqual([{ kind: "wiki", project: "HR", wiki: "HR.wiki", path: "/HR/Leave" }]);
  expect(screen.queryByRole("tab", { name: "Documents" })).toBeNull();
  expect(screen.queryByText(/generate-test-cases setup/)).toBeNull();
});

test("with workspaces, Answer its questions opens the page in place of the workspace, and Close comes back", async () => {
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_workspace_status") return STATUS;
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "search_wiki_pages") return [HIT];
    if (cmd === "skill_questions_read") return PAGE_READ;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  await screen.findByRole("table", { name: "Stages" });
  fireEvent.click(screen.getByRole("button", { name: "Set up another feature" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Find the feature's wiki page" }), { target: { value: "Leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  expect(screen.getByText(/generate-test-cases setup/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Answer its questions" }));
  expect(await screen.findByRole("region", { name: "Questions for Leave" })).toBeInTheDocument();
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(await screen.findByRole("table", { name: "Stages" })).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Questions for Leave" })).toBeNull();
});

test("the Analysis tab shows the panel for the workspace", async () => {
  const reads: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_workspace_status") return STATUS;
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") { reads.push((args as { target: unknown }).target); return PAGE_READ; }
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  expect(await screen.findByRole("heading", { name: "Waiting on an answer" })).toBeInTheDocument();
  // The tab count and the panel read the same page; every read is this workspace's.
  expect(reads.length).toBeGreaterThan(0);
  expect(reads.every((t) => JSON.stringify(t) === JSON.stringify({ kind: "workspace", feature: "leave" }))).toBe(true);
});

test("installed with no workspace says how to start one", async () => {
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: [], skill_ask_pending: null });
  expect(await screen.findByText("No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant.")).toBeInTheDocument();
});

test("one workspace opens by itself with its stages and tabs", async () => {
  renderScreen({
    skills_list_installed: INSTALLED,
    skill_workspaces: [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }],
    skill_workspace_status: STATUS, skill_ask_pending: null, skill_questions_read: { state: "not_published" },
  });
  expect(await screen.findByRole("table", { name: "Stages" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Documents" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: /^Analysis/ }));
  expect(screen.getByText(/No test analysis yet/)).toBeInTheDocument();
  expect(screen.getByText("No PBI picked. Pick one in the bar above to send cases to its queue.")).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/Auto Run/);
});

const ONE = [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }];
const TWO = [...ONE, { feature: "payroll", title: "Payroll", feature_path: "/HR/Payroll" }];
const PBI = { id: 42, title: "Leave", work_item_type: "Product Backlog Item", project: "HR" };

test("a picked PBI is named on the header line", async () => {
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: ONE, skill_workspace_status: STATUS, skill_ask_pending: null }, { pbi: PBI });
  expect(await screen.findByText("PBI #42 Leave")).toBeInTheDocument();
});

test("a failed workspace list shows its error and Try again, not the empty line", async () => {
  let calls = 0;
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") { calls += 1; throw "The workspace folder could not be read."; }
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  expect(await screen.findByText("The workspace folder could not be read.")).toBeInTheDocument();
  expect(screen.queryByText(/No workspace yet/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(calls).toBe(2));
});

test("a status error shows the plain sentence and Try again reads it again", async () => {
  let calls = 0;
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_workspace_status") { calls += 1; throw "That workspace could not be read."; }
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  const msg = await screen.findByText("That workspace could not be read.");
  expect(msg.textContent).not.toMatch(/^Error/);
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(calls).toBe(2));
});

test("a saved feature that is not listed, with two workspaces, chooses nothing", async () => {
  setGeneratorFeature("gone");
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: TWO, skill_workspace_status: STATUS, skill_ask_pending: null });
  await screen.findByText(/No PBI picked/);
  await waitFor(() => expect(screen.queryByRole("table", { name: "Stages" })).toBeNull());
});

test("Show it on another feature's step clears a picked page and shows that workspace", async () => {
  setGeneratorFeature("leave");
  const ask = { id: 12, feature: "payroll", kind: "confirm", title: "Use it?", text: "t", files: [], payload: null };
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return TWO;
    if (cmd === "skill_workspace_status") return STATUS;
    if (cmd === "skill_ask_pending") return ask;
    if (cmd === "search_wiki_pages") return [HIT];
    if (cmd === "skill_questions_read") return PAGE_READ;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  await screen.findByRole("table", { name: "Stages" });
  fireEvent.click(screen.getByRole("button", { name: "Set up another feature" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Find the feature's wiki page" }), { target: { value: "Leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  fireEvent.click(screen.getByRole("button", { name: "Answer its questions" }));
  expect(await screen.findByRole("region", { name: "Questions for Leave" })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Show it" }));
  expect(await screen.findByRole("table", { name: "Stages" })).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Questions for Leave" })).toBeNull();
});

test("a waiting question shows even with no workspace", async () => {
  const ask = { id: 10, feature: null, kind: "confirm", title: "Use the newer page?", text: "The wiki has a newer page.", files: [], payload: null };
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: [], skill_ask_pending: ask });
  expect(await screen.findByText("Use the newer page?")).toBeInTheDocument();
});

test("a waiting question shows even when the skill is not installed", async () => {
  const ask = { id: 11, feature: null, kind: "confirm", title: "Use the newer page?", text: "The wiki has a newer page.", files: [], payload: null };
  renderScreen({ skills_list_installed: [], skill_ask_pending: ask });
  expect(await screen.findByText("The test case generation skill is not installed.")).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Use the newer page?" })).toBeInTheDocument();
});

test("Refresh reads the workspace status again", async () => {
  let calls = 0;
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_workspace_status") { calls += 1; return STATUS; }
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  await screen.findByRole("table", { name: "Stages" });
  expect(calls).toBe(1);
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(calls).toBe(2));
});

test("changing the project clears the picked page", async () => {
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return [];
    if (cmd === "search_wiki_pages")
      return [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" }];
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const ui = (project: string) => (
    <QueryClientProvider client={qc}>
      <TestCaseGenerator org="acme" project={project} pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>
  );
  const { rerender } = render(ui("HR"));
  fireEvent.change(await screen.findByLabelText("Find the feature's wiki page"), { target: { value: "leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  expect(screen.getByText(/\/tcm:generate-test-cases setup/)).toBeInTheDocument();
  rerender(ui("Payroll"));
  expect(screen.queryByText(/\/tcm:generate-test-cases setup/)).toBeNull();
});

test("the installed screen says where the skill is set up", async () => {
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: [], skill_ask_pending: null,
    get_app_settings: { skill_folders: [{ path: "C:\\Work\\Proj", enabled: true }] } });
  expect(await screen.findByText("Set up for: Proj")).toBeInTheDocument();
});

function renderTwoOrgs(answers: Record<string, unknown>) {
  mockIPC((cmd) => (cmd in answers ? answers[cmd] : null));
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const ui = (org: string) => (
    <QueryClientProvider client={qc}>
      <TestCaseGenerator org={org} project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>
  );
  const r = render(ui("acme"));
  return (org: string) => r.rerender(ui(org));
}

test("a picked page and its typed answers do not follow a change of organization", async () => {
  const setOrg = renderTwoOrgs({ skills_list_installed: [], search_wiki_pages: [HIT], skill_questions_read: PAGE_READ });
  fireEvent.change(await screen.findByRole("textbox", { name: "Find the feature's wiki page" }), { target: { value: "Leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  fireEvent.change(await screen.findByRole("textbox", { name: "Answer to Q1" }), { target: { value: "Yes" } });
  setOrg("beta");
  await waitFor(() => expect(screen.queryByRole("region", { name: "Questions for Leave" })).toBeNull());
  expect(screen.queryByRole("textbox", { name: "Answer to Q1" })).toBeNull();
});

test("the Analysis tab's typed answers do not follow a change of organization", async () => {
  const setOrg = renderTwoOrgs({
    skills_list_installed: INSTALLED, skill_workspaces: ONE, skill_workspace_status: STATUS,
    skill_ask_pending: null, skill_questions_read: PAGE_READ,
  });
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  fireEvent.change(await screen.findByRole("textbox", { name: "Answer to Q1" }), { target: { value: "Yes" } });
  setOrg("beta");
  await waitFor(() => expect(screen.getByRole("textbox", { name: "Answer to Q1" })).toHaveValue(""));
});

test("a UAC badge opens the Documents tab and a question badge the Analysis tab at its card", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }));
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_workspace_status")
      return { ...STATUS, files: ["test-analysis/journeys.json"], inputs: [{ kind: "requirement", page: "/HR/Leave/Requirement/Doc A", file: "requirement/Doc A.md", version: null }] };
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") return PAGE_READ;
    if (cmd === "skill_journeys_layout") return { geometry: GEOMETRY, reason: null, problems: [] };
    if (cmd === "skill_workspace_file") return (args as { path: string }).path.startsWith("requirement") ? "# Doc A\n\nUAC 1.2 is whole days." : "";
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Open UAC 1.2 in the documents" }));
  expect(screen.getByRole("tab", { name: "Documents" })).toHaveAttribute("aria-selected", "true");
  await waitFor(() => expect(document.querySelector("[data-seek]")).not.toBeNull());
  fireEvent.click(screen.getByRole("tab", { name: /^Analysis/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Show Q1 in the answers (open)" }));
  expect(screen.getByRole("tab", { name: /^Analysis/ })).toHaveAttribute("aria-selected", "true");
  const box = await screen.findByRole("textbox", { name: "Answer to Q1" });
  await waitFor(() => expect(document.activeElement).toBe(box));
});

test("a badge seek does not follow a switch to another feature", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }));
  setGeneratorFeature("leave");
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return [...ONE, { feature: "pay", title: "Pay", feature_path: "/HR/Pay" }];
    if (cmd === "skill_workspace_status")
      return { ...STATUS, files: ["test-analysis/journeys.json"], inputs: [{ kind: "requirement", page: "/HR/Leave/Requirement/Doc A", file: "requirement/Doc A.md", version: null }] };
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") return PAGE_READ;
    if (cmd === "skill_journeys_layout") return { geometry: GEOMETRY, reason: null, problems: [] };
    if (cmd === "skill_workspace_file") return (args as { path: string }).path.startsWith("requirement") ? "# Doc A\n\nUAC 1.2 is whole days." : "";
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Show Q1 in the answers (open)" }));
  const box = await screen.findByRole("textbox", { name: "Answer to Q1" });
  await waitFor(() => expect(document.activeElement).toBe(box));
  act(() => setGeneratorFeature("pay"));
  const other = await screen.findByRole("textbox", { name: "Answer to Q1" });
  await new Promise((r) => setTimeout(r, 50));
  expect(document.activeElement).not.toBe(other);
  expect(screen.queryByText(/is not on the questions page/)).toBeNull();
});

test("a badge seek is gone for good after a switch, so coming back does not replay it", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }));
  setGeneratorFeature("leave");
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return [...ONE, { feature: "pay", title: "Pay", feature_path: "/HR/Pay" }];
    if (cmd === "skill_workspace_status") return { ...STATUS, files: ["test-analysis/journeys.json"] };
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") return PAGE_READ;
    if (cmd === "skill_journeys_layout") return { geometry: GEOMETRY, reason: null, problems: [] };
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Show Q1 in the answers (open)" }));
  const box = await screen.findByRole("textbox", { name: "Answer to Q1" });
  await waitFor(() => expect(document.activeElement).toBe(box));
  act(() => setGeneratorFeature("pay"));
  await screen.findByRole("textbox", { name: "Answer to Q1" });
  act(() => setGeneratorFeature("leave"));
  const back = await screen.findByRole("textbox", { name: "Answer to Q1" });
  await new Promise((r) => setTimeout(r, 50));
  expect(document.activeElement).not.toBe(back);
  expect(screen.getByRole("combobox", { name: "Show" })).toHaveTextContent("Open");
});

// ---- Clear to History ----
const STAMP = "20261211T093012Z";
const THREE = [
  { feature: "a", title: "Alpha", feature_path: "/HR/Alpha" },
  { feature: "b", title: "Beta", feature_path: "/HR/Beta" },
  { feature: "c", title: "Gamma", feature_path: "/HR/Gamma" },
];
const hrow = (feature: string, title: string, cleared: string | null) => ({
  feature, title, feature_path: `/HR/${title}`, wiki: "HR.wiki", local_only: false, module: null, feature_name: null, area: null,
  analysis: "pending", design: "pending", upload: "pending", case_ids: [], cleared,
});

function renderClear(over: { fileArgs?: unknown[]; statusArgs?: unknown[]; clearArgs?: unknown[]; workspaces?: unknown[]; history?: unknown[]; status?: object } = {}) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const invalidated: unknown[] = [];
  let cleared = false;
  const orig = qc.invalidateQueries.bind(qc);
  qc.invalidateQueries = ((f: { queryKey?: unknown }) => { invalidated.push(f?.queryKey); return orig(f as never); }) as never;
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return cleared ? [] : (over.workspaces ?? THREE);
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_history") return over.history ?? [hrow("a", "Alpha", null), hrow("old", "Old", STAMP)];
    if (cmd === "skill_workspace_status") { over.statusArgs?.push(args); return { ...STATUS, ...(over.status ?? {}), feature: (args as { feature: string }).feature }; }
    if (cmd === "skill_workspace_file") { over.fileArgs?.push(args); return "Some text"; }
    if (cmd === "skill_workspace_clear_check") return { asking: null, queued: 0, queued_unreadable: false };
    if (cmd === "skill_workspace_clear") { cleared = true; over.clearArgs?.push(args); return hrow((args as { feature: string }).feature, "x", STAMP); }
    return null;
  });
  render(
    <QueryClientProvider client={qc}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  return { invalidated };
}

test("Clear and confirm invalidates the lists and selects the row after the cleared one", async () => {
  setGeneratorFeature("b");
  const clearArgs: unknown[] = [];
  const { invalidated } = renderClear({ clearArgs });
  fireEvent.click(await screen.findByRole("button", { name: "Clear" }));
  { const b = await screen.findByRole("button", { name: "Move to History" }); await waitFor(() => expect(b).toBeEnabled()); fireEvent.click(b); }
  await waitFor(() => expect(clearArgs).toEqual([{ organization: "acme", feature: "b", discardQueued: false }]));
  await waitFor(() => expect(localStorage.getItem("tcm-v2-generator-feature")).toBe("c"));
  expect(invalidated).toContainEqual(["skill-workspaces", "acme"]);
  expect(invalidated).toContainEqual(["skill-history"]);
});

test("clearing the last row selects the one before; clearing the only one shows the empty line", async () => {
  setGeneratorFeature("c");
  renderClear();
  fireEvent.click(await screen.findByRole("button", { name: "Clear" }));
  { const b = await screen.findByRole("button", { name: "Move to History" }); await waitFor(() => expect(b).toBeEnabled()); fireEvent.click(b); }
  await waitFor(() => expect(localStorage.getItem("tcm-v2-generator-feature")).toBe("b"));
});

test("clearing the only feature runs the clear and shows the empty state", async () => {
  setGeneratorFeature("leave");
  const clearArgs: unknown[] = [];
  renderClear({ workspaces: ONE, clearArgs });
  fireEvent.click(await screen.findByRole("button", { name: "Clear" }));
  { const b = await screen.findByRole("button", { name: "Move to History" }); await waitFor(() => expect(b).toBeEnabled()); fireEvent.click(b); }
  await waitFor(() => expect(clearArgs).toEqual([{ organization: "acme", feature: "leave", discardQueued: false }]));
  expect(await screen.findByText(/No workspace yet/)).toBeInTheDocument();
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Move to History" })).toBeNull();
  expect(localStorage.getItem("tcm-v2-generator-feature")).toBeNull();
});

test("Cancel on the confirm keeps everything", async () => {
  const clearArgs: unknown[] = [];
  renderClear({ workspaces: ONE, clearArgs });
  fireEvent.click(await screen.findByRole("button", { name: "Clear" }));
  fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("button", { name: "Move to History" })).toBeNull();
  expect(clearArgs).toEqual([]);
});

test("a cleared copy shows the banner, reads through the stamp and offers nothing to change", async () => {
  const statusArgs: unknown[] = [];
  const fileArgs: unknown[] = [];
  renderClear({ workspaces: ONE, statusArgs, fileArgs, status: { inputs: [{ kind: "requirement", page: "p", file: "requirement/A.md", version: null }] } });
  await screen.findByRole("table", { name: "Stages" });
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  fireEvent.click(await screen.findByRole("button", { name: /Old/ }));
  expect(await screen.findByText(/^Cleared on .+\. Read-only\.$/)).toBeInTheDocument();
  expect(screen.getByText(`Cleared on ${stampDate(STAMP).toLocaleString()}. Read-only.`)).toBeInTheDocument();
  await waitFor(() => expect(statusArgs).toContainEqual({ organization: "acme", feature: "old", cleared: STAMP }));
  await waitFor(() => expect(fileArgs).toContainEqual({ organization: "acme", feature: "old", path: "requirement/A.md", cleared: STAMP }));
  expect(screen.queryByRole("tab", { name: "Send to queue" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Refresh" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Set up another feature" })).toBeNull();
  expect(screen.queryByText(/generate-test-cases/)).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: /^Analysis/ }));
  expect(screen.queryByRole("heading", { name: "Waiting on an answer" })).toBeNull();
  expect(screen.queryByRole("region", { name: /Questions/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByText(/^Cleared on/)).toBeNull());
  expect(screen.getByRole("button", { name: "Clear" })).toBeInTheDocument();
});

test("a UAC link on the Analysis tab switches to the Documents tab", async () => {
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }];
    if (cmd === "skill_workspace_status") return { ...STATUS, files: ["test-analysis/test-analysis.md"] };
    if (cmd === "skill_workspace_file") return "### Apply\n#### Edge cases\n| No. | Edge case | UACs | Derived or stated |\n|---|---|---|---|\n| EC1 | No balance. | UAC 1.2 | Stated |\n";
    if (cmd === "skill_questions_read") return { state: "not_published" };
    void args;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Show UAC 1.2 in Documents" }));
  expect(screen.getByRole("tab", { name: "Documents" })).toHaveAttribute("aria-selected", "true");
});

test("a UAC link in a question card keeps the answer being typed", async () => {
  Element.prototype.scrollIntoView = vi.fn();
  mockIPC((cmd) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_workspace_status") return STATUS;
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_questions_read") return PAGE_READ;
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  fireEvent.change(await screen.findByRole("textbox", { name: "Answer to Q1" }), { target: { value: "Yes, half days count" } });
  // The UAC links sit in Q2's edge case table, which the Answered view shows.
  fireEvent.click(screen.getByRole("combobox", { name: "Show" }));
  fireEvent.click(await screen.findByRole("option", { name: "Answered" }));
  fireEvent.click((await screen.findAllByRole("button", { name: /^Show UAC .* in Documents$/ }))[0]);
  expect(screen.getByRole("tab", { name: "Documents" })).toHaveAttribute("aria-selected", "true");
  expect(screen.queryByRole("textbox", { name: "Answer to Q1" })).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: /^Analysis/ }));
  expect(await screen.findByRole("textbox", { name: "Answer to Q1" })).toHaveValue("Yes, half days count");
});

test("a cleared copy's journeys carry the stamp, draw no question dot and never read the questions", async () => {
  const layoutArgs: unknown[] = [];
  const questionReads: unknown[] = [];
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  mockIPC((cmd, args) => {
    if (cmd === "skills_list_installed") return INSTALLED;
    if (cmd === "skill_workspaces") return ONE;
    if (cmd === "skill_ask_pending") return null;
    if (cmd === "skill_history") return [hrow("leave", "Leave", null), hrow("old", "Old", STAMP)];
    if (cmd === "skill_workspace_status") return { ...STATUS, feature: (args as { feature: string }).feature, files: ["test-analysis/test-analysis.md", "test-analysis/journeys.json"] };
    if (cmd === "skill_workspace_file") return "### Apply\n\nNothing else.";
    if (cmd === "skill_journeys_layout") { layoutArgs.push(args); return { geometry: GEOMETRY, reason: null, problems: [] }; }
    if (cmd === "skill_questions_read") { questionReads.push(args); return PAGE_READ; }
    return null;
  });
  render(
    <QueryClientProvider client={qc}>
      <TestCaseGenerator org="acme" project="HR" pbi={null} onOpenImport={vi.fn()} onOpenSettings={vi.fn()} />
    </QueryClientProvider>,
  );
  await screen.findByRole("table", { name: "Stages" });
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  fireEvent.click(await screen.findByRole("button", { name: /Old/ }));
  await screen.findByText(/^Cleared on .+\. Read-only\.$/);
  fireEvent.click(await screen.findByRole("tab", { name: /^Analysis/ }));
  await waitFor(() => expect(layoutArgs).toContainEqual({ organization: "acme", feature: "old", cleared: STAMP }));
  await screen.findByRole("button", { name: /^Open UAC .* in the documents$/ });
  // The chart is drawn (its question badges are there) but no badge carries the open-question dot.
  expect(screen.getAllByRole("button", { name: /^Show Q\d+ in the answers/ }).length).toBeGreaterThan(0);
  expect(screen.queryByRole("button", { name: /in the answers \(open\)$/ })).toBeNull();
  // Only the live feature (behind the history view) is read, never the cleared copy.
  expect(questionReads.filter((a) => (a as { target: { feature: string } }).target.feature === "old")).toEqual([]);
});
