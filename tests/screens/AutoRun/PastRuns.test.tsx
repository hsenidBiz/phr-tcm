// A run reviewed under a different PBI must never be offered for review
// from a screen currently showing another PBI - the review dialog would
// send it with the wrong title and no per-step marks (every `step_ids`
// would be `[]`), silently.

import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { useState } from "react";
import { afterEach, expect, test, vi } from "vitest";
import { toast } from "../../../src/lib/toast";
import PastRuns from "../../../src/screens/AutoRun/PastRuns";
import type { ResultFilter } from "../../../src/screens/AutoRun/verdicts";

/** The screen holds the filter; this stands in for it. */
function WithFilter({
  pbiId,
  suite,
  onReview,
  onReplay,
  replayBlocked,
}: {
  pbiId: number | null;
  suite?: { plan_id: number; suite_id: number; title: string } | null;
  onReview: (id: string) => void;
  onReplay: (caseId: number, title: string, step: number) => void;
  replayBlocked?: string;
}) {
  const [filter, setFilter] = useState<ResultFilter>("All");
  return (
    <PastRuns
      org="Acme"
      project="Web"
      pbiId={pbiId}
      suite={suite}
      onReview={onReview}
      onReplay={onReplay}
      replayBlocked={replayBlocked}
      filter={filter}
      onFilterChange={setFilter}
    />
  );
}

// The report opens in the browser; no dialog is ever involved.
const saveDialog = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: saveDialog }));
vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));

afterEach(() => {
  clearMocks();
  vi.clearAllMocks();
});

function runOf(overrides: Partial<Record<string, unknown>> = {}) {
  return {
    id: "run-1",
    pbi_id: 7,
    started_at: "1786000200000",
    mode: "unattended",
    published: null,
    cases: [{ case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed" }],
    ...overrides,
  };
}

function renderPastRuns(
  runs: unknown[],
  pbiId: number | null,
  onCommand?: (cmd: string, args: unknown) => unknown,
  replayBlocked?: string,
  suite: { plan_id: number; suite_id: number; title: string } | null = null,
) {
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_list_runs") return runs;
    return onCommand?.(cmd, args) ?? null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onReview = vi.fn();
  const onReplay = vi.fn();
  render(
    <QueryClientProvider client={qc}>
      <WithFilter pbiId={pbiId} suite={suite} onReview={onReview} onReplay={onReplay} replayBlocked={replayBlocked} />
    </QueryClientProvider>,
  );
  return { onReview, onReplay };
}

test("a run for another PBI shows which PBI it belongs to and offers no Review button", async () => {
  renderPastRuns([runOf({ pbi_id: 7 })], 42);

  expect(await screen.findByText("for PBI #7")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /review/i })).not.toBeInTheDocument();
});

test("a run for the currently selected PBI still offers Review as before", async () => {
  const { onReview } = renderPastRuns([runOf({ pbi_id: 42 })], 42);

  expect(await screen.findByRole("button", { name: "Review" })).toBeInTheDocument();
  expect(screen.queryByText(/for PBI #/)).not.toBeInTheDocument();
  screen.getByRole("button", { name: "Review" }).click();
  expect(onReview).toHaveBeenCalledWith("run-1");
});

test("a supervised run of another PBI keeps its rows exactly as today", async () => {
  renderPastRuns([runOf({ pbi_id: 7, mode: "" })], 42);

  // Supervised runs never offer Review regardless of PBI, and the
  // "for PBI #N" note is only ever shown for the unattended case this
  // finding is about.
  expect(await screen.findByText("Valid login")).toBeInTheDocument();
  expect(screen.queryByText(/for PBI #/)).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /review/i })).not.toBeInTheDocument();
});

test("a run names the environment it was made in, when it has one", async () => {
  renderPastRuns([runOf({ environment: "QA" }), runOf({ id: "run-2", started_at: "1786000100000" })], 42);

  // Badge text sits in its centring span; the badge is its parent.
  const badge = (await screen.findByText("QA")).parentElement!;
  expect(badge).toHaveAttribute("title", "The environment this run was made in");
  // The older run, saved before environments existed, shows nothing extra.
  expect(screen.getAllByText("unattended")).toHaveLength(2);
  expect(screen.getAllByText("QA")).toHaveLength(1);
});

// Each run card counts its cases by result; the filter row shows only the
// runs with at least one case in a bucket, and inside them only those cases.
const MIXED = runOf({
  id: "run-mixed",
  cases: [
    { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed" },
    // Confirmed Failed over a Passed proposal: counts as Failed.
    { case_id: 202, title: "Locked account", verdict: "Failed", note: "", proposed: "Passed" },
    { case_id: 203, title: "Password reset", verdict: "", note: "", proposed: "" },
  ],
});
const ALL_PASSED = runOf({
  id: "run-green",
  started_at: "1786000100000",
  cases: [{ case_id: 301, title: "Logout", verdict: "Passed", note: "" }],
});

test("a run card shows its counts by result, coloured", async () => {
  renderPastRuns([MIXED], 42);

  const results = await screen.findByRole("group", { name: "Results" });
  expect(within(results).getByText("1 passed")).toHaveClass("text-success");
  expect(within(results).getByText("1 failed")).toHaveClass("text-danger");
  expect(within(results).getByText("1 not run")).toHaveClass("text-faint");
  // A bucket with nothing in it is left out.
  expect(within(results).queryByText(/blocked/)).not.toBeInTheDocument();
});

test("the filter shows only runs with a case in that bucket, and only those cases", async () => {
  renderPastRuns([MIXED, ALL_PASSED], 42);
  const row = await screen.findByRole("group", { name: "Filter by result" });

  // Counted in runs: both have a Passed case, only one a Failed one.
  expect(within(row).getByRole("button", { name: "All (2)" })).toHaveAttribute("aria-pressed", "true");
  expect(within(row).getByRole("button", { name: "Passed (2)" })).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Failed (1)" })).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Blocked (0)" })).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Not run (1)" })).toBeInTheDocument();

  fireEvent.click(within(row).getByRole("button", { name: "Failed (1)" }));
  expect(screen.getByText("Locked account")).toBeInTheDocument();
  expect(screen.queryByText("Valid login")).not.toBeInTheDocument();
  expect(screen.queryByText("Logout")).not.toBeInTheDocument();
  // The card still counts its whole run.
  expect(screen.getByText("1 passed")).toBeInTheDocument();

  fireEvent.click(within(row).getByRole("button", { name: "Blocked (0)" }));
  expect(screen.getByText("No run on this machine has a case with that result.")).toBeInTheDocument();

  fireEvent.click(within(row).getByRole("button", { name: "All (2)" }));
  expect(screen.getByText("Logout")).toBeInTheDocument();
  expect(screen.getByText("Valid login")).toBeInTheDocument();
});

// Report: one run opened as a page in the browser, written and opened by Rust.
test("Report opens the run's report in the browser and says so", async () => {
  const calls: unknown[] = [];
  renderPastRuns([runOf({ pbi_id: 42 })], 42, (cmd, args) => {
    if (cmd === "auto_run_open_report") {
      calls.push(args);
      return null;
    }
    return null;
  });

  fireEvent.click(await screen.findByRole("button", { name: /open a report of the run/i }));

  await waitFor(() => expect(calls).toHaveLength(1));
  expect(calls[0]).toEqual({
    organization: "Acme",
    project: "Web",
    runId: "run-1",
    ranAt: new Date(1786000200000).toLocaleString(),
    // The page arrives in the app's own colours, both schemes.
    palette: expect.objectContaining({ light: expect.any(Object), dark: expect.any(Object) }),
  });
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Report opened in your browser"));
  // Nothing is saved anywhere the person has to pick.
  expect(saveDialog).not.toHaveBeenCalled();
  expect(toast.error).not.toHaveBeenCalled();
});

test("a report that cannot be opened shows the error toast", async () => {
  renderPastRuns([runOf({ pbi_id: 42 })], 42, (cmd) => {
    if (cmd === "auto_run_open_report") {
      throw "the report could not be opened in your browser - see Settings, Logs";
    }
    return null;
  });

  fireEvent.click(await screen.findByRole("button", { name: /open a report of the run/i }));

  await waitFor(() =>
    expect(toast.error).toHaveBeenCalledWith(
      "Could not open the report: the report could not be opened in your browser - see Settings, Logs",
    ),
  );
  expect(toast.success).not.toHaveBeenCalled();
  expect(saveDialog).not.toHaveBeenCalled();
});

test("Past runs' filter buttons say they count runs, not cases", async () => {
  renderPastRuns([MIXED, ALL_PASSED], 42);
  const row = await screen.findByRole("group", { name: "Filter by result" });
  expect(within(row).getByRole("button", { name: "Failed (1)" })).toHaveAttribute("title", "Runs with a failed case");
  expect(within(row).getByRole("button", { name: "Not run (1)" })).toHaveAttribute(
    "title",
    "Runs with a case that was not run",
  );
  expect(within(row).getByRole("button", { name: "All (2)" })).toHaveAttribute("title", "Every run on this machine");
});

test("a case run a second time after a transient failure is labelled Retried", async () => {
  const first = "step 1: GET /hr/api/cycles answered 503, expected 200";
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", retried: first },
          { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Passed" },
        ],
      }),
    ],
    7,
  );

  const retried = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const label = within(retried).getByText("Retried").parentElement!;
  expect(label).toHaveAttribute("title", `Run a second time after a transient failure: ${first}`);
  expect(label).toHaveClass("text-warning");
  const plain = screen.getByRole("listitem", { name: "Run of Locked account" });
  expect(within(plain).queryByText("Retried")).not.toBeInTheDocument();
});

test("a case whose script flagged page errors carries the count", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", page_errors_seen: 3 },
          { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Passed" },
        ],
      }),
    ],
    7,
  );

  const flagged = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const label = within(flagged).getByText("page errors seen: 3").parentElement!;
  expect(label).toHaveClass("text-warning");
  expect(label).toHaveAttribute("title", expect.stringContaining("5xx"));
  const plain = screen.getByRole("listitem", { name: "Run of Locked account" });
  expect(within(plain).queryByText(/page errors seen/)).not.toBeInTheDocument();
});

test("a case whose preconditions were not checked is labelled Not checked, with the sentence", async () => {
  const notice = "preconditions were not checked: the Database Access module is off in Settings";
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", notice },
          { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Passed" },
        ],
      }),
    ],
    7,
  );

  const unchecked = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const label = within(unchecked).getByText("Not checked").parentElement!;
  expect(label).toHaveAttribute("title", notice);
  expect(label).toHaveClass("text-warning");
  const plain = screen.getByRole("listitem", { name: "Run of Locked account" });
  expect(within(plain).queryByText("Not checked")).not.toBeInTheDocument();
});

test("a case with data built before it is labelled Built data, with the names", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", built: ["Rating scale"] },
          { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Passed", built: [] },
        ],
      }),
    ],
    7,
  );

  const built = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const label = within(built).getByText("Built data").parentElement!;
  expect(label).toHaveAttribute("title", "Built before the run: Rating scale");
  const plain = screen.getByRole("listitem", { name: "Run of Locked account" });
  expect(within(plain).queryByText("Built data")).not.toBeInTheDocument();
});

test("a case with downloads lists each with its size and opens it by name", async () => {
  const opened: unknown[] = [];
  renderPastRuns(
    [
      runOf({
        pbi_id: 42,
        cases: [
          {
            case_id: 201,
            title: "Valid login",
            verdict: "",
            note: "",
            proposed: "Passed",
            steps: [
              { step_number: 1, outcomes: [], downloads: ["Template.xlsx"] },
              { step_number: 2, outcomes: [], downloads: ["errors.csv"] },
            ],
          },
          { case_id: 202, title: "No files", verdict: "", note: "", proposed: "Passed", steps: [] },
        ],
      }),
    ],
    42,
    (cmd, args) => {
      if (cmd === "auto_run_download_sizes") return [{ name: "Template.xlsx", size: 5427 }];
      if (cmd === "auto_run_open_download") {
        opened.push(args);
        return null;
      }
      return undefined;
    },
  );

  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const list = within(row).getByRole("list", { name: "Downloads" });
  expect(within(list).getByText("Template.xlsx")).toBeInTheDocument();
  expect(await within(list).findByText("5.3 KB")).toBeInTheDocument();
  // Gone from the folder: said so, and it cannot be opened.
  expect(within(list).getByText("no longer on this machine")).toBeInTheDocument();
  expect(within(list).getByRole("button", { name: "Open errors.csv" })).toBeDisabled();

  fireEvent.click(within(list).getByRole("button", { name: "Open Template.xlsx" }));
  await waitFor(() => expect(opened).toEqual([{ runId: "run-1", name: "Template.xlsx" }]));

  const other = screen.getByRole("listitem", { name: "Run of No files" });
  expect(within(other).queryByRole("list", { name: "Downloads" })).not.toBeInTheDocument();
});

test("a download Rust refuses to open says why", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          {
            case_id: 201,
            title: "Valid login",
            verdict: "",
            note: "",
            proposed: "Passed",
            steps: [{ step_number: 1, outcomes: [], downloads: ["a.csv"] }],
          },
        ],
      }),
    ],
    7,
    (cmd) => {
      if (cmd === "auto_run_download_sizes") return [{ name: "a.csv", size: 12 }];
      if (cmd === "auto_run_open_download") throw "that file is not one of this run's downloads";
      return undefined;
    },
  );

  fireEvent.click(await screen.findByRole("button", { name: "Open a.csv" }));
  await waitFor(() =>
    expect(toast.error).toHaveBeenCalledWith("Could not open a.csv: that file is not one of this run's downloads"),
  );
});

/** A failed case whose step 2 failed after step 1 passed, and a passed one. */
const FAILED_AT_2 = runOf({
  pbi_id: 42,
  cases: [
    {
      case_id: 201,
      title: "Valid login",
      verdict: "",
      note: "",
      proposed: "Failed",
      steps: [
        { step_number: 0, outcomes: [{ ok: true, detail: "signed in as tester1" }] },
        { step_number: 1, outcomes: [{ ok: true, detail: "clicked Login" }] },
        { step_number: 2, outcomes: [{ ok: false, detail: 'button "Save" not found' }] },
        { step_number: 3, outcomes: [{ ok: false, detail: "not run: an earlier step of this case failed" }] },
      ],
    },
    {
      case_id: 202,
      title: "Locked account",
      verdict: "Passed",
      note: "",
      proposed: "Passed",
      steps: [{ step_number: 1, outcomes: [{ ok: true, detail: "page contains Locked out" }] }],
    },
    {
      case_id: 203,
      title: "Blocked before it began",
      verdict: "",
      note: "",
      proposed: "Blocked",
      reason: "precondition not met",
      steps: [],
    },
  ],
});

test("a case with a failed step offers Replay to that step; one without a known failing step does not", async () => {
  const { onReplay } = renderPastRuns([FAILED_AT_2], 42);

  const failed = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const replay = within(failed).getByRole("button", { name: "Replay to step 2 for case 201" });
  expect(replay).toHaveTextContent("Replay to step 2");

  expect(
    within(screen.getByRole("listitem", { name: "Run of Locked account" })).queryByRole("button", { name: /Replay/ }),
  ).not.toBeInTheDocument();
  expect(
    within(screen.getByRole("listitem", { name: "Run of Blocked before it began" })).queryByRole("button", {
      name: /Replay/,
    }),
  ).not.toBeInTheDocument();

  fireEvent.click(replay);
  expect(onReplay).toHaveBeenCalledWith(201, "Valid login", 2);
});

test("a run for another PBI offers no Replay", async () => {
  renderPastRuns([{ ...FAILED_AT_2, pbi_id: 7 }], 42);

  expect(await screen.findByText("for PBI #7")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Replay/ })).not.toBeInTheDocument();
});

test("a case the person called Passed offers no Replay, whatever its steps say", async () => {
  renderPastRuns(
    [
      {
        ...FAILED_AT_2,
        cases: [{ ...FAILED_AT_2.cases[0], verdict: "Passed" }],
      },
    ],
    42,
  );

  await screen.findByRole("listitem", { name: "Run of Valid login" });
  expect(screen.queryByRole("button", { name: /Replay/ })).not.toBeInTheDocument();
});

test("a run that stopped at a reset point shows the reset line between its cases", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Publish the cycle", verdict: "", note: "", proposed: "Passed" },
          { case_id: 202, title: "Edit a draft cycle", verdict: "", note: "", proposed: "", reason: "not run: the run stopped at a reset point" },
        ],
        resets: [{ before_case_id: 202, names: ["cycle published", "rota"], waited_ms: 5, outcome: "stopped" }],
      }),
    ],
    7,
  );
  // The recorded lines are folded into one tag; pressing it shows them, in the report's words.
  const tag = await screen.findByRole("button", { name: "2 setup tasks done before this batch" });
  expect(screen.queryByText('Reset: revert "cycle published" - stopped')).not.toBeInTheDocument();
  fireEvent.click(tag);
  const line = await screen.findByText('Reset: revert "cycle published" - stopped');
  expect(screen.getByText('Reset: revert "rota" - stopped')).toBeInTheDocument();
  const items = Array.from(line.closest("ul")!.children);
  const at = items.indexOf(line);
  expect(items.indexOf(screen.getByRole("listitem", { name: "Run of Publish the cycle" }))).toBeLessThan(at);
  expect(items.indexOf(screen.getByRole("listitem", { name: "Run of Edit a draft cycle" }))).toBe(at + 2);
});

test("a batch's setup lines fold into one warning tag that counts them and opens on press", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Publish the cycle", verdict: "", note: "", proposed: "Passed" },
          { case_id: 202, title: "Edit a draft cycle", verdict: "", note: "", proposed: "Passed" },
        ],
        resets: [
          { before_case_id: 201, batch: 1, set: [["Approval workflow", "ON"]], outcome: "continued" },
          { before_case_id: 202, batch: 2, set: [["Approval workflow", "OFF"], ["Rating scale", "5"]], outcome: "continued" },
        ],
      }),
    ],
    7,
  );
  // One setting is "1 setup task"; two are "2 setup tasks".
  const one = await screen.findByRole("button", { name: "1 setup task done before this batch" });
  const two = screen.getByRole("button", { name: "2 setup tasks done before this batch" });
  expect(one).toHaveAttribute("aria-expanded", "false");
  expect(one).toHaveClass("text-warning");
  expect(screen.queryByText(/Before Batch 1/)).not.toBeInTheDocument();
  fireEvent.click(one);
  expect(one).toHaveAttribute("aria-expanded", "true");
  // The line's words are the report's, unchanged.
  expect(screen.getByText("Before Batch 1: make sure Approval workflow is ON - continued")).toBeInTheDocument();
  expect(screen.queryByText("Set Approval workflow to OFF - continued")).not.toBeInTheDocument();
  fireEvent.click(two);
  expect(screen.getByText("Set Approval workflow to OFF - continued")).toBeInTheDocument();
  expect(screen.getByText("Set Rating scale to 5 - continued")).toBeInTheDocument();
  fireEvent.click(one);
  expect(screen.queryByText(/Before Batch 1/)).not.toBeInTheDocument();
});

test("a case row is one line: the full title is on hover, and the id and result stay", async () => {
  renderPastRuns(
    [runOf({ cases: [{ case_id: 201, title: "A very long title ".repeat(8), verdict: "Failed", note: "", proposed: "" }] })],
    7,
  );
  const row = await screen.findByRole("listitem", { name: /^Run of A very long title/ });
  const title = within(row).getByText(/^A very long title/);
  expect(title).toHaveClass("truncate");
  expect(title).toHaveAttribute("title", "A very long title ".repeat(8));
  expect(within(row).getByText("#201")).toBeInTheDocument();
  expect(within(row).getByText("Failed")).toBeInTheDocument();
});

test("a run with no reset points shows no reset line", async () => {
  renderPastRuns([runOf()], 7);
  await screen.findByText("Valid login");
  expect(screen.queryByText(/Reset: revert/)).not.toBeInTheDocument();
});

test("while discovery holds the browser, Replay to step is off and says why", async () => {
  const { onReplay } = renderPastRuns([FAILED_AT_2], 42, undefined, "Discovery is using the Auto Test browser");

  const failed = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const replay = within(failed).getByRole("button", { name: "Replay to step 2 for case 201" });
  expect(replay).toBeDisabled();
  expect(replay).toHaveAttribute("title", "Discovery is using the Auto Test browser");
  fireEvent.click(replay);
  expect(onReplay).not.toHaveBeenCalled();
});

test("a run that paused for the network says so on its row", async () => {
  renderPastRuns(
    [
      runOf({ id: "a", network_pauses: [{ before_case_id: 201, waited_ms: 5000, outcome: "resumed" }] }),
      runOf({
        id: "b",
        network_pauses: [
          { before_case_id: 201, waited_ms: 5000, outcome: "resumed" },
          { before_case_id: 202, waited_ms: 9000, outcome: "resumed" },
        ],
      }),
      runOf({ id: "c" }),
    ],
    7,
  );
  expect(await screen.findByText("1 network pause")).toBeInTheDocument();
  expect(screen.getByText("2 network pauses")).toBeInTheDocument();
  expect(screen.getAllByText(/network pause/)).toHaveLength(2);
});

// Flaky: a failed case whose script the person marked Flaky is counted apart, so the run does not read as failed.

const FLAKY_RUN = runOf({
  cases: [
    { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Failed" },
    { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Failed" },
    { case_id: 203, title: "Password reset", verdict: "", note: "", proposed: "Passed" },
  ],
});

test("a failure of a flaky-marked case is counted as flaky, not failed", async () => {
  renderPastRuns([FLAKY_RUN], 7, (cmd) => (cmd === "auto_run_flaky_marks" ? [201] : null));

  const results = await screen.findByRole("group", { name: "Results" });
  await waitFor(() => expect(results).toHaveTextContent("1 flaky"));
  expect(results).toHaveTextContent("1 failed");
  expect(results).toHaveTextContent("1 passed");
  // The case itself is still listed, with a Flaky tag next to its verdict.
  const row = screen.getByRole("listitem", { name: "Run of Valid login" });
  expect(within(row).getByText("Flaky")).toBeInTheDocument();
  expect(within(screen.getByRole("listitem", { name: "Run of Locked account" })).queryByText("Flaky")).toBeNull();
});

test("a run whose only failure is flaky does not count under the Failed filter", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Failed" },
          { case_id: 203, title: "Password reset", verdict: "", note: "", proposed: "Passed" },
        ],
      }),
    ],
    7,
    (cmd) => (cmd === "auto_run_flaky_marks" ? [201] : null),
  );

  const failedPill = await screen.findByRole("button", { name: /^Failed \(/ });
  await waitFor(() => expect(failedPill).toHaveAccessibleName("Failed (0)"));
  expect(screen.getByRole("group", { name: "Results" })).toHaveTextContent("1 flaky");
  expect(screen.getByRole("group", { name: "Results" })).not.toHaveTextContent("failed");
});

test("Past runs' Flaky filter shows the runs and cases with a flaky failure", async () => {
  renderPastRuns([FLAKY_RUN], 7, (cmd) => (cmd === "auto_run_flaky_marks" ? [201] : null));

  const flakyPill = await screen.findByRole("button", { name: "Flaky (1)" });
  fireEvent.click(flakyPill);
  expect(flakyPill).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText("Valid login")).toBeInTheDocument();
  expect(screen.queryByText("Locked account")).toBeNull();
});

test("a bug filed for a case shows on its row in Past runs", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "Failed", note: "", proposed: "", bugs: [{ id: 777, org: "acme", project: "Web" }] },
          { case_id: 203, title: "Password reset", verdict: "Passed", note: "", proposed: "" },
        ],
      }),
    ],
    7,
  );
  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  expect(within(row).getByRole("button", { name: "Bug #777" })).toBeInTheDocument();
  expect(within(screen.getByRole("listitem", { name: "Run of Password reset" })).queryByText(/^Bug #/)).toBeNull();
});

test("without a mark the same failure counts as failed", async () => {
  renderPastRuns([FLAKY_RUN], 7);

  const results = await screen.findByRole("group", { name: "Results" });
  expect(results).toHaveTextContent("2 failed");
  expect(results).not.toHaveTextContent("flaky");
});

test("Clear results refreshes the Flaky cases list, which reads the same run files", async () => {
  let cleared = false;
  renderPastRuns([runOf()], 7, (cmd) => {
    if (cmd === "auto_run_flaky_cases") {
      return cleared
        ? []
        : [
            {
              case_id: 201,
              title: "Valid login",
              environment: "QA",
              pattern: [true, false],
              last_failure: null,
              last_failed_at: "1",
              marked: false,
            },
          ];
    }
    if (cmd === "auto_run_clear_runs") {
      cleared = true;
      return 1;
    }
    return null;
  });
  // The Flaky cases section starts folded: open it to see the list.
  fireEvent.click(await screen.findByRole("button", { name: /Flaky cases/ }));
  expect(await screen.findByRole("listitem", { name: "Flaky case Valid login" })).toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "Clear results" }));
  fireEvent.click(await screen.findByRole("button", { name: "Clear 1 run" }));
  await waitFor(() => expect(screen.queryByRole("listitem", { name: "Flaky case Valid login" })).toBeNull());
});

// The video controls moved from a second line to two icon buttons on the case's own row.
test("only a case with a kept video shows Watch and Download for it, with its size in the tooltip", async () => {
  const asked: unknown[] = [];
  renderPastRuns(
    [
      runOf({
        pbi_id: 42,
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Failed", steps: [], video: "video-1700000000000-000001.mp4" },
          { case_id: 202, title: "No video", verdict: "", note: "", proposed: "Failed", steps: [] },
        ],
      }),
    ],
    42,
    (cmd, args) => {
      if (cmd === "auto_run_video_info") {
        asked.push(args);
        return { size: 3000, playable: true, attachable: true };
      }
      return undefined;
    },
  );
  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const watch = await within(row).findByRole("button", { name: "Watch the failure video" });
  expect(watch).toHaveAttribute("title", "Watch the failure video (2.9 KB)");
  const download = within(row).getByRole("button", { name: "Download the failure video" });
  expect(download).toHaveAttribute("title", "Download the failure video (2.9 KB)");
  // The old second line is gone.
  expect(within(row).queryByText("Video of the failure")).not.toBeInTheDocument();
  expect(within(row).queryByRole("button", { name: "Watch video" })).not.toBeInTheDocument();
  const other = screen.getByRole("listitem", { name: "Run of No video" });
  expect(within(other).queryByRole("button", { name: "Watch the failure video" })).not.toBeInTheDocument();
  expect(within(other).queryByRole("button", { name: "Download the failure video" })).not.toBeInTheDocument();
  // Only the video's own name was asked about.
  expect(asked).toEqual([{ name: "video-1700000000000-000001.mp4" }]);
});

const VIDEO_RUN = runOf({
  pbi_id: 42,
  cases: [{ case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Failed", steps: [], video: "video-1700000000000-000001.mp4" }],
});

test("Watch and Download on the row call the same commands as Play video and Download video did, and Watch opens the player", async () => {
  const calls: { cmd: string; args: unknown }[] = [];
  URL.createObjectURL = vi.fn(() => "blob:the-video");
  URL.revokeObjectURL = vi.fn();
  saveDialog.mockResolvedValue("C:/out/failure.mp4");
  renderPastRuns([VIDEO_RUN], 42, (cmd, args) => {
    if (cmd === "auto_run_video_info") return { size: 3000, playable: true, attachable: true };
    if (cmd === "auto_run_video" || cmd === "auto_run_save_video") {
      calls.push({ cmd, args });
      return cmd === "auto_run_video" ? btoa("mp4-bytes") : null;
    }
    return undefined;
  });
  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  fireEvent.click(await within(row).findByRole("button", { name: "Watch the failure video" }));
  const player = await screen.findByRole("dialog", { name: "Video of #201 Valid login" });
  await waitFor(() => expect(within(player).getByLabelText("Video of #201 Valid login")).toHaveAttribute("src", "blob:the-video"));
  fireEvent.click(within(row).getByRole("button", { name: "Download the failure video" }));
  await waitFor(() => expect(calls).toHaveLength(2));
  expect(calls).toEqual([
    { cmd: "auto_run_video", args: { name: "video-1700000000000-000001.mp4" } },
    { cmd: "auto_run_save_video", args: { name: "video-1700000000000-000001.mp4", destPath: "C:/out/failure.mp4" } },
  ]);
});

test("a video that is gone leaves a short note on the row and both buttons off", async () => {
  renderPastRuns([VIDEO_RUN], 42, (cmd) => (cmd === "auto_run_video_info" ? null : undefined));
  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  expect(await within(row).findByText("The video of this case is no longer on this machine.")).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Watch the failure video" })).toBeDisabled();
  expect(within(row).getByRole("button", { name: "Download the failure video" })).toBeDisabled();
});

test("the video buttons sit before Replay to step on the row", async () => {
  const failed = {
    ...VIDEO_RUN,
    cases: [
      {
        case_id: 201,
        title: "Valid login",
        verdict: "",
        note: "",
        proposed: "Failed",
        steps: [{ step_number: 2, outcomes: [{ ok: false, detail: "no" }] }],
        video: "video-1700000000000-000001.mp4",
      },
    ],
  };
  renderPastRuns([failed], 42, (cmd) => (cmd === "auto_run_video_info" ? { size: 3000, playable: true, attachable: true } : undefined));
  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  const watch = await within(row).findByRole("button", { name: "Watch the failure video" });
  const replay = within(row).getByRole("button", { name: "Replay to step 2 for case 201" });
  expect(watch.compareDocumentPosition(replay) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test("a run in a browser that cannot record says so once as quiet text, never as a Not checked badge", async () => {
  renderPastRuns(
    [
      runOf({
        pbi_id: 42,
        video_unavailable: true,
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", steps: [] },
          { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Failed", steps: [] },
        ],
      }),
    ],
    42,
  );
  await screen.findByRole("listitem", { name: "Run of Valid login" });
  expect(screen.getAllByText("Video was not recorded: this browser version cannot record.")).toHaveLength(1);
  expect(screen.queryByText("Not checked")).not.toBeInTheDocument();
});

test("a run that could record shows no such line", async () => {
  renderPastRuns(
    [runOf({ pbi_id: 42, cases: [{ case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", steps: [] }] })],
    42,
  );
  await screen.findByRole("listitem", { name: "Run of Valid login" });
  expect(screen.queryByText(/Video was not recorded/)).not.toBeInTheDocument();
});

test("Simple hides Replay to step in Past runs; Review stays", async () => {
  renderPastRuns([FAILED_AT_2], 42, (cmd) => (cmd === "get_app_settings" ? { autorun_mode: "simple" } : null));
  const failed = await screen.findByRole("listitem", { name: "Run of Valid login" });
  await waitFor(() => expect(within(failed).queryByRole("button", { name: /Replay/ })).toBeNull());
  expect(screen.getByRole("button", { name: "Review" })).toBeInTheDocument();
});

test("Advanced keeps Replay to step in Past runs", async () => {
  renderPastRuns([FAILED_AT_2], 42, (cmd) => (cmd === "get_app_settings" ? { autorun_mode: "advanced" } : null));
  expect(await screen.findByRole("button", { name: "Replay to step 2 for case 201" })).toBeInTheDocument();
});

test("a mode that never answers keeps Replay to step in Past runs", async () => {
  renderPastRuns([FAILED_AT_2], 42, (cmd) => (cmd === "get_app_settings" ? new Promise(() => {}) : null));
  expect(await screen.findByRole("button", { name: "Replay to step 2 for case 201" })).toBeInTheDocument();
});

// ---- Runs over a test suite ----

const SUITE_REF = { plan_id: 9, suite_id: 92, title: "Password reset" };

test("a suite's run is labelled with its suite while a PBI is the scope, and offers no Review there", async () => {
  renderPastRuns([runOf({ pbi_id: 0, suite: SUITE_REF })], 42);
  expect(await screen.findByText("for suite Password reset")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /review/i })).not.toBeInTheDocument();
});

test("a suite's run offers Review on its own suite, and a PBI run is dimmed there", async () => {
  const { onReview } = renderPastRuns(
    [runOf({ id: "s-1", pbi_id: 0, suite: SUITE_REF }), runOf({ id: "p-1", pbi_id: 7 })],
    null,
    undefined,
    undefined,
    SUITE_REF,
  );
  expect(await screen.findByText("for PBI #7")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Review" }));
  expect(onReview).toHaveBeenCalledWith("s-1");
});

test("a run of another suite is told apart by its scope key", async () => {
  renderPastRuns([runOf({ pbi_id: 0, suite: { plan_id: 9, suite_id: 93, title: "Other" } })], null, undefined, undefined, SUITE_REF);
  expect(await screen.findByText("for suite Other")).toBeInTheDocument();
});

test("a switch of environment takes back the Clear results question", async () => {
  setActiveEnvId("env-a");
  const calls: string[] = [];
  renderPastRuns([runOf()], 7, (cmd) => {
    calls.push(cmd);
    return null;
  });
  const clear = await screen.findByRole("button", { name: "Clear results" });
  await waitFor(() => expect(clear).toBeEnabled());
  fireEvent.click(clear);
  await screen.findByRole("button", { name: "Clear 1 run" });
  act(() => setActiveEnvId("env-b"));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Clear 1 run" })).not.toBeInTheDocument());
  expect(calls).not.toContain("auto_run_clear_runs");
  localStorage.removeItem("tcm-v2-active-env");
});

test("Clear results names the environment the runs were read for", async () => {
  setActiveEnvId("env-a");
  let sent: unknown = null;
  renderPastRuns([runOf()], 7, (cmd, args) => {
    if (cmd === "auto_run_clear_runs") {
      sent = args;
      return 1;
    }
    return null;
  });
  const clear = await screen.findByRole("button", { name: "Clear results" });
  await waitFor(() => expect(clear).toBeEnabled());
  fireEvent.click(clear);
  fireEvent.click(await screen.findByRole("button", { name: "Clear 1 run" }));
  await waitFor(() => expect(sent).toEqual({ environment: "env-a" }));
  localStorage.removeItem("tcm-v2-active-env");
});

test("a case during which an error pop-up was closed carries the badge, with the sentence", async () => {
  renderPastRuns(
    [
      runOf({
        cases: [
          { case_id: 201, title: "Valid login", verdict: "", note: "", proposed: "Passed", closed_errors: { "page load error": 2 } },
          { case_id: 202, title: "Locked account", verdict: "", note: "", proposed: "Passed" },
        ],
      }),
    ],
    7,
  );

  const sentence =
    "The application's own error message was closed during the run: page load error (2 times). The result was not changed";
  const row = await screen.findByRole("listitem", { name: "Run of Valid login" });
  expect(within(row).getByTitle(sentence)).toBeInTheDocument();
  const plain = screen.getByRole("listitem", { name: "Run of Locked account" });
  expect(within(plain).queryByTitle(/closed during the run/)).not.toBeInTheDocument();
});
