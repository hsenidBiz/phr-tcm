// The API Templates tab: the templates an assistant has proven on this
// machine, for the owner to read and - the one action there is - remove.
//
// Everything here comes from local files through two commands and one
// event, so the tests mock exactly those: the overview, the remove, and
// the change event Rust emits when a prove or run finishes.

import { GLOSSARY } from "../../../src/lib/glossary";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { afterEach, expect, test, vi } from "vitest";
import { saveApiWrites } from "../../../src/lib/apiTemplates";
import { toast } from "../../../src/lib/toast";
import ApiTemplates from "../../../src/screens/ApiTemplates/index";

vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));

afterEach(() => {
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

function template(over: Record<string, unknown> = {}) {
  return {
    id: "pms-create-draft-cycle",
    title: "Create a draft performance cycle",
    module: "PMS / Performance Cycle",
    effect: "create",
    description: "Cycle setup and evaluation rules; leaves the cycle in Draft.",
    sources: ["Pages/PerformanceCycle/Index.CycleSetup.cshtml.cs:95"],
    antiforgery: { page: "/hr/pmsv10/performancecycle?mode=create" },
    params: [
      { name: "cycleName", type: "string", required: true, description: "Shown in the cycle list" },
      { name: "ratingMethodId", type: "number", required: true, lookup: "SELECT id FROM rating_method" },
    ],
    steps: [
      {
        name: "save setup",
        method: "POST",
        path: "/hr/pmsv10/performancecycle",
        query: { handler: "SaveCycleSetup" },
        form: { CycleName: "{{cycleName}}", RatingMethodId: "{{ratingMethodId}}" },
        expect: { status: 200, json: { success: true } },
        capture: { cycleId: "$.cycleId" },
      },
      {
        name: "save rules",
        method: "POST",
        path: "/hr/pmsv10/performancecycle",
        query: { handler: "SaveEvaluationRules" },
        json: { cycleId: "{{cycleId}}", selfEvaluation: true },
      },
    ],
    outputs: ["cycleId"],
    proven: {
      at: "2026-09-28 10:15:00",
      origin: "https://hrmmainphdev01.phrsandbox.dev",
      account: "hr.admin",
      outputs: { cycleId: 272 },
    },
    ...over,
  };
}

const RUNS = [
  { at: "2026-09-28 11:30:00", account: "hr.admin", ok: true, outputs: { cycleId: 301 } },
  {
    at: "2026-09-28 11:00:00",
    account: "hr.manager",
    ok: false,
    failed_step: "save rules",
    detail: "Expected success true, got false.",
    outputs: { cycleId: 300 },
  },
];

const OVERVIEW = {
  origin: "https://hrmmainphdev01.phrsandbox.dev",
  templates: [
    { template: template(), runs: RUNS },
    {
      template: template({
        id: "pms-publish-cycle",
        title: "Publish a performance cycle",
        effect: "edit",
        params: [{ name: "cycleId", type: "number", required: true }],
      }),
      runs: [],
    },
    {
      template: template({
        id: "goals-remove-goal",
        title: "Remove a goal",
        module: "PMS / Goals",
        effect: "delete",
      }),
      runs: [],
    },
  ],
};

type Handler = (cmd: string, args: unknown) => unknown;

const CONFIRMED = { state: "confirmed", last_failure: null };

/** What the Rust side sends: every template carries its state here and every
 * flow has an entry. A mock that names none gets Confirmed. */
function withHere(overview: unknown) {
  const o = overview as { templates?: Record<string, unknown>[]; flows?: { id: string }[]; flow_here?: unknown };
  return {
    ...o,
    templates: (o.templates ?? []).map((t) => ({ here: CONFIRMED, ...t })),
    flow_here: o.flow_here ?? Object.fromEntries((o.flows ?? []).map((f) => [f.id, CONFIRMED])),
  };
}

function mockOverview(overview: unknown, extra: Handler = () => undefined) {
  const filled = withHere(overview);
  const calls: Array<{ cmd: string; args: unknown }> = [];
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "api_templates_overview") return filled;
      return extra(cmd, args);
    },
    { shouldMockEvents: true },
  );
  return calls;
}

function renderScreen(onOpenAiBridge = vi.fn(), project = "proj") {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const { unmount } = render(
    <QueryClientProvider client={qc}>
      <ApiTemplates org="acme" project={project} onOpenAiBridge={onOpenAiBridge} />
    </QueryClientProvider>,
  );
  return { onOpenAiBridge, unmount };
}

/** Over to the Flows view, where the maps are, once the overview is in. */
async function showFlows() {
  fireEvent.click(await screen.findByRole("tab", { name: /^Flows/ }));
}

test("the header's Test files button opens the project's Test files", async () => {
  const calls = mockOverview(OVERVIEW, (cmd) =>
    cmd === "test_files_list" ? [{ name: "appraisal.pdf", size: 2048, modified: "1" }] : undefined,
  );
  renderScreen();
  await screen.findByRole("listitem", { name: "Create a draft performance cycle" });

  fireEvent.click(screen.getByRole("button", { name: "Test files" }));
  const dialog = await screen.findByRole("dialog", { name: "Test files" });
  expect(await within(dialog).findByText("appraisal.pdf")).toBeInTheDocument();
  expect(within(dialog).getByText("2.0 KB")).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "test_files_list")?.args).toEqual(
    expect.objectContaining({ organization: "acme", project: "proj" }),
  );
  fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Test files" })).not.toBeInTheDocument());
});

test("an expanded step names the test files it uploads", async () => {
  const withFiles = {
    ...OVERVIEW,
    templates: OVERVIEW.templates.map((s, i) =>
      i === 0
        ? {
            ...s,
            template: {
              ...s.template,
              steps: s.template.steps.map((st, j) => (j === 0 ? { ...st, files: { Document: "appraisal.pdf" } } : st)),
            },
          }
        : s,
    ),
  };
  mockOverview(withFiles);
  renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  expect(within(within(row).getByTestId("template-details")).getByText("Document ← appraisal.pdf")).toBeInTheDocument();
});

test("groups templates by module and filters by title, module or id", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  const cycle = await screen.findByRole("region", { name: "PMS / Performance Cycle" });
  const goals = screen.getByRole("region", { name: "PMS / Goals" });
  expect(within(cycle).getByText("Create a draft performance cycle")).toBeInTheDocument();
  expect(within(cycle).getByText("Publish a performance cycle")).toBeInTheDocument();
  expect(within(goals).getByText("Remove a goal")).toBeInTheDocument();

  const search = screen.getByRole("textbox", { name: "Search templates" });

  // By title.
  fireEvent.change(search, { target: { value: "publish" } });
  expect(screen.getByText("Publish a performance cycle")).toBeInTheDocument();
  expect(screen.queryByText("Create a draft performance cycle")).not.toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "PMS / Goals" })).not.toBeInTheDocument();

  // By module.
  fireEvent.change(search, { target: { value: "goals" } });
  expect(screen.getByText("Remove a goal")).toBeInTheDocument();
  expect(screen.queryByText("Publish a performance cycle")).not.toBeInTheDocument();

  // By id.
  fireEvent.change(search, { target: { value: "pms-create-draft" } });
  expect(screen.getByText("Create a draft performance cycle")).toBeInTheDocument();
  expect(screen.queryByText("Remove a goal")).not.toBeInTheDocument();

  // Nothing matches: says so.
  fireEvent.change(search, { target: { value: "zzzz" } });
  expect(screen.getByText(/No template matches/)).toBeInTheDocument();
});

test("a comma in the template search shows what matches any alternative", async () => {
  mockOverview(OVERVIEW);
  renderScreen();
  await screen.findByRole("region", { name: "PMS / Performance Cycle" });
  fireEvent.change(screen.getByRole("textbox", { name: "Search templates" }), {
    target: { value: "publish, remove a goal" },
  });
  expect(screen.getByText("Publish a performance cycle")).toBeInTheDocument();
  expect(screen.getByText("Remove a goal")).toBeInTheDocument();
  expect(screen.queryByText("Create a draft performance cycle")).not.toBeInTheDocument();
});

test("a row shows its effect badge and last run, and keeps its parameters and proof for its details", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  const create = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  const badge = within(create).getByText("create").parentElement!;
  expect(badge.className).toContain("text-success");
  expect(badge.className).toContain("bg-success/15");
  // The count and the proof are in the details, not the line to scan.
  expect(within(create).queryByText(/parameters?$/)).toBeNull();
  expect(within(create).queryByText(/^proven /)).toBeNull();
  // The newest run is first: it succeeded.
  expect(within(create).getByText(/last run/)).toBeInTheDocument();
  expect(within(create).getByText("succeeded")).toBeInTheDocument();

  const publish = screen.getByRole("listitem", { name: "Publish a performance cycle" });
  const edit = within(publish).getByText("edit").parentElement!;
  expect(edit.className).toContain("text-warning");
  expect(edit.className).toContain("bg-warning/15");
  expect(within(publish).getByText("never run")).toBeInTheDocument();

  const goal = screen.getByRole("listitem", { name: "Remove a goal" });
  const del = within(goal).getByText("delete").parentElement!;
  expect(del.className).toContain("text-danger");
  expect(del.className).toContain("bg-danger/15");
});

test("a read template shows a read badge", async () => {
  mockOverview({
    ...OVERVIEW,
    templates: [{ template: template({ id: "pms-look-up-cycle", title: "Look up a cycle", effect: "read" }), runs: [] }],
  });
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Look up a cycle" });
  const badge = within(row).getByText("read").parentElement!;
  expect(badge.className).toContain("text-muted");
  expect(badge.className).toContain("bg-muted/15");
});

// jsdom does no layout, so this pins the class that keeps the title from
// being squeezed into a column of word fragments by a long stage line.
test("a row's title keeps a readable width, so the items beside it wrap instead", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  const title = within(row).getByText("Create a draft performance cycle");
  expect(title.className).toContain("min-w-[16rem]");
  expect(title.className).toContain("break-words");
});

test("expanding a row shows params, steps, sources, evidence and runs, read-only", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  // Folded to start with: no detail on show.
  expect(within(row).queryByText("Cycle setup and evaluation rules; leaves the cycle in Draft.")).not.toBeInTheDocument();

  const toggle = within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" });
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(toggle);
  expect(toggle).toHaveAttribute("aria-expanded", "true");

  const details = within(row).getByTestId("template-details");
  expect(within(details).getByText("Cycle setup and evaluation rules; leaves the cycle in Draft.")).toBeInTheDocument();

  // Parameters: name, type, required, description, lookup hint.
  const params = within(details).getByRole("table", { name: "Parameters" });
  expect(within(params).getByText("cycleName")).toBeInTheDocument();
  expect(within(params).getByText("Shown in the cycle list")).toBeInTheDocument();
  expect(within(params).getByText("ratingMethodId")).toBeInTheDocument();
  expect(within(params).getByText("SELECT id FROM rating_method")).toBeInTheDocument();

  // Steps in order: method, path + handler, body fields, expect, captures.
  const steps = within(details).getByRole("list", { name: "Steps" });
  const items = within(steps).getAllByRole("listitem");
  expect(items).toHaveLength(2);
  expect(items[0]).toHaveTextContent("POST");
  expect(items[0]).toHaveTextContent("/hr/pmsv10/performancecycle?handler=SaveCycleSetup");
  expect(items[0]).toHaveTextContent("CycleName, RatingMethodId");
  expect(items[0]).toHaveTextContent("status 200");
  expect(items[0]).toHaveTextContent("cycleId ← $.cycleId");
  expect(items[1]).toHaveTextContent("?handler=SaveEvaluationRules");
  expect(items[1]).toHaveTextContent("cycleId, selfEvaluation");

  // Sources as file:line.
  expect(within(details).getByText("Pages/PerformanceCycle/Index.CycleSetup.cshtml.cs:95")).toBeInTheDocument();

  // The proving evidence: what it created.
  const proof = within(details).getByTestId("template-proof");
  expect(proof).toHaveTextContent("cycleId: 272");
  expect(proof).toHaveTextContent("hr.admin");

  // The runs: time, account, ok or failed at a step, outputs.
  const runs = within(details).getByRole("list", { name: "Runs" });
  const runItems = within(runs).getAllByRole("listitem");
  expect(runItems).toHaveLength(2);
  expect(runItems[0]).toHaveTextContent("hr.admin");
  expect(runItems[0]).toHaveTextContent("cycleId: 301");
  expect(runItems[1]).toHaveTextContent("hr.manager");
  expect(runItems[1]).toHaveTextContent("failed at save rules");
  expect(runItems[1]).toHaveTextContent("Expected success true, got false.");

  // Read-only: nothing to type into, nothing to edit or run.
  expect(within(details).queryByRole("textbox")).not.toBeInTheDocument();
  expect(within(details).queryByRole("button")).not.toBeInTheDocument();
  expect(within(row).queryByRole("button", { name: /edit/i })).not.toBeInTheDocument();
  expect(within(row).queryByRole("button", { name: /^run/i })).not.toBeInTheDocument();

  fireEvent.click(within(row).getByRole("button", { name: "Hide details of Create a draft performance cycle" }));
  expect(within(row).queryByTestId("template-details")).not.toBeInTheDocument();
});

test("the proof line names the environment it was proven in, and the host when it names none", async () => {
  const proven = (environment?: string) => ({
    ...OVERVIEW,
    templates: [
      {
        template: template({
          proven: { ...template().proven, ...(environment ? { environment } : {}) },
        }),
        runs: [],
      },
    ],
  });
  mockOverview(proven("QA"));
  const first = renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const proof = within(row).getByTestId("template-proof");
  expect(proof).toHaveTextContent("as hr.admin on QA");
  expect(proof).not.toHaveTextContent("hrmmainphdev01.phrsandbox.dev");
  first.unmount();

  // A proof saved before environments existed keeps saying where it was.
  mockOverview(proven());
  renderScreen();
  const old = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(old).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  expect(within(old).getByTestId("template-proof")).toHaveTextContent("against hrmmainphdev01.phrsandbox.dev");
});

test("Remove asks first, names the template and its effect, then removes it", async () => {
  const calls = mockOverview(OVERVIEW, (cmd) => (cmd === "api_templates_remove" ? null : undefined));
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Remove Create a draft performance cycle" }));

  let dialog = screen.getByRole("dialog");
  expect(within(dialog).getByRole("heading", { name: "Remove Create a draft performance cycle?" })).toBeInTheDocument();
  expect(dialog).toHaveTextContent("This template creates data.");
  expect(dialog).toHaveTextContent(
    "It is removed for every environment, with this environment's run history. There is no undo; the assistant can prove it again.",
  );

  // Keep: nothing is removed.
  fireEvent.click(within(dialog).getByRole("button", { name: "Keep" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(calls.filter((c) => c.cmd === "api_templates_remove")).toHaveLength(0);

  // Remove: once, with the right id.
  fireEvent.click(within(row).getByRole("button", { name: "Remove Create a draft performance cycle" }));
  dialog = screen.getByRole("dialog");
  fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "api_templates_remove")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "api_templates_remove")?.args).toEqual({
    organization: "acme",
    project: "proj",
    id: "pms-create-draft-cycle", environment: "",
  });
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  // The list is read again after a removal.
  await waitFor(() => expect(calls.filter((c) => c.cmd === "api_templates_overview").length).toBeGreaterThan(1));
});

test("the remove dialog names the effect of an edit and a delete template", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  const publish = await screen.findByRole("listitem", { name: "Publish a performance cycle" });
  fireEvent.click(within(publish).getByRole("button", { name: "Remove Publish a performance cycle" }));
  expect(screen.getByRole("dialog")).toHaveTextContent("This template edits data.");
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Keep" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

  const goal = screen.getByRole("listitem", { name: "Remove a goal" });
  fireEvent.click(within(goal).getByRole("button", { name: "Remove Remove a goal" }));
  expect(screen.getByRole("dialog")).toHaveTextContent("This template deletes data.");
});

test("the list refreshes when the change event arrives", async () => {
  // The answer changes mid-test, as it does when a prove saves a new one.
  let overview: unknown = { origin: OVERVIEW.origin, templates: [OVERVIEW.templates[0]] };
  mockIPC((cmd) => (cmd === "api_templates_overview" ? withHere(overview) : undefined), { shouldMockEvents: true });
  renderScreen();

  await screen.findByText("Create a draft performance cycle");
  expect(screen.queryByText("Remove a goal")).not.toBeInTheDocument();

  overview = OVERVIEW;
  await act(() => emit("api-templates-changed", { id: "goals-remove-goal" }));
  expect(await screen.findByText("Remove a goal")).toBeInTheDocument();
});

test("the header shows the environment host and the switch state, which opens AI Bridge", async () => {
  mockOverview(OVERVIEW);
  const { onOpenAiBridge } = renderScreen();

  expect(await screen.findByText("hrmmainphdev01.phrsandbox.dev")).toBeInTheDocument();
  expect(screen.getByText("proj")).toBeInTheDocument();

  const pill = screen.getByRole("button", { name: /API templates off/ });
  fireEvent.click(pill);
  expect(onOpenAiBridge).toHaveBeenCalledTimes(1);

  // The switch lives on the AI Bridge tab; flipping it there shows here at once.
  act(() => saveApiWrites(true));
  expect(screen.getByRole("button", { name: /API templates on/ })).toBeInTheDocument();
});

test("a project with no site address says so in place of a host", async () => {
  mockOverview({ origin: null, templates: [] });
  renderScreen();
  expect(await screen.findByText("no site address yet")).toBeInTheDocument();
});

test("an empty project explains where templates come from", async () => {
  mockOverview({ origin: OVERVIEW.origin, templates: [] });
  const { onOpenAiBridge } = renderScreen();

  expect(
    await screen.findByText(
      "Your assistant builds these from the application's code and proves each one before it appears here. Connect one and turn on API templates on the AI Bridge tab.",
    ),
  ).toBeInTheDocument();
  expect(screen.queryByRole("textbox", { name: "Search templates" })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Open AI Bridge" }));
  expect(onOpenAiBridge).toHaveBeenCalledTimes(1);
});

test("the last run is the newest run - a newer prove is history, not a run", async () => {
  const runs = [
    { at: "2026-09-28 12:00:00", mode: "prove", account: "hr.admin", ok: true, outputs: { cycleId: 302 } },
    {
      at: "2026-09-28 11:00:00",
      mode: "run",
      account: "hr.manager",
      ok: false,
      failed_step: "save rules",
      detail: "Expected success true, got false.",
      outputs: {},
    },
  ];
  mockOverview({ origin: OVERVIEW.origin, templates: [{ template: template(), runs }] });
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  // The dot and time are the run's, which failed - not the newer prove's.
  expect(within(row).getByText("failed")).toBeInTheDocument();
  expect(within(row).queryByText("succeeded")).not.toBeInTheDocument();

  // Every history line says which it was.
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const lines = within(within(row).getByRole("list", { name: "Runs" })).getAllByRole("listitem");
  expect(lines).toHaveLength(2);
  expect(within(lines[0]).getByText("prove")).toBeInTheDocument();
  expect(within(lines[1]).getByText("run")).toBeInTheDocument();
  expect(within(row).queryByText("Not run since it was proven.")).not.toBeInTheDocument();
});

test("a template only ever proven says it has not run since", async () => {
  const runs = [{ at: "2026-09-28 12:00:00", mode: "prove", account: "hr.admin", ok: true, outputs: { cycleId: 302 } }];
  mockOverview({ origin: OVERVIEW.origin, templates: [{ template: template(), runs }] });
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  expect(within(row).getByText("never run")).toBeInTheDocument();

  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const details = within(row).getByTestId("template-details");
  expect(within(details).getByText("Not run since it was proven.")).toBeInTheDocument();
  // The prove itself is still in the history, named as one.
  const lines = within(within(details).getByRole("list", { name: "Runs" })).getAllByRole("listitem");
  expect(lines).toHaveLength(1);
  expect(within(lines[0]).getByText("prove")).toBeInTheDocument();
});

test("a history line written before modes were recorded reads as a run", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const lines = within(within(row).getByRole("list", { name: "Runs" })).getAllByRole("listitem");
  expect(within(lines[0]).getByText("run")).toBeInTheDocument();
  expect(within(lines[1]).getByText("run")).toBeInTheDocument();
});

// ---------------------------------------------------------------------------
// Flows: each module's wizard drawn as a map above its templates (spec §8).

/** The spec's performance cycle flow (§3). */
const FLOW = {
  id: "pms-performance-cycle",
  title: "Performance cycle wizard",
  module: "PMS / Performance Cycle",
  subject: { name: "cycleId", type: "number" },
  sources: ["Pages/PerformanceCycle/Index.cshtml.cs:40"],
  stages: [
    { id: "setup", title: "Cycle setup", creates: true, check: "SELECT 1" },
    { id: "rules", title: "Evaluation rules", requires: ["setup"], check: "SELECT 1" },
    { id: "competencies", title: "Competencies", requires: ["rules"], optional: true, check: "SELECT 1" },
    { id: "participants", title: "Participants", requires: ["rules"], check: "SELECT 1" },
    { id: "publish", title: "Publish", requires: ["participants"], check: "SELECT 1" },
  ],
  saved: { at: "2026-09-29 09:00:00", sample: 273 },
};

const FLOW_OVERVIEW = {
  origin: OVERVIEW.origin,
  templates: [
    {
      template: template({
        id: "pms-save-rules",
        title: "Save the rules",
        effect: "edit",
        stage: { flow: "pms-performance-cycle", id: "rules" },
      }),
      runs: [],
    },
    {
      // Its stage was in an earlier save of the flow, not this one.
      template: template({
        id: "pms-add-reviewer",
        title: "Add a reviewer",
        stage: { flow: "pms-performance-cycle", id: "reviewers" },
      }),
      runs: [],
    },
  ],
  flows: [FLOW],
};

test("the flow map's text equivalent names every stage in order, with what it requires", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  // It sits inside its module, above the templates.
  const module = screen.getByRole("region", { name: "PMS / Performance Cycle" });
  expect(module).toContainElement(flow);

  expect(within(flow).getByText("Tracks cycleId")).toBeInTheDocument();
  expect(within(flow).getByText(/Saved 29 Sep/)).toBeInTheDocument();

  const list = within(flow).getByRole("list", { name: "Stages of Performance cycle wizard" });
  expect(list.tagName).toBe("OL");
  expect(list.className).toContain("sr-only");
  const items = within(list)
    .getAllByRole("listitem")
    .map((li) => li.textContent);
  expect(items).toEqual([
    "Cycle setup. Requires: nothing. Templates: none yet.",
    "Evaluation rules. Requires: Cycle setup. Templates: Save the rules.",
    "Competencies. Requires: Evaluation rules. Optional. Templates: none yet.",
    "Participants. Requires: Evaluation rules. Templates: none yet.",
    "Publish. Requires: Participants. Templates: none yet.",
  ]);

  // The drawing itself is for the eye only; one arrow per requires.
  const svg = within(flow).getByTestId("flow-map").querySelector("svg");
  expect(svg).not.toBeNull();
  expect(svg).toHaveAttribute("aria-hidden", "true");
  expect(svg!.querySelectorAll("path[data-edge]")).toHaveLength(4);
});

test("the map marks the optional stage and the stages no template performs yet", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  expect(within(flow).getAllByText("Optional")).toHaveLength(1);
  const competencies = within(flow).getByRole("group", { name: "Competencies" });
  expect(competencies.className).toContain("border-dashed");
  expect(within(flow).getByRole("group", { name: "Participants" }).className).not.toContain("border-dashed");

  for (const name of ["Competencies", "Participants", "Publish"]) {
    const empty = within(within(flow).getByRole("group", { name })).getByText("No template yet");
    expect(empty.className).toContain("text-faint");
  }
  const rules = within(flow).getByRole("group", { name: "Evaluation rules" });
  expect(within(rules).queryByText("No template yet")).toBeNull();

  // A template on a stage shows its effect badge, as in the list.
  const badge = within(rules).getByText("edit").parentElement!;
  expect(badge.className).toContain("text-warning");
});

test("clicking a template in the map switches to Templates and opens its row", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  // The Flows view shows flows only.
  expect(screen.queryByRole("listitem", { name: "Save the rules" })).toBeNull();

  const scroll = vi.spyOn(Element.prototype, "scrollIntoView");
  fireEvent.click(within(flow).getByRole("button", { name: /^Save the rules/ }));

  expect(screen.getByRole("tab", { name: /^Templates/ })).toHaveAttribute("aria-selected", "true");
  expect(screen.queryByRole("region", { name: "Performance cycle wizard" })).toBeNull();
  const row = screen.getByRole("listitem", { name: "Save the rules" });
  expect(row).toHaveAttribute("id", "api-template-pms-save-rules");
  expect(within(row).getByRole("button", { name: "Hide details of Save the rules" })).toHaveAttribute(
    "aria-expanded",
    "true",
  );
  expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
  expect(scroll.mock.contexts[0]).toBe(row);
  scroll.mockRestore();

  // The row's own toggle still closes it.
  fireEvent.click(within(row).getByRole("button", { name: "Hide details of Save the rules" }));
  expect(within(row).getByRole("button", { name: "Show details of Save the rules" })).toHaveAttribute(
    "aria-expanded",
    "false",
  );
});

test("Templates and Flows are separate views, and the one chosen is remembered", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();

  const templatesTab = await screen.findByRole("tab", { name: "Templates 2" });
  const flowsTab = screen.getByRole("tab", { name: "Flows 1" });
  // Each tab says what its word means; the names above are unchanged.
  expect(flowsTab).toHaveAttribute("title", GLOSSARY.flow);
  expect(screen.getByRole("tab", { name: /^Fixtures/ })).toHaveAttribute("title", GLOSSARY.fixture);
  expect(screen.getByRole("tab", { name: /^Templates/ })).toHaveAttribute("title", GLOSSARY.template);
  // ...and to a screen reader from the start, without adding to the names.
  expect(flowsTab).toHaveAccessibleDescription(GLOSSARY.flow);
  expect(screen.getByRole("tab", { name: /^Fixtures/ })).toHaveAccessibleDescription(GLOSSARY.fixture);
  expect(templatesTab).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("listitem", { name: "Save the rules" })).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Performance cycle wizard" })).toBeNull();

  fireEvent.click(flowsTab);
  expect(flowsTab).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("region", { name: "Performance cycle wizard" })).toBeInTheDocument();
  expect(screen.queryByRole("listitem", { name: "Save the rules" })).toBeNull();
  expect(screen.getByRole("textbox", { name: "Search flows" })).toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-api-templates-view")).toBe("flows");
});

test("a project with templates but no flows says so in the Flows view", async () => {
  mockOverview(OVERVIEW);
  renderScreen();
  await showFlows();
  expect(await screen.findByText(/No flows yet/)).toBeInTheDocument();
});

test("a template row names its stage, and says when that stage is no longer saved", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();

  const rules = await screen.findByRole("listitem", { name: "Save the rules" });
  // The row names the stage; its details name the flow.
  const ok = within(rules).getByText("Stage: Evaluation rules");
  expect(ok.className).not.toContain("text-warning");
  fireEvent.click(within(rules).getByRole("button", { name: "Show details of Save the rules" }));
  expect(within(rules).getByTestId("template-flow")).toHaveTextContent("Evaluation rules, in Performance cycle wizard");

  const orphan = screen.getByRole("listitem", { name: "Add a reviewer" });
  const line = within(orphan).getByText(/^Stage:/);
  expect(line).toHaveTextContent("no longer saved");
  expect(line.className).toContain("text-warning");
});

test("a template on no flow has no stage line", async () => {
  mockOverview(OVERVIEW);
  renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  expect(within(row).queryByText(/^Stage:/)).toBeNull();
});

test("Remove flow asks first, says the templates stay, then removes it and reloads", async () => {
  const calls = mockOverview(FLOW_OVERVIEW, (cmd) => (cmd === "api_templates_remove_flow" ? null : undefined));
  renderScreen(vi.fn(), "Web");
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  fireEvent.click(within(flow).getByRole("button", { name: /^Remove flow/ }));

  const dialog = screen.getByRole("dialog");
  expect(within(dialog).getByRole("heading", { name: "Remove Performance cycle wizard?" })).toBeInTheDocument();
  expect(dialog).toHaveTextContent(
    "2 templates perform its stages; they stay, and are refused until a flow with their stage is saved again.",
  );
  expect(dialog).toHaveTextContent("It is removed for every environment.");

  fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "api_templates_remove_flow")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "api_templates_remove_flow")?.args).toEqual({
    organization: "acme",
    project: "Web",
    id: "pms-performance-cycle",
  });
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  // Removing a flow emits no change event: the tab reads again itself.
  await waitFor(() => expect(calls.filter((c) => c.cmd === "api_templates_overview").length).toBeGreaterThan(1));
});

test("searching a stage title keeps the templates on that stage, and the flow in the Flows view", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();

  await screen.findByRole("listitem", { name: "Save the rules" });
  fireEvent.change(screen.getByRole("textbox", { name: "Search templates" }), { target: { value: "evaluation" } });
  expect(screen.getByRole("listitem", { name: "Save the rules" })).toBeInTheDocument();
  expect(screen.queryByRole("listitem", { name: "Add a reviewer" })).not.toBeInTheDocument();

  await showFlows();
  const search = screen.getByRole("textbox", { name: "Search flows" });
  expect(screen.getByRole("region", { name: "Performance cycle wizard" })).toBeInTheDocument();

  // The flow's own title finds it too.
  fireEvent.change(search, { target: { value: "wizard" } });
  expect(screen.getByRole("region", { name: "Performance cycle wizard" })).toBeInTheDocument();

  // Nothing about the flow matches: it goes.
  fireEvent.change(search, { target: { value: "zzzz" } });
  expect(screen.queryByRole("region", { name: "Performance cycle wizard" })).not.toBeInTheDocument();
  expect(screen.getByText(/No flow matches/)).toBeInTheDocument();
});

test("a module with a flow and no templates still shows its map", async () => {
  mockOverview({ origin: OVERVIEW.origin, templates: [], flows: [FLOW] });
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  expect(within(flow).getAllByText("No template yet")).toHaveLength(5);
  expect(screen.getByRole("region", { name: "PMS / Performance Cycle" })).toContainElement(flow);
});

test("a wide map pans and zooms inside its own box", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  const map = within(flow).getByTestId("flow-map");
  // No scrollbars: the box clips, and the drawing moves inside it.
  expect(map.className).toContain("overflow-hidden");
  expect(map.className).not.toContain("overflow-x-auto");
  // The drawing is sized from the layout, never measured: four columns.
  const canvas = map.firstElementChild as HTMLElement;
  expect(canvas.style.width).toBe(`${4 * 208 + 3 * 56}px`);
  expect(canvas.style.transform).toMatch(/^translate\(.+\) scale\(.+\)$/);
});

test("a flow map sits in a pan and zoom viewport with its three controls", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  const viewport = within(flow).getByRole("group", { name: "Performance cycle wizard map" });
  expect(viewport).toBe(within(flow).getByTestId("flow-map"));
  expect(viewport).toHaveAttribute("tabindex", "0");
  // The stages, their arrows and the pulses all move with the drawing.
  const canvas = viewport.firstElementChild as HTMLElement;
  expect(canvas.querySelector("svg path.flow-pulse")).not.toBeNull();
  expect(within(canvas).getByRole("group", { name: "Cycle setup" })).toBeInTheDocument();

  const zoomIn = within(flow).getByRole("button", { name: "Zoom in" });
  expect(within(flow).getByRole("button", { name: "Zoom out" })).toBeInTheDocument();
  expect(within(flow).getByRole("button", { name: "Reset view" })).toBeInTheDocument();
  const level = within(flow).getByText(/^\d+%$/);
  expect(level).toHaveAttribute("aria-live", "polite");
  expect(level.textContent).toMatch(/^Zoom \d+%$/);
  const before = level.textContent;
  fireEvent.click(zoomIn);
  expect(level.textContent).not.toBe(before);
});

// A stage's tone is a left edge on the stage; the arrows are all muted.

test("each stage carries its tone as a left edge, and every arrow is muted with a pulse", async () => {
  const on = (id: string, title: string, effect: string, stage: string) => ({
    template: template({ id, title, effect, stage: { flow: "pms-performance-cycle", id: stage } }),
    runs: [],
  });
  mockOverview({
    origin: OVERVIEW.origin,
    templates: [
      on("pms-save-rules", "Save the rules", "edit", "rules"),
      on("pms-add-people", "Add participants", "create", "participants"),
      on("pms-drop-cycle", "Drop the cycle", "delete", "publish"),
    ],
    flows: [FLOW],
  });
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  const map = within(flow).getByTestId("flow-map");
  // The colour moved from the arrows onto the stages (the edge colour is a
  // class on the stage, from the one effect its templates share).
  const edgeOf = (name: string) => within(map).getByRole("group", { name });
  expect(edgeOf("Evaluation rules").className).toContain("border-l-warning");
  expect(edgeOf("Participants").className).toContain("border-l-success");
  expect(edgeOf("Publish").className).toContain("border-l-danger");
  expect(edgeOf("Cycle setup").className).toContain("border-l-accent");
  expect(edgeOf("Competencies").className).toContain("border-l-accent");
  expect(edgeOf("Evaluation rules")).toHaveAttribute("data-tone", "edit");

  // Every arrow is the muted token, whatever the stage it leads into does.
  const edges = [...map.querySelectorAll("g.flow-edge")];
  // setup->rules, rules->competencies, rules->participants, participants->publish.
  expect(edges).toHaveLength(4);
  for (const g of edges) {
    expect(g.getAttribute("class")).toContain("text-muted");
    expect(g.getAttribute("class")).not.toMatch(/text-(success|warning|danger|accent)/);
  }
  // Each arrow still carries a pulse that runs its length (pathLength 1, so
  // every arrow at the same pace), a later column starting later.
  const pulses = edges.map((g) => g.querySelector("path.flow-pulse") as SVGElement);
  for (const p of pulses) expect(p).toHaveAttribute("pathLength", "1");
  expect(pulses[0].getAttribute("d")).toBe(edges[0].querySelector("path[data-edge]")!.getAttribute("d"));
  expect(pulses[0]).toHaveStyle({ animationDelay: "0s" });
  expect(pulses[3].style.animationDelay).not.toBe("0s");
});

test("a stage whose templates disagree takes the theme's colour", async () => {
  const { edgeTone } = await import("../../../src/screens/ApiTemplates/FlowMap");
  expect(edgeTone([])).toBe("none");
  expect(edgeTone([{ effect: "create" }, { effect: "create" }])).toBe("create");
  expect(edgeTone([{ effect: "create" }, { effect: "delete" }])).toBe("none");
});

// ---------------------------------------------------------------------------
// Module groups fold, like the test case screens' groups.

test("a module group folds from its header and stays folded", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  await screen.findByText("Remove a goal");
  const fold = screen.getByRole("button", { name: "Collapse group PMS / Goals" });
  expect(fold).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(fold);

  expect(screen.queryByText("Remove a goal")).not.toBeInTheDocument();
  // The group itself stays, so it can be opened again.
  expect(screen.getByRole("region", { name: "PMS / Goals" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Expand group PMS / Goals" })).toHaveAttribute("aria-expanded", "false");
  expect(screen.getByText("Create a draft performance cycle")).toBeInTheDocument();
  expect(localStorage.getItem("tcm-v2-api-templates-collapsed-groups")).toContain("PMS / Goals");

  // The group's title folds it too.
  fireEvent.click(screen.getByRole("heading", { name: /PMS \/ Performance Cycle/ }));
  expect(screen.queryByText("Create a draft performance cycle")).not.toBeInTheDocument();

  // A search opens every group, so a match is never hidden in a fold.
  fireEvent.change(screen.getByRole("textbox", { name: "Search templates" }), { target: { value: "goal" } });
  expect(screen.getByText("Remove a goal")).toBeInTheDocument();
});

test("Collapse all folds every open group, then becomes Expand all", async () => {
  mockOverview(OVERVIEW);
  renderScreen();

  await screen.findByText("Remove a goal");
  fireEvent.click(screen.getByRole("button", { name: /Collapse all \(2\)/ }));
  expect(screen.queryByText("Remove a goal")).not.toBeInTheDocument();
  expect(screen.queryByText("Create a draft performance cycle")).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: /Expand all \(2\)/ }));
  expect(screen.getByText("Remove a goal")).toBeInTheDocument();
  expect(screen.getByText("Create a draft performance cycle")).toBeInTheDocument();
});

// ---------------------------------------------------------------------------
// View flow: the flow on its own page in the browser, as the review page's
// tree view opens the Test map.

test("View flow asks Rust to open the flow's own page, in the app's palette", async () => {
  const calls = mockOverview(FLOW_OVERVIEW, (cmd) => (cmd === "api_templates_open_flow" ? null : undefined));
  renderScreen(vi.fn(), "Web");
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  fireEvent.click(within(flow).getByRole("button", { name: "View flow Performance cycle wizard in the browser" }));

  await waitFor(() => expect(calls.filter((c) => c.cmd === "api_templates_open_flow")).toHaveLength(1));
  const args = calls.find((c) => c.cmd === "api_templates_open_flow")?.args as Record<string, unknown>;
  expect(args).toMatchObject({ organization: "acme", project: "Web", id: "pms-performance-cycle" });
  expect(args.palette).toMatchObject({ light: expect.any(Object), dark: expect.any(Object) });
});

test("a flow page that cannot be opened says why", async () => {
  const { toast } = await import("../../../src/lib/toast");
  mockOverview(FLOW_OVERVIEW, (cmd) => {
    if (cmd === "api_templates_open_flow") throw "the flow pms-performance-cycle is no longer saved";
  });
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  fireEvent.click(within(flow).getByRole("button", { name: /^View flow/ }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("the flow pms-performance-cycle is no longer saved"));
});

test("the details count the parameters and show what an optional one sends when left out", async () => {
  mockOverview({
    ...OVERVIEW,
    templates: [
      {
        template: template({
          params: [
            { name: "cycleId", type: "number", required: true },
            { name: "comments", type: "list", required: false, default: [] },
          ],
        }),
        runs: [],
      },
    ],
  });
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const details = within(row).getByTestId("template-details");
  expect(within(details).getByText("Parameters (2)")).toBeInTheDocument();
  const table = within(details).getByRole("table", { name: "Parameters" });
  const header = within(table).getAllByRole("columnheader").map((h) => h.textContent);
  expect(header).toContain("Default");
  const comments = within(table).getByText("comments").closest("tr")!;
  const cells = within(comments).getAllByRole("cell").map((c) => c.textContent);
  expect(cells.slice(0, 4)).toEqual(["comments", "list", "no", "[]"]);
});

// ------------------------------------------------------- export and import

test("Export and Import sit in the header, and Export is off with nothing to export", async () => {
  mockOverview({ origin: null, templates: [], flows: [] });
  renderScreen();
  await screen.findByText(/Your assistant builds these/);
  expect(screen.getByRole("button", { name: "Export" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Import" })).toBeEnabled();
});

test("Export writes every template and flow to the picked file and says how many", async () => {
  const calls = mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|save") return "C:\\Users\\me\\api-templates-proj.json";
    if (cmd === "api_templates_export") return { templates: 3, flows: 1, skipped: 0 };
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");

  fireEvent.click(screen.getByRole("button", { name: "Export" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Exported 3 templates and 1 flow."));
  const dialog = calls.find((c) => c.cmd === "plugin:dialog|save")?.args as { options: { defaultPath: string } };
  expect(dialog.options.defaultPath).toBe("api-templates-proj.json");
  expect(calls.find((c) => c.cmd === "api_templates_export")?.args).toEqual({
    organization: "acme",
    project: "proj",
    path: "C:\\Users\\me\\api-templates-proj.json",
  });
});

test("an export that left a saved file out says so", async () => {
  mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|save") return "C:\\out.json";
    if (cmd === "api_templates_export") return { templates: 1, flows: 0, skipped: 1 };
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");
  fireEvent.click(screen.getByRole("button", { name: "Export" }));
  await waitFor(() =>
    expect(toast.warning).toHaveBeenCalledWith(
      "Exported 1 template and 0 flows. 1 saved file could not be read and was left out - see Settings, Logs.",
    ),
  );
});

test("cancelling either file dialog does nothing", async () => {
  const calls = mockOverview(OVERVIEW, (cmd) =>
    cmd === "plugin:dialog|save" || cmd === "plugin:dialog|open" ? null : undefined,
  );
  renderScreen();
  await screen.findByText("Create a draft performance cycle");

  fireEvent.click(screen.getByRole("button", { name: "Export" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|save")).toBe(true));
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "plugin:dialog|open")).toBe(true));
  await act(async () => {});

  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(calls.some((c) => c.cmd === "api_templates_export" || c.cmd === "api_templates_import")).toBe(false);
  expect(toast.success).not.toHaveBeenCalled();
  expect(toast.error).not.toHaveBeenCalled();
});

test("Import warns first, then shows what was added, replaced and skipped, and reads the lists again", async () => {
  const calls = mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|open") return "C:\\Downloads\\shared.json";
    if (cmd === "api_templates_import")
      return {
        added: ["Performance cycle wizard (flow)", "Remove a goal"],
        replaced: ["Create a draft performance cycle"],
        unchanged: [],
        skipped: [{ id: "Bad Id", reason: "this template's id is not valid" }],
        notes: [{ id: "goals-remove-goal", title: "Remove a goal", note: "its flow goals is not in the file" }],
      };
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");
  const imports = () => calls.filter((c) => c.cmd === "api_templates_import");

  // The warning comes first, and Cancel leaves everything as it was.
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  let dialog = await screen.findByRole("dialog", { name: "Import shared.json?" });
  expect(dialog).toHaveTextContent(
    "Templates and flows with the same id as ones saved here are replaced, and arrive unconfirmed on every environment - ask the assistant to confirm them before relying on them.",
  );
  expect(dialog).not.toHaveTextContent("Downloads");
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(imports()).toHaveLength(0);

  // Import: once, with the picked file - then the result.
  const overviewsBefore = calls.filter((c) => c.cmd === "api_templates_overview").length;
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  dialog = await screen.findByRole("dialog", { name: "Import shared.json?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Import" }));
  dialog = await screen.findByRole("dialog", { name: "Imported shared.json" });
  expect(imports()).toHaveLength(1);
  expect(imports()[0].args).toEqual({ organization: "acme", project: "proj", path: "C:\\Downloads\\shared.json" });

  const added = within(dialog).getByRole("region", { name: "Added" });
  expect(within(added).getByText("Performance cycle wizard (flow)")).toBeInTheDocument();
  expect(within(added).getByText("Remove a goal")).toBeInTheDocument();
  const replaced = within(dialog).getByRole("region", { name: "Replaced" });
  expect(within(replaced).getByText("Create a draft performance cycle")).toBeInTheDocument();
  const skipped = within(dialog).getByRole("region", { name: "Skipped" });
  expect(skipped).toHaveTextContent("Bad Id: this template's id is not valid");
  const notes = within(dialog).getByRole("region", { name: "Cannot run yet" });
  expect(notes).toHaveTextContent("Remove a goal: its flow goals is not in the file");

  // The tab reads its lists again.
  await waitFor(() =>
    expect(calls.filter((c) => c.cmd === "api_templates_overview").length).toBeGreaterThan(overviewsBefore),
  );
  fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
});

test("an import says how many were already here and kept their confirmations", async () => {
  mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|open") return "C:\\Downloads\\shared.json";
    if (cmd === "api_templates_import")
      return { added: ["Remove a goal"], replaced: [], unchanged: ["Create a draft performance cycle"], skipped: [], notes: [] };
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  let dialog = await screen.findByRole("dialog", { name: "Import shared.json?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Import" }));
  dialog = await screen.findByRole("dialog", { name: "Imported shared.json" });
  expect(dialog).toHaveTextContent("1 unchanged: already here, confirmations kept");
});

test("the import warning says new or changed items arrive unconfirmed on every environment", async () => {
  mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|open") return "C:\\Downloads\\shared.json";
    if (cmd === "api_templates_import")
      return { added: ["Remove a goal"], replaced: [], unchanged: [], skipped: [], notes: [] };
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  let dialog = await screen.findByRole("dialog", { name: "Import shared.json?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Import" }));
  dialog = await screen.findByRole("dialog", { name: "Imported shared.json" });
  expect(dialog).toHaveTextContent(
    "Anything new or changed arrives unconfirmed on every environment - ask the assistant to confirm it before relying on it.",
  );
});

test("removing a template says it was removed, and nothing about setups", async () => {
  mockOverview(OVERVIEW, (cmd) => (cmd === "api_templates_remove" ? null : undefined));
  renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Remove Create a draft performance cycle" }));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Removed Create a draft performance cycle."));
  expect(toast.warning).not.toHaveBeenCalled();
});

test("an import that replaced a template lists it, and nothing about approving setups", async () => {
  mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|open") return "C:\\Downloads\\shared.json";
    if (cmd === "api_templates_import")
      return { added: [], replaced: ["Create a draft performance cycle"], unchanged: [], skipped: [], notes: [] };
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  fireEvent.click(within(await screen.findByRole("dialog", { name: "Import shared.json?" })).getByRole("button", { name: "Import" }));
  const dialog = await screen.findByRole("dialog", { name: "Imported shared.json" });
  expect(within(dialog).getByRole("region", { name: "Replaced" })).toHaveTextContent("Create a draft performance cycle");
  expect(dialog.textContent ?? "").not.toMatch(/approv/i);
});

test("an import the file refuses says why and closes", async () => {
  mockOverview(OVERVIEW, (cmd) => {
    if (cmd === "plugin:dialog|open") return "C:\\Downloads\\other.json";
    if (cmd === "api_templates_import") throw "that file is not an API templates export";
    return undefined;
  });
  renderScreen();
  await screen.findByText("Create a draft performance cycle");
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  const dialog = await screen.findByRole("dialog", { name: "Import other.json?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Import" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("that file is not an API templates export"));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
});

const UNCONFIRMED = { state: "unconfirmed" };
const FAILED = { state: "failed", failure: { at: "2026-11-06 10:00:00", step: "2", detail: "HTTP 500" } };

test("an unconfirmed template is marked Unconfirmed here and a confirmed one shows no mark", async () => {
  const oldRuns = [{ at: "2026-09-28 11:30:00", mode: "run", account: "hr.admin", ok: true, outputs: {} }];
  mockOverview({
    origin: OVERVIEW.origin,
    templates: [
      { template: template(), runs: oldRuns, here: UNCONFIRMED },
      { template: template({ id: "goals-remove-goal", title: "Remove a goal", proven: null }), runs: [], here: UNCONFIRMED },
      OVERVIEW.templates[1],
    ],
  });
  renderScreen();

  const unconfirmed = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  const pill = within(unconfirmed).getByText("Unconfirmed here").parentElement!;
  expect(pill).toHaveAttribute("title", expect.stringContaining("Ask the assistant to try it here"));
  expect(within(unconfirmed).queryByText("Unproven")).not.toBeInTheDocument();

  const confirmed = screen.getByRole("listitem", { name: "Publish a performance cycle" });
  expect(within(confirmed).queryByText("Unconfirmed here")).not.toBeInTheDocument();
  expect(within(confirmed).queryByText("Failed here")).not.toBeInTheDocument();
});

test("the details say Not confirmed here and never claim this version's runs", async () => {
  const oldRuns = [{ at: "2026-09-28 11:30:00", mode: "run", account: "hr.admin", ok: true, outputs: {} }];
  mockOverview({
    origin: OVERVIEW.origin,
    templates: [
      { template: template(), runs: oldRuns, here: UNCONFIRMED },
      { template: template({ id: "goals-remove-goal", title: "Remove a goal" }), runs: [], here: CONFIRMED },
    ],
  });
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const details = within(row).getByTestId("template-details");
  expect(within(details).getByRole("heading", { name: "Not confirmed here" })).toBeInTheDocument();
  expect(within(details).getByTestId("template-here")).toHaveTextContent("Not confirmed on this environment yet.");
  expect(details).toHaveTextContent("These runs may be from an earlier version.");
  // The proof of the version stays as it was.
  expect(within(details).getByTestId("template-proof")).toHaveTextContent("hr.admin");

  const other = screen.getByRole("listitem", { name: "Remove a goal" });
  fireEvent.click(within(other).getByRole("button", { name: "Show details of Remove a goal" }));
  expect(within(other).queryByRole("heading", { name: "Not confirmed here" })).not.toBeInTheDocument();
});

test("a template that failed here says where it failed in its mark's title", async () => {
  mockOverview({ origin: OVERVIEW.origin, templates: [{ template: template(), runs: [], here: FAILED }] });
  renderScreen();

  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  expect(within(row).getByText("Failed here").parentElement!).toHaveAttribute(
    "title",
    "Failed on this environment at 2: HTTP 500. Ask the assistant to make it work here.",
  );
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  expect(within(row).getByTestId("template-here")).toHaveTextContent("at 2: HTTP 500");
  expect(within(row).queryByText("These runs may be from an earlier version.")).not.toBeInTheDocument();
});

test("a flow shows Unconfirmed here until every template on it is confirmed", async () => {
  const [rules, reviewer] = FLOW_OVERVIEW.templates;
  mockOverview({
    ...FLOW_OVERVIEW,
    templates: [{ ...rules, here: UNCONFIRMED }, reviewer],
    flow_here: { [FLOW_OVERVIEW.flows[0].id]: UNCONFIRMED },
  });
  renderScreen();
  await showFlows();

  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  // The flow carries the worded badge; a stage row only a compact mark.
  expect(within(flow).getAllByText("Unconfirmed here")).toHaveLength(1);
  const stage = within(flow).getByRole("group", { name: "Evaluation rules" });
  expect(within(stage).queryByText("Unconfirmed here")).not.toBeInTheDocument();
  expect(within(stage).getByRole("img", { name: "Unconfirmed here" })).toHaveAttribute("title", expect.stringContaining("Not confirmed"));
  const list = within(flow).getByRole("list", { name: "Stages of Performance cycle wizard" });
  expect(list).toHaveTextContent("Evaluation rules. Requires: Cycle setup. Templates: Save the rules (unconfirmed here).");
});

test("a confirmed flow shows no mark", async () => {
  mockOverview(FLOW_OVERVIEW);
  renderScreen();
  await showFlows();
  const flow = await screen.findByRole("region", { name: "Performance cycle wizard" });
  expect(within(flow).queryByText("Unconfirmed here")).not.toBeInTheDocument();
  expect(within(flow).queryByText("Failed here")).not.toBeInTheDocument();
});

test("a delete template saved before Clean up names no kind, and its row says so without looking broken", async () => {
  mockOverview({
    origin: null,
    templates: [
      { template: template({ id: "old-delete", title: "Remove a goal", effect: "delete" }), runs: [] },
      { template: template({ id: "new-delete", title: "Remove a cycle", effect: "delete", deletes_kind: "cycle" }), runs: [] },
      { template: template({ id: "a-create", title: "Create a goal", effect: "create" }), runs: [] },
    ],
  });
  renderScreen();
  const old = await screen.findByRole("listitem", { name: "Remove a goal" });
  const note = within(old).getByText("needs a kind").parentElement!;
  expect(note).toHaveAttribute("title", expect.stringContaining("names the kind of thing it deletes"));
  // Still an ordinary row: its effect badge and its Remove button are there.
  expect(within(old).getByText("delete")).toBeInTheDocument();
  expect(within(old).getByRole("button", { name: "Remove Remove a goal" })).toBeEnabled();
  expect(within(screen.getByRole("listitem", { name: "Remove a cycle" })).queryByText("needs a kind")).toBeNull();
  expect(within(screen.getByRole("listitem", { name: "Create a goal" })).queryByText("needs a kind")).toBeNull();
});

// The title bar names the environment; the screen no longer repeats it.
test("the templates screen carries no environment pill of its own", async () => {
  mockOverview(OVERVIEW, (cmd) =>
    cmd === "env_list"
      ? {
          active: "env-00000002",
          playwright_export: "env-00000002",
          environments: [
            { id: "env-00000002", name: "Staging", start_url: "", allowed_origins: [], db_id: "db", test_environment: false, has_default_password: false },
          ],
        }
      : undefined,
  );
  renderScreen();
  expect(await screen.findByText("Project")).toBeInTheDocument();
  expect(screen.queryByRole("note", { name: "Environment" })).toBeNull();
  expect(screen.queryByText(/Templates for/)).toBeNull();
});

test("a postback step shows its page, button, fields and HTML checks", async () => {
  const postback = {
    name: "save evaluation",
    postback: { page: "/Perf/CompanyEvaluation.aspx", button: "CmdSave" },
    form: { txtEvalName: "{{evalName}}", dtStartDate: "{{start}}", chkGoal$0: "on" },
    expect: {
      status: 200,
      html: { shows: ["Saved"], hides: ["#ValidationSummary1"], rows: { table: "#grdGoals", has: "Quality" } },
    },
    capture: { evalId: "html:#hdnEvalId@value" },
  };
  const withPostback = {
    ...OVERVIEW,
    templates: OVERVIEW.templates.map((s, i) =>
      i === 0 ? { ...s, template: { ...s.template, steps: [postback] } } : s,
    ),
  };
  mockOverview(withPostback);
  renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const step = within(within(row).getByTestId("template-details")).getByRole("list", { name: "Steps" }).querySelector("li")!;
  const text = step.textContent ?? "";
  expect(text).toContain("Postback to /Perf/CompanyEvaluation.aspx - CmdSave");
  expect(text).toContain("txtEvalName, dtStartDate, chkGoal$0");
  expect(text).toContain("status 200");
  expect(text).toContain("shows Saved");
  expect(text).toContain("hides #ValidationSummary1");
  expect(text).toContain("row of #grdGoals has Quality");
  expect(text).toContain("evalId ← html:#hdnEvalId@value");
  expect(text).not.toContain("undefined");
  expect(text).not.toContain("null");
});

test("a postback step shows its argument and says when it loads the page fresh", async () => {
  const postback = {
    name: "delete the row",
    postback: { page: "/Perf/CompanyEvaluation.aspx", button: "gvItems", argument: "Edit$2", fresh: true },
  };
  const withPostback = {
    ...OVERVIEW,
    templates: OVERVIEW.templates.map((s, i) =>
      i === 0 ? { ...s, template: { ...s.template, steps: [postback] } } : s,
    ),
  };
  mockOverview(withPostback);
  renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Show details of Create a draft performance cycle" }));
  const step = within(within(row).getByTestId("template-details")).getByRole("list", { name: "Steps" }).querySelector("li")!;
  const text = step.textContent ?? "";
  expect(text).toContain("Postback to /Perf/CompanyEvaluation.aspx - gvItems (Edit$2)");
  expect(text).toContain("loads fresh");
});

// Removing also takes the active environment's run history: the question was
// asked about the environment it was opened in.
test("a switch of environment takes back the Remove template question", async () => {
  setActiveEnvId("env-a");
  const calls = mockOverview(OVERVIEW);
  renderScreen();
  const row = await screen.findByRole("listitem", { name: "Create a draft performance cycle" });
  fireEvent.click(within(row).getByRole("button", { name: "Remove Create a draft performance cycle" }));
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  act(() => setActiveEnvId("env-b"));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(calls.filter((c) => c.cmd === "api_templates_remove")).toHaveLength(0);
  localStorage.removeItem("tcm-v2-active-env");
});
