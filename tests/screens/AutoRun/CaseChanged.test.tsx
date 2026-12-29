// "Case changed": a scripted case whose test case was edited after the script
// was written says so, lists what differs, and can be told the script still
// fits. Rust does the comparing; here its answers are mocked.

import { emit } from "@tauri-apps/api/event";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useAutoRunScriptsSync } from "../../../src/hooks/useAutoRunScriptsSync";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { openRunSetup, resetBackgroundRun, startRun } from "../../../src/lib/backgroundRun";
import { forgetEnvironmentData } from "../../../src/lib/environments";
import { saveFieldPrefs } from "../../../src/lib/fieldPrefs";
import { resetModulesStore, setModulesForTest } from "../../../src/lib/modules";
import { toast } from "../../../src/lib/toast";
import AutoRun from "../../../src/screens/AutoRun/index";
import AutoRunModeSwitch from "../../../src/screens/AutoRun/ModeSwitch";
import PastRuns from "../../../src/screens/AutoRun/PastRuns";
import { resetPlaywrightNoticeForTests } from "../../../src/screens/AutoRun/PlaywrightNeededDialog";
import RunPane from "../../../src/screens/AutoRun/RunPane";
import RunReview from "../../../src/screens/AutoRun/RunReview";

vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));

beforeEach(() => {
  resetPlaywrightNoticeForTests();
  setModulesForTest(["db_access", "auto_run"]);
});

afterEach(() => {
  resetModulesStore();
  resetBackgroundRun();
  setActiveEnvId("");
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

const HEADING = "The test case changed after this script was written";
const STEPS = [{ step_number: 1, actions: [{ kind: "check_text", value: "ok" }] }];
const pbi = { id: 42, title: "Login work", state: "Active", work_item_type: "Product Backlog Item" };

function caseRow(id: number, title: string) {
  return {
    id,
    title,
    tags: "",
    automation_status: "Not Automated",
    steps: [{ action: "Open the page", expected: "Saved successfully is shown" }],
    step_ids: [],
    steps_xml: "",
    module_value: "",
    preconditions: "Signed in",
  };
}

const step = (action: string, expected: string, shared: number | null = null) => ({ action, expected, shared });

/** Step 2's expected result edited, as the list answers it: no old words. */
const EDITED = {
  case_id: 1,
  steps: [{ kind: "Changed", step: 2, was_step: null, was: null, now: step("Press Save", "Saved successfully is shown") }],
  preconditions: null,
};
/** What the list command answers. */
const found = (changes: unknown[] = [EDITED], unread: number[] = [], more = false) => ({ changes, unread, more });
/** The same, as the old words command answers it. */
const EDITED_WITH_WORDS = {
  ...EDITED,
  steps: [{ ...EDITED.steps[0], was: step("Press Save", "Saved is shown") }],
};

type Mock = {
  changes?: () => unknown;
  oldWords?: () => unknown;
  stillFits?: () => unknown;
  cases?: () => unknown;
  mode?: "simple";
};

function mockScreen(opts: Mock = {}) {
  const calls: { cmd: string; args: any }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "pbi_test_cases_full" && opts.cases) return opts.cases();
    if (cmd === "get_app_settings" && opts.mode) return { autorun_mode: opts.mode };
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "pbi_test_cases_full") return [caseRow(1, "Save a draft"), caseRow(2, "Discard a draft")];
    if (cmd === "auto_run_load_script") return { case_id: (args as { caseId: number }).caseId, title: "s", steps: STEPS };
    if (cmd === "auto_run_list_runs" || cmd === "auto_run_list_accounts") return [];
    if (cmd === "auto_run_case_changes") return opts.changes ? opts.changes() : found();
    if (cmd === "auto_run_case_old_words") return opts.oldWords ? opts.oldWords() : EDITED_WITH_WORDS;
    if (cmd === "auto_run_case_still_fits") return opts.stillFits ? opts.stillFits() : null;
    return null;
  }, { shouldMockEvents: true });
  return { calls, named: (cmd: string) => calls.filter((c) => c.cmd === cmd) };
}

function renderScreen() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <AutoRunModeSwitch />
      <AutoRun org="acme" project="proj" scope={{ kind: "pbi", pbi: pbi as never }} />
    </QueryClientProvider>,
  );
  return qc;
}

const openCard = (id: number) => fireEvent.click(screen.getByRole("button", { name: `Show details for #${id}` }));
const changesGroup = (id = 1) => screen.findByRole("group", { name: `Changes to the test case of #${id}` });

test("shows_the_badge_and_the_changed_steps", async () => {
  setActiveEnvId("qa");
  const m = mockScreen();
  renderScreen();

  expect(await screen.findAllByTitle(HEADING)).toHaveLength(1);
  openCard(1);
  const group = await changesGroup();
  expect(within(group).getByText(HEADING)).toBeInTheDocument();
  expect(await within(group).findByText("Step 2 expected")).toBeInTheDocument();
  expect(within(group).getByText("Saved is shown")).toBeInTheDocument();
  expect(within(group).getByText("Saved successfully is shown")).toBeInTheDocument();
  // Only the half that differs.
  expect(within(group).queryByText("Press Save")).not.toBeInTheDocument();
  expect(m.named("auto_run_case_changes")[0].args.environment).toBe("qa");
  // Only cases with a script are sent, without an unset prerequisites field.
  expect(m.named("auto_run_case_changes")[0].args.cases[0].preconditions).toBeNull();
});

test("old_words_fill_in_when_the_card_opens", async () => {
  let answer: (v: unknown) => void = () => {};
  const m = mockScreen({ oldWords: () => new Promise((r) => (answer = r)) });
  renderScreen();
  await screen.findByTitle(HEADING);
  expect(m.named("auto_run_case_old_words")).toHaveLength(0);

  openCard(1);
  const group = await changesGroup();
  // The list at once, with the new words.
  expect(within(group).getByText("Step 2 changed")).toBeInTheDocument();
  expect(within(group).getByText("Saved successfully is shown")).toBeInTheDocument();
  expect(within(group).queryByText("Saved is shown")).not.toBeInTheDocument();

  await act(async () => answer(EDITED_WITH_WORDS));
  expect(await within(group).findByText("Saved is shown")).toBeInTheDocument();
});

test("the_list_shows_without_old_words_when_they_cannot_be_read", async () => {
  mockScreen({
    oldWords: () => {
      throw new Error("offline");
    },
  });
  renderScreen();
  await screen.findByTitle(HEADING);
  openCard(1);
  const group = await changesGroup();
  expect(within(group).getByText("Step 2 changed")).toBeInTheDocument();
  expect(within(group).getByText("Saved successfully is shown")).toBeInTheDocument();
  await act(async () => {});
  expect(within(group).queryByText(/offline/)).not.toBeInTheDocument();
  expect(toast.error).not.toHaveBeenCalled();
});

test("added_removed_moved_and_prerequisites_read_plainly", async () => {
  const change = {
    case_id: 1,
    steps: [
      { kind: "Removed", step: 3, was_step: null, was: null, now: null },
      { kind: "Moved", step: 4, was_step: 2, was: null, now: step("Press Save", "Saved") },
      { kind: "Added", step: 5, was_step: null, was: null, now: step("Open the audit log", "") },
      { kind: "Changed", step: 6, was_step: 6, was: null, now: step("", "", 812) },
    ],
    preconditions: { was: null, now: "Signed in as an admin" },
  };
  mockScreen({ changes: () => found([change]), oldWords: () => null });
  renderScreen();
  await screen.findByTitle(HEADING);
  openCard(1);
  const group = await changesGroup();
  expect(within(group).getByText("Step 3 removed")).toBeInTheDocument();
  expect(within(group).getByText("Step 4 moved from 2")).toBeInTheDocument();
  expect(within(group).getByText("Step 5 added")).toBeInTheDocument();
  expect(within(group).getByText("Open the audit log")).toBeInTheDocument();
  expect(within(group).getByText("Step 6 changed")).toBeInTheDocument();
  expect(within(group).getByText("Shared steps #812")).toBeInTheDocument();
  expect(within(group).getByText("Prerequisites changed")).toBeInTheDocument();
  expect(within(group).getByText("Signed in as an admin")).toBeInTheDocument();
});

test("a project with a prerequisites field sends each case's prerequisites", async () => {
  saveFieldPrefs("acme", "proj", { moduleRef: null, preconditionsRef: "Custom.Pre" });
  const m = mockScreen();
  renderScreen();
  await screen.findByTitle(HEADING);
  const args = m.named("auto_run_case_changes")[0].args;
  expect(args.preconditionsRef).toBe("Custom.Pre");
  expect(args.cases[0].preconditions).toBe("Signed in");
});

test("script_still_fits_clears_the_badge", async () => {
  setActiveEnvId("qa");
  let changed: unknown[] = [EDITED];
  const m = mockScreen({
    changes: () => found(changed),
    stillFits: () => {
      changed = [];
      return null;
    },
  });
  renderScreen();
  await screen.findByTitle(HEADING);
  openCard(1);
  fireEvent.click(await screen.findByRole("button", { name: "Script still fits for #1" }));

  await waitFor(() => expect(screen.queryByText(HEADING)).not.toBeInTheDocument());
  const args = m.named("auto_run_case_still_fits")[0].args;
  expect(args.environment).toBe("qa");
  expect(args.testCase).toEqual({ id: 1, steps: caseRow(1, "").steps, preconditions: null });
  fireEvent.click(screen.getByRole("button", { name: "Hide details for #1" }));
  expect(screen.queryByTitle(HEADING)).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Case changed/ })).not.toBeInTheDocument();
});

test("a failed Script still fits says so and keeps the badge", async () => {
  mockScreen({
    stillFits: () => {
      throw "The environment changed.";
    },
  });
  renderScreen();
  await screen.findByTitle(HEADING);
  openCard(1);
  fireEvent.click(await screen.findByRole("button", { name: "Script still fits for #1" }));
  await waitFor(() =>
    expect(toast.error).toHaveBeenCalledWith("Could not keep the script as it is: The environment changed."),
  );
  expect(screen.getByText(HEADING)).toBeInTheDocument();
});

test("the_filter_shows_only_changed_cases_and_only_when_there_are_any", async () => {
  mockScreen();
  renderScreen();
  fireEvent.click(await screen.findByRole("button", { name: "Case changed (1)" }));
  expect(screen.getByText("Save a draft")).toBeInTheDocument();
  expect(screen.queryByText("Discard a draft")).not.toBeInTheDocument();
});

test("no_badge_when_the_check_fails", async () => {
  const m = mockScreen({
    changes: () => {
      throw "Could not reach Azure DevOps.";
    },
  });
  renderScreen();
  await screen.findByText("Save a draft");
  await waitFor(() => expect(m.named("auto_run_case_changes")).toHaveLength(1));
  await act(async () => {});
  expect(screen.queryByTitle(HEADING)).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Case changed/ })).not.toBeInTheDocument();
  expect(toast.error).not.toHaveBeenCalled();
});

test("the_editor_lists_the_changes_and_sends_the_shown_case_on_save", async () => {
  const m = mockScreen();
  renderScreen();
  await screen.findByTitle(HEADING);
  openCard(1);
  fireEvent.click(screen.getByRole("button", { name: "View script for #1" }));

  const dialog = await screen.findByRole("dialog");
  const group = await within(dialog).findByRole("group", { name: "Changes to the test case of #1" });
  expect(await within(group).findByText("Saved is shown")).toBeInTheDocument();
  expect(within(dialog).queryByRole("button", { name: /Script still fits/ })).not.toBeInTheDocument();

  fireEvent.click(within(dialog).getByRole("button", { name: "Save script" }));
  await waitFor(() => expect(m.named("auto_run_save_script")).toHaveLength(1));
  expect(m.named("auto_run_save_script")[0].args.testCase).toEqual({
    id: 1,
    steps: caseRow(1, "").steps,
    preconditions: null,
  });
});

/** The two cases with step 1 of the first reading `action`. */
const casesWith = (action: string) => [
  { ...caseRow(1, "Save a draft"), steps: [{ action, expected: "Saved successfully is shown" }] },
  caseRow(2, "Discard a draft"),
];

/** Opens case 1's script, saves it unchanged and answers what was sent as the case. */
async function saveFromTheEditor(m: ReturnType<typeof mockScreen>) {
  openCard(1);
  fireEvent.click(await screen.findByRole("button", { name: "View script for #1" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.click(within(dialog).getByRole("button", { name: "Save script" }));
  await waitFor(() => expect(m.named("auto_run_save_script")).toHaveLength(1));
  return m.named("auto_run_save_script")[0].args.testCase;
}

test("an_assistants_save_is_compared_with_the_case_read_again", async () => {
  let action = "Open the page";
  let release: (v: unknown) => void = () => {};
  let hold = false;
  const m = mockScreen({
    cases: () => (hold ? new Promise((r) => (release = r)) : casesWith(action)),
  });
  const qc = renderScreen();
  renderHook(() => useAutoRunScriptsSync(), {
    wrapper: ({ children }) => <QueryClientProvider client={qc}>{children}</QueryClientProvider>,
  });
  await screen.findByTitle(HEADING);
  openCard(1);
  await changesGroup();
  const before = m.named("auto_run_case_changes").length;

  hold = true;
  action = "Open the new page";
  await act(async () => {
    await emit("autorun-scripts-changed", { case_ids: [1] });
  });
  await waitFor(() => expect(m.named("pbi_test_cases_full")).toHaveLength(2));
  // Nothing is compared while the cases are being read, and the badge stays.
  expect(m.named("auto_run_case_changes")).toHaveLength(before);
  expect(screen.getByRole("group", { name: "Changes to the test case of #1" })).toBeInTheDocument();

  await act(async () => release(casesWith(action)));
  await waitFor(() => expect(m.named("auto_run_case_changes").length).toBeGreaterThan(before));
  for (const call of m.named("auto_run_case_changes").slice(before)) {
    expect(call.args.cases[0].steps[0].action).toBe("Open the new page");
  }
  // The card stayed open.
  expect(screen.getByRole("button", { name: "Hide details for #1" })).toBeInTheDocument();
});

test("a_failed_reading_of_the_cases_keeps_the_list_and_compares_nothing", async () => {
  let fail = false;
  const m = mockScreen({
    cases: () => {
      if (fail) throw { kind: "Network", message: "offline" };
      return casesWith("Open the page");
    },
  });
  const qc = renderScreen();
  renderHook(() => useAutoRunScriptsSync(), {
    wrapper: ({ children }) => <QueryClientProvider client={qc}>{children}</QueryClientProvider>,
  });
  await screen.findByTitle(HEADING);
  const before = m.named("auto_run_case_changes").length;

  fail = true;
  await act(async () => {
    await emit("autorun-scripts-changed", { case_ids: [] });
  });
  await waitFor(() => expect(m.named("pbi_test_cases_full")).toHaveLength(2));
  await act(async () => {});
  expect(screen.getByText("Save a draft")).toBeInTheDocument();
  expect(screen.getByTitle(HEADING)).toBeInTheDocument();
  expect(m.named("auto_run_case_changes")).toHaveLength(before);
});

test("a_save_before_the_comparison_answers_sends_no_case", async () => {
  const m = mockScreen({ changes: () => new Promise(() => {}) });
  renderScreen();
  await waitFor(() => expect(m.named("auto_run_case_changes")).toHaveLength(1));
  expect(await saveFromTheEditor(m)).toBeNull();
});

test("a_case_that_could_not_be_compared_sends_no_case", async () => {
  const m = mockScreen({ changes: () => found([], [1]) });
  renderScreen();
  await waitFor(() => expect(m.named("auto_run_case_changes")).toHaveLength(1));
  await act(async () => {});
  expect(await saveFromTheEditor(m)).toBeNull();
});

test("more_older_scripts_are_asked_for_until_done", async () => {
  let asked = 0;
  let last: (v: unknown) => void = () => {};
  const m = mockScreen({
    changes: () => {
      asked += 1;
      if (asked === 1) return found([EDITED], [2], true);
      return new Promise((r) => (last = r));
    },
  });
  renderScreen();
  await waitFor(() => expect(m.named("auto_run_case_changes")).toHaveLength(2));
  // What was found so far stays up.
  expect(screen.getByTitle(HEADING)).toBeInTheDocument();

  await act(async () => last(found([EDITED, { ...EDITED, case_id: 2 }])));
  await waitFor(() => expect(screen.getAllByTitle(HEADING)).toHaveLength(2));
  await act(async () => {});
  expect(m.named("auto_run_case_changes")).toHaveLength(2);
});

test("an_environment_switch_drops_the_old_answer", async () => {
  setActiveEnvId("qa");
  let first = true;
  mockScreen({ changes: () => (first ? found() : new Promise(() => {})) });
  const qc = renderScreen();
  await screen.findByTitle(HEADING);

  first = false;
  await act(async () => {
    setActiveEnvId("uat");
    await Promise.race([forgetEnvironmentData(qc), new Promise((r) => setTimeout(r, 50))]);
  });
  await screen.findByText("Save a draft");
  expect(screen.queryByTitle(HEADING)).not.toBeInTheDocument();
});

test("basic_mode_shows_the_badge_without_the_button", async () => {
  mockScreen({ mode: "simple" });
  renderScreen();
  await screen.findByTitle(HEADING);
  openCard(1);
  await changesGroup();
  await waitFor(() => expect(screen.queryByRole("button", { name: "Run #1" })).not.toBeInTheDocument());
  expect(screen.queryByRole("button", { name: /Script still fits/ })).not.toBeInTheDocument();
});

test("a_supervised_run_keeps_which_cases_had_changed", async () => {
  const saved: { changed_cases?: number[] }[] = [];
  const asked: any[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_changed_cases") {
      asked.push(args);
      return [1];
    }
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS };
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") {
      saved.push((args as { run: { changed_cases?: number[] } }).run);
      return null;
    }
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunPane
        org="acme"
        project="Web"
        pbiId={42}
        cases={[{ id: 1, title: "Valid login" }]}
        preconditionsRef="Custom.Pre"
        onClose={vi.fn()}
      />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(asked).toHaveLength(1));
  expect(asked[0]).toMatchObject({ caseIds: [1], preconditionsRef: "Custom.Pre" });

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  fireEvent.click(screen.getByRole("button", { name: /Save result/ }));
  await waitFor(() => expect(saved).toHaveLength(1));
  expect(saved[0].changed_cases).toEqual([1]);
});

test("review_and_past_runs_show_the_badge", async () => {
  const record = (case_id: number, title: string) => ({ case_id, title, verdict: "Passed", note: "", steps: [] });
  const run = {
    id: "run-1",
    pbi_id: 42,
    started_at: "1786000200000",
    mode: "unattended",
    cases: [record(1, "Save a draft"), record(2, "Discard a draft")],
    changed_cases: [1],
  };
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_run") return run;
    if (cmd === "auto_run_list_runs") return [run];
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const review = render(
    <QueryClientProvider client={qc}>
      <RunReview
        org="acme"
        project="Web"
        pbiTitle="Login"
        pbiId={42}
        runId="run-1"
        stepIds={{}}
        sharedSteps={{}}
        onClose={vi.fn()}
      />
    </QueryClientProvider>,
  );
  const changed = await screen.findByRole("listitem", { name: "Case #1 Save a draft" });
  expect(within(changed).getByText("Case changed")).toBeInTheDocument();
  expect(screen.getAllByText("Case changed")).toHaveLength(1);
  review.unmount();

  render(
    <QueryClientProvider client={qc}>
      <PastRuns
        org="acme"
        project="Web"
        pbiId={42}
        onReview={vi.fn()}
        filter="All"
        onFilterChange={vi.fn()}
      />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(screen.getAllByText("Case changed")).toHaveLength(1));
});

test("an unattended run sends the prerequisites field in its set-up", async () => {
  const sent: any[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_replay") {
      sent.push(args);
      return new Promise(() => {});
    }
    return null;
  });
  openRunSetup({
    org: "acme",
    project: "proj",
    scope: { kind: "pbi", pbi: pbi as never },
    cases: [{ id: 1, title: "Save a draft", module: "", steps: [] }],
    plan: null,
    preconditionsRef: "Custom.Pre",
  });
  void startRun({ account: null, browserName: "edge", watch: false, retryTransient: false, dbReadAccess: false });
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0].setUp.preconditions_ref).toBe("Custom.Pre");
});
