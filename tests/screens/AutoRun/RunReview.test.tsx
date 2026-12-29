// Reviewing a run: nothing is preselected, "Accept all" only
// fills what nobody has decided yet, and saving writes the whole run with
// just verdict/note replaced - proposed/reason/steps must survive byte for
// byte. A sent run is read only.

import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { Toaster } from "../../../src/components/ui/toaster";
import { afterEach, expect, test, vi } from "vitest";
import { openUrl } from "@tauri-apps/plugin-opener";
import RunReview, { stepLabel } from "../../../src/screens/AutoRun/RunReview";
import { unsavedWorkHeld } from "../../../src/lib/unsavedWork";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(() => Promise.resolve()) }));

afterEach(() => {
  clearMocks();
});

/** Case 1: proposed Failed, with a Sign in step, a failed step 2 that has
 * its own screenshot, and a step 3 skipped because step 2 already failed.
 * Case 2: proposed Passed. Case 3: nothing proposed. */
const RUN = {
  id: "run-1",
  pbi_id: 42,
  started_at: "1786000200000",
  mode: "unattended",
  cases: [
    {
      case_id: 201,
      title: "Valid login",
      verdict: "",
      note: "",
      proposed: "Failed",
      reason: 'step 2: button "Save" not found',
      steps: [
        { step_number: 0, outcomes: [{ ok: true, detail: "signed in as tester1" }] },
        {
          step_number: 2,
          outcomes: [{ ok: false, detail: 'button "Save" not found' }],
          screenshot: "shot-201-2.png",
        },
        { step_number: 3, outcomes: [{ ok: false, detail: "not run: an earlier step of this case failed" }] },
      ],
    },
    {
      case_id: 202,
      title: "Locked account",
      verdict: "",
      note: "",
      proposed: "Passed",
      reason: "every action of 2 steps passed",
      steps: [
        { step_number: 1, outcomes: [{ ok: true, detail: "page contains Locked out" }] },
        { step_number: 2, outcomes: [{ ok: true, detail: "page contains Locked out" }] },
      ],
    },
    {
      case_id: 203,
      title: "Password reset",
      verdict: "",
      note: "",
      proposed: "",
      reason: "this script checks nothing, so there is nothing to propose",
      steps: [],
    },
  ],
};

function renderReview(
  run: unknown,
  overrides: {
    onClose?: () => void;
    pbiTitle?: string;
    /** The PBI currently selected on the Auto Test screen - defaults to
     * the fixture run's own `pbi_id` (42), so existing tests keep
     * exercising the same-PBI path unless they say otherwise. */
    pbiId?: number;
    /** The test suite the screen is on, when it is on one (then `pbiId` is 0). */
    suite?: { plan_id: number; suite_id: number; title: string } | null;
    runId?: string;
    stepIds?: Record<number, string[]>;
    sharedSteps?: Record<number, number[]>;
    /** Extra command handling for tests that need `auto_run_save_run` or
     * `auto_run_publish` to do something other than answer null. */
    extra?: (cmd: string, args: unknown) => unknown;
    onReplay?: (caseId: number, title: string, step: number) => void;
    replayBlocked?: string;
    /** Answers `auto_run_shot`; a throw is a shot that is gone. */
    shot?: (name: string) => string;
  } = {},
) {
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_run") return run;
    if (cmd === "auto_run_shot") {
      const a = args as { name: string };
      return overrides.shot ? overrides.shot(a.name) : `data:image/png;base64,${a.name}`;
    }
    return overrides.extra?.(String(cmd), args) ?? null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onClose = overrides.onClose ?? vi.fn();
  render(
    <QueryClientProvider client={qc}>
      <RunReview
        org="acme"
        project="Web"
        pbiTitle={overrides.pbiTitle ?? "Login flow"}
        pbiId={overrides.pbiId ?? 42}
        suite={overrides.suite}
        runId={overrides.runId ?? "run-1"}
        stepIds={overrides.stepIds ?? {}}
        sharedSteps={overrides.sharedSteps ?? {}}
        onClose={onClose}
        onReplay={overrides.onReplay}
        replayBlocked={overrides.replayBlocked}
      />
    </QueryClientProvider>,
  );
  return { onClose };
}

/** A run with two confirmed cases and one still unconfirmed - the shape
 * Task 8's Send button needs: something to send, and something left out. */
const SEND_RUN = {
  id: "run-9",
  pbi_id: 42,
  started_at: "1786000400000",
  mode: "unattended",
  cases: [
    { case_id: 1, title: "Case A", verdict: "Passed", note: "", proposed: "Passed", reason: "ok", steps: [] },
    { case_id: 2, title: "Case B", verdict: "Failed", note: "", proposed: "Failed", reason: "bad", steps: [] },
    { case_id: 3, title: "Case C", verdict: "", note: "", proposed: "", reason: "", steps: [] },
  ],
};
const SEND_STEP_IDS = { 1: ["2", "3", "4"], 2: ["2"] };

function caseCard(caseId: number) {
  return screen.getByRole("listitem", { name: new RegExp(`#${caseId}`) });
}

test("the review lists each wait for the network", async () => {
  renderReview({
    ...RUN,
    network_pauses: [
      { before_case_id: 202, waited_ms: 180000, outcome: "resumed" },
      { before_case_id: 203, waited_ms: 600000, outcome: "stopped" },
      { before_case_id: 204, waited_ms: 1800000, outcome: "gave_up" },
    ],
  });
  const list = await screen.findByRole("list", { name: "Waits for the network" });
  expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
    "Waited 3 min for the network before #202",
    "Waited 10 min for the network before #203 (stopped)",
    "Waited 30 min for the network before #204 (gave up)",
  ]);
});

test("a wait under a minute shows seconds, a longer one minutes", async () => {
  renderReview({
    ...RUN,
    network_pauses: [
      { before_case_id: 202, waited_ms: 42900, outcome: "resumed" },
      { before_case_id: 203, waited_ms: 59999, outcome: "resumed" },
      { before_case_id: 204, waited_ms: 60000, outcome: "resumed" },
    ],
  });
  const list = await screen.findByRole("list", { name: "Waits for the network" });
  expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
    "Waited 42 s for the network before #202",
    "Waited 59 s for the network before #203",
    "Waited 1 min for the network before #204",
  ]);
});

test("a run with no waits lists none", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed - step 2/i);
  expect(screen.queryByRole("list", { name: "Waits for the network" })).not.toBeInTheDocument();
});

test("a proposal is shown and nothing is preselected", async () => {
  renderReview(RUN);

  expect(await screen.findByText(/proposed: failed - step 2/i)).toBeInTheDocument();
  expect(screen.getByText(/proposed: passed - every action/i)).toBeInTheDocument();
  expect(screen.getByText(/nothing proposed - this script checks nothing/i)).toBeInTheDocument();

  // Counted inside the verdict pickers only: the result filter above the
  // list is a toggle row too, with All pressed.
  const verdictButtons = screen
    .getAllByRole("group", { name: /^Verdict for #/ })
    .flatMap((g) => within(g).getAllByRole("button"));
  expect(verdictButtons.filter((b) => b.getAttribute("aria-pressed") === "true")).toHaveLength(0);
  // Nine verdict buttons total: three cases, three verdicts each.
  expect(verdictButtons.filter((b) => b.getAttribute("aria-pressed") === "false")).toHaveLength(9);
});

test("accept every proposal fills only the unset ones that have a proposal", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(within(caseCard(202)).getByRole("button", { name: "Blocked" }));
  fireEvent.click(screen.getByRole("button", { name: "Accept all" }));

  expect(within(caseCard(201)).getByRole("button", { name: "Failed" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  expect(within(caseCard(202)).getByRole("button", { name: "Blocked" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  expect(within(caseCard(202)).getByRole("button", { name: "Passed" })).toHaveAttribute(
    "aria-pressed",
    "false",
  );
  for (const v of ["Passed", "Failed", "Blocked"]) {
    expect(within(caseCard(203)).getByRole("button", { name: v })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
  }
  expect(await screen.findByText("2 of 3 confirmed")).toBeInTheDocument();
});

test("saving writes the verdicts and notes and leaves the proposal alone", async () => {
  let saved: Record<string, unknown> | null = null;
  const counted: unknown[] = [];
  mockIPC((cmd, args) => {
    // A review re-writes a run already counted toward the quirks when the
    // run pane saved it: it must never be counted again.
    if (cmd === "auto_run_count_evidence") counted.push(args);
    if (cmd === "auto_run_load_run") return RUN;
    if (cmd === "auto_run_save_run") {
      saved = args as Record<string, unknown>;
      return null;
    }
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunReview org="acme" project="Web" pbiTitle="Login flow" pbiId={42} runId="run-1" stepIds={{}} sharedSteps={{}} onClose={() => {}} />
    </QueryClientProvider>,
  );
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Failed" }));
  fireEvent.change(within(caseCard(201)).getByLabelText("Note for #201"), {
    target: { value: "wrong button label" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Save review" }));

  await waitFor(() => expect(saved).not.toBeNull());
  expect(counted).toEqual([]);
  const run = (saved as unknown as { run: typeof RUN }).run;
  expect(run.cases[0].verdict).toBe("Failed");
  expect(run.cases[0].note).toBe("wrong button label");
  // Every case not touched by hand keeps its own untouched verdict/note.
  expect(run.cases[1].verdict).toBe("");
  expect(run.cases[2].verdict).toBe("");
  // The evidence the machine produced must survive exactly as loaded.
  expect(run.cases[0].proposed).toBe(RUN.cases[0].proposed);
  expect(run.cases[0].reason).toBe(RUN.cases[0].reason);
  expect(run.cases[0].steps).toEqual(RUN.cases[0].steps);
  expect(run.cases[1].steps).toEqual(RUN.cases[1].steps);
  expect(run.cases[2].steps).toEqual(RUN.cases[2].steps);
});

test("the steps unfold, the sign-in is named, and a picture can be opened", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Show steps" }));

  const card = caseCard(201);
  expect(within(card).getByText("Sign in")).toBeInTheDocument();
  expect(within(card).getByText("Step 2")).toBeInTheDocument();
  expect(within(card).getByText('button "Save" not found')).toBeInTheDocument();
  expect(within(card).getByText("not run: an earlier step of this case failed")).toBeInTheDocument();

  fireEvent.click(within(card).getByRole("button", { name: "Screenshot" }));

  // The preview is its own Modal, portaled to document.body alongside the
  // review dialog rather than nested inside this case's card - the same
  // shape RunPane's own screenshot preview uses.
  const img = await screen.findByRole("img");
  expect(img).toHaveAttribute("src", "data:image/png;base64,shot-201-2.png");
});

test("a step that ran outside the main tab says which tab", async () => {
  const run = {
    ...RUN,
    cases: [
      {
        ...RUN.cases[1],
        steps: [
          { step_number: 1, outcomes: [{ ok: true, detail: "page contains Locked out" }] },
          { step_number: 2, outcomes: [{ ok: true, detail: "page contains Report" }], tab: "report" },
        ],
      },
    ],
  };
  renderReview(run);
  await screen.findByText(/proposed: passed/i);
  fireEvent.click(within(caseCard(202)).getByRole("button", { name: "Show steps" }));
  const labels = within(caseCard(202)).getAllByText(/^in tab /);
  expect(labels).toHaveLength(1);
  expect(labels[0]).toHaveTextContent("in tab report");
});

test("a step the script never checked says why, read from the script itself", async () => {
  renderReview(RUN, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_load_script") {
        const caseId = (args as { caseId: number }).caseId;
        if (caseId !== 201) return null;
        return {
          case_id: 201,
          title: "Valid login",
          steps: [
            {
              step_number: 2,
              actions: [{ kind: "click", selector: "#save" }],
              unchecked: "the PDF cannot be read from the accessibility tree",
            },
          ],
        };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Show steps" }));

  expect(
    await screen.findByText("not checked: the PDF cannot be read from the accessibility tree"),
  ).toBeInTheDocument();
  // Case 202 has no script loaded at all (mocked to null) - no reason to show.
  expect(within(caseCard(202)).queryByText(/not checked:/)).not.toBeInTheDocument();
});

test("run review shows Clean-up", async () => {
  renderReview(RUN, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_load_script") {
        const caseId = (args as { caseId: number }).caseId;
        if (caseId !== 201) return null;
        return {
          case_id: 201,
          title: "Valid login",
          steps: [
            { step_number: 1, actions: [{ kind: "click", selector: "#save" }] },
            { step_number: 2, actions: [{ kind: "click", selector: "#delete" }], unchecked: "removes what step 1 made", cleanup: true },
          ],
        };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: failed/i);
  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Show steps" }));
  // The run recorded a step 2 here, which is the clean-up's number: the note says what it is.
  expect(await screen.findByText("Clean-up: removes what step 1 made")).toBeInTheDocument();
  expect(screen.queryByText(/not checked: removes/)).not.toBeInTheDocument();
});

test("a run that was sent is read only", async () => {
  const sent = {
    ...RUN,
    cases: RUN.cases.map((c) => ({ ...c, verdict: c.proposed || "Blocked" })),
    published: { run_id: 9, web_url: "https://dev.azure.com/acme/_testManagement/runs/9", at: "1786000300000" },
  };
  renderReview(sent);
  await screen.findByText(/proposed: failed/i);

  for (const v of ["Passed", "Failed", "Blocked"]) {
    expect(within(caseCard(201)).getByRole("button", { name: v })).toBeDisabled();
  }
  expect(screen.queryByRole("button", { name: "Save review" })).not.toBeInTheDocument();
  expect(await screen.findByText(/sent to azure devops/i)).toBeInTheDocument();
});

test("a run that is gone says so", async () => {
  const { onClose } = renderReview(null);

  expect(await screen.findByText("This run is no longer on this machine.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(onClose).toHaveBeenCalledTimes(1);
});

test("a run that fails to load shows the error, not Loading forever", async () => {
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_run") throw "the disk is unreadable";
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onClose = vi.fn();
  render(
    <QueryClientProvider client={qc}>
      <RunReview org="acme" project="Web" pbiTitle="Login flow" pbiId={42} runId="run-1" stepIds={{}} sharedSteps={{}} onClose={onClose} />
    </QueryClientProvider>,
  );

  expect(await screen.findByText(/the disk is unreadable/i)).toBeInTheDocument();
  expect(screen.queryByText(/loading/i)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(onClose).toHaveBeenCalledTimes(1);
});

test("a run reviewed for a different PBI cannot be sent from here", async () => {
  const publishCalls: unknown[] = [];
  renderReview(SEND_RUN, {
    pbiId: 99,
    extra: (cmd, args) => {
      if (cmd === "auto_run_publish") {
        publishCalls.push(args);
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);

  const sendButton = screen.getByRole("button", { name: "Send to Azure DevOps" });
  expect(sendButton).toBeDisabled();
  expect(sendButton).toHaveAttribute("title", "this run is for PBI #42 - select that PBI to send it");
  expect(publishCalls).toHaveLength(0);
});

test("a save the app refuses is shown and the dialog stays open", async () => {
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_run") return RUN;
    if (cmd === "auto_run_save_run") throw "disk is full";
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunReview org="acme" project="Web" pbiTitle="Login flow" pbiId={42} runId="run-1" stepIds={{}} sharedSteps={{}} onClose={() => {}} />
    </QueryClientProvider>,
  );
  render(<Toaster />);
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Failed" }));
  fireEvent.click(screen.getByRole("button", { name: "Save review" }));

  expect(await screen.findByText(/disk is full/i)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Save review" })).toBeInTheDocument();
});

test("send is offered only for a saved run with a confirmed verdict that was not sent", async () => {
  let saved: Record<string, unknown> | null = null;
  renderReview(RUN, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_save_run") {
        saved = args as Record<string, unknown>;
        return null;
      }
      return null;
    },
  });
  await screen.findByText(/proposed: failed/i);

  // Fresh, unconfirmed: nothing to send yet.
  expect(screen.getByRole("button", { name: "Send to Azure DevOps" })).toBeDisabled();

  // A verdict was picked but not saved - sending now would send whatever
  // is on disk, not what was just picked.
  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Failed" }));
  const sendButton = screen.getByRole("button", { name: "Send to Azure DevOps" });
  expect(sendButton).toBeDisabled();
  expect(sendButton).toHaveAttribute("title", "Save the review first");

  // Saved: no longer dirty, and there is a confirmed case to send.
  fireEvent.click(screen.getByRole("button", { name: "Save review" }));
  await waitFor(() => expect(saved).not.toBeNull());
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Send to Azure DevOps" })).not.toBeDisabled(),
  );
});

test("a published run offers no Send button", async () => {
  const sent = {
    ...RUN,
    cases: RUN.cases.map((c) => ({ ...c, verdict: c.proposed || "Blocked" })),
    published: {
      run_id: 9,
      web_url: "https://dev.azure.com/acme/_testManagement/runs/9",
      at: "1786000300000",
    },
  };
  renderReview(sent);
  await screen.findByText(/proposed: failed/i);

  expect(screen.queryByRole("button", { name: "Send to Azure DevOps" })).not.toBeInTheDocument();
});

test("sending says what it will do and sends only after the person agrees", async () => {
  const publishCalls: unknown[] = [];
  renderReview(SEND_RUN, {
    pbiTitle: "Leave module",
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    extra: (cmd, args) => {
      if (cmd === "auto_run_publish") {
        publishCalls.push(args);
        return {
          status: "sent",
          run_id: 9,
          web_url: "https://dev.azure.com/acme/_testManagement/runs/9",
          sent: [1, 2],
          skipped: [],
          problems: [],
        };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);

  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));

  expect(await screen.findByText(/Leave module/)).toBeInTheDocument();
  expect(screen.getByText(/2 confirmed results/)).toBeInTheDocument();
  expect(screen.getByText(/1 unconfirmed/)).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(publishCalls).toHaveLength(0);
  expect(screen.queryByText(/2 confirmed results/)).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));
  fireEvent.click(screen.getByRole("button", { name: "Confirm" }));

  await waitFor(() => expect(publishCalls).toHaveLength(1));
  expect(publishCalls[0]).toEqual({
    organization: "acme",
    project: "Web",
    pbiId: 42,
    runId: "run-9",
    runName: "Leave module - Auto Test",
    cases: [
      { case_id: 1, step_ids: ["2", "3", "4"], shared_steps: [] },
      { case_id: 2, step_ids: ["2"], shared_steps: [] },
    ],
  });
});

test("each case's Shared Steps rows travel with the send", async () => {
  const publishCalls: unknown[] = [];
  renderReview(SEND_RUN, {
    pbiTitle: "Leave module",
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    sharedSteps: { 1: [2] },
    extra: (cmd, args) => {
      if (cmd === "auto_run_publish") {
        publishCalls.push(args);
        return {
          status: "sent",
          run_id: 9,
          web_url: "https://dev.azure.com/acme/_testManagement/runs/9",
          sent: [1, 2],
          skipped: [],
          problems: [],
        };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);
  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));
  fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));
  await waitFor(() => expect(publishCalls).toHaveLength(1));
  expect((publishCalls[0] as { cases: unknown[] }).cases).toEqual([
    { case_id: 1, step_ids: ["2", "3", "4"], shared_steps: [2] },
    { case_id: 2, step_ids: ["2"], shared_steps: [] },
  ]);
});

test("what was sent, skipped and went wrong is all shown", async () => {
  renderReview(SEND_RUN, {
    pbiTitle: "Leave module",
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    extra: (cmd) => {
      if (cmd === "auto_run_publish") {
        return {
          status: "sent",
          run_id: 9,
          web_url: "https://dev.azure.com/acme/_testManagement/runs/9",
          sent: [1, 2],
          skipped: [{ case_id: 3, why: "not confirmed" }],
          problems: ["a comment was too long and was left off"],
        };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);

  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));
  fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));

  expect(await screen.findByText(/Sent: 2 results recorded/i)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Open the run" })).toBeInTheDocument();
  expect(screen.getByText(/not confirmed/)).toBeInTheDocument();
  expect(screen.getByText(/a comment was too long/)).toBeInTheDocument();

  expect(within(caseCard(1)).getByRole("button", { name: "Passed" })).toBeDisabled();
});

test("a refusal is shown in its own words and nothing changes", async () => {
  renderReview(SEND_RUN, {
    pbiTitle: "Leave module",
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    extra: (cmd) => {
      if (cmd === "auto_run_publish") {
        return { status: "refused", why: "This run has already been sent once." };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);

  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));
  fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));

  expect(await screen.findByText("This run has already been sent once.")).toBeInTheDocument();
  expect(within(caseCard(1)).getByRole("button", { name: "Passed" })).not.toBeDisabled();
  expect(screen.getByRole("button", { name: "Send to Azure DevOps" })).not.toBeDisabled();
});

test("a failed send can be tried again", async () => {
  renderReview(SEND_RUN, {
    pbiTitle: "Leave module",
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    extra: (cmd) => {
      if (cmd === "auto_run_publish") {
        throw { kind: "Http", detail: { status: 500, body: "boom" } };
      }
      return null;
    },
  });
  render(<Toaster />);
  await screen.findByText(/proposed: passed/i);

  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));
  fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));

  expect(await screen.findByText(/boom/i)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Send to Azure DevOps" })).not.toBeDisabled();
  expect(within(caseCard(1)).getByRole("button", { name: "Passed" })).not.toBeDisabled();
});

/** A run with exactly one confirmed case and one unconfirmed one - the
 * shape that reads wrong ("1 confirmed results", "1 unconfirmed cases are
 * left out") if the sentence never branches on the count. */
const ONE_EACH_RUN = {
  id: "run-10",
  pbi_id: 42,
  started_at: "1786000500000",
  mode: "unattended",
  cases: [
    { case_id: 1, title: "Case A", verdict: "Passed", note: "", proposed: "Passed", reason: "ok", steps: [] },
    { case_id: 2, title: "Case B", verdict: "", note: "", proposed: "", reason: "", steps: [] },
  ],
};

test("the confirmation text reads correctly for one", async () => {
  renderReview(ONE_EACH_RUN, { runId: "run-10" });
  await screen.findByText(/proposed: passed/i);

  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));

  expect(await screen.findByText(/1 confirmed result\b/)).toBeInTheDocument();
  expect(screen.queryByText(/1 confirmed results/)).not.toBeInTheDocument();
  expect(await screen.findByText(/1 unconfirmed case is left out/)).toBeInTheDocument();
});

test("the review names the sign-in, the trip to the module and each step", () => {
  expect(stepLabel(0)).toBe("Sign in");
  expect(stepLabel(-1)).toBe("Module");
  expect(stepLabel(3)).toBe("Step 3");
});

test("each case's verdicts are the shared picker, labelled by the case", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  for (const id of [201, 202, 203]) {
    const group = screen.getByRole("group", { name: `Verdict for #${id}` });
    expect(within(group).getAllByRole("button").map((b) => b.textContent)).toEqual([
      "Passed",
      "Failed",
      "Blocked",
    ]);
    // The group sits inside its own case's card, not somewhere shared.
    expect(caseCard(id)).toContainElement(group);
  }
  // A second press on the same verdict clears it here - the review's own
  // rule, kept by the shared picker handing the choice back.
  const failed = within(screen.getByRole("group", { name: "Verdict for #201" })).getByRole("button", {
    name: "Failed",
  });
  fireEvent.click(failed);
  expect(failed).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(failed);
  expect(failed).toHaveAttribute("aria-pressed", "false");
});

test("Send to Azure DevOps is the primary button and Save review the outline one", async () => {
  renderReview(SEND_RUN, { stepIds: SEND_STEP_IDS });
  await screen.findByText("2 of 3 confirmed");

  const send = screen.getByRole("button", { name: "Send to Azure DevOps" });
  const save = screen.getByRole("button", { name: "Save review" });
  // The variant classes of components/ui/button: default (primary) fills
  // with the accent, outline draws a border and no fill.
  expect(send.className).toContain("bg-accent");
  expect(save.className).not.toContain("bg-accent");
  expect(save.className).toContain("border-border");
});

test("Accept all sits in the footer beside the confirmed count", async () => {
  renderReview(RUN);
  const count = await screen.findByText("0 of 3 confirmed");
  const accept = screen.getByRole("button", { name: "Accept all" });
  expect(count.parentElement).toContainElement(accept);
  // ...and the footer is below every case, not a row of its own above them.
  const lastCard = caseCard(203);
  expect(lastCard.compareDocumentPosition(accept) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

// Filtering the review by result. A case counts under the person's own
// verdict once confirmed, else under the machine's proposal, else Not run.
const filterRow = () => screen.getByRole("group", { name: "Filter by result" });
const filterButton = (name: RegExp) => within(filterRow()).getByRole("button", { name });

test("the filter row counts each result, and All is pressed by default", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  expect(filterButton(/^All \(3\)$/)).toHaveAttribute("aria-pressed", "true");
  expect(filterButton(/^Passed \(1\)$/)).toHaveAttribute("aria-pressed", "false");
  expect(filterButton(/^Failed \(1\)$/)).toBeInTheDocument();
  expect(filterButton(/^Blocked \(0\)$/)).toBeInTheDocument();
  expect(filterButton(/^Not run \(1\)$/)).toBeInTheDocument();
});

test("a filter shows only the matching cases, one filter at a time", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(filterButton(/^Failed/));
  expect(filterButton(/^Failed/)).toHaveAttribute("aria-pressed", "true");
  expect(filterButton(/^All/)).toHaveAttribute("aria-pressed", "false");
  expect(caseCard(201)).toBeInTheDocument();
  expect(screen.queryByRole("listitem", { name: /#202/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("listitem", { name: /#203/ })).not.toBeInTheDocument();

  fireEvent.click(filterButton(/^Not run/));
  expect(caseCard(203)).toBeInTheDocument();
  expect(screen.queryByRole("listitem", { name: /#201/ })).not.toBeInTheDocument();

  fireEvent.click(filterButton(/^All/));
  expect(screen.getAllByRole("listitem", { name: /^Case #/ })).toHaveLength(3);
});

test("a filter that matches nothing says so", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(filterButton(/^Blocked/));
  expect(screen.getByText("No case in this run matches that filter.")).toBeInTheDocument();
  expect(screen.queryAllByRole("listitem", { name: /^Case #/ })).toHaveLength(0);
});

test("a confirmed verdict overrides the proposal, and the counts follow it", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  // #202 is proposed Passed; the person says Blocked.
  fireEvent.click(within(caseCard(202)).getByRole("button", { name: "Blocked" }));
  expect(filterButton(/^Passed \(0\)$/)).toBeInTheDocument();
  expect(filterButton(/^Blocked \(1\)$/)).toBeInTheDocument();

  fireEvent.click(filterButton(/^Blocked/));
  expect(caseCard(202)).toBeInTheDocument();
  expect(screen.getAllByRole("listitem", { name: /^Case #/ })).toHaveLength(1);
});

test("Accept all and Save act on every case, whatever the filter shows", async () => {
  let saved: { run: typeof RUN } | null = null;
  renderReview(RUN, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_save_run") saved = args as { run: typeof RUN };
      return null;
    },
  });
  await screen.findByText(/proposed: failed/i);

  // Only #201 (proposed Failed) is listed...
  fireEvent.click(filterButton(/^Failed/));
  expect(screen.getByText(/the filter only changes what is listed/i)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Accept all" }));
  // ...but #202's proposal was accepted too.
  expect(screen.getByText("2 of 3 confirmed")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Save review" }));
  await waitFor(() => expect(saved).not.toBeNull());
  expect(saved!.run.cases.map((c) => [c.case_id, c.verdict])).toEqual([
    [201, "Failed"],
    [202, "Passed"],
    [203, ""],
  ]);
});

test("Send sends every confirmed case, not only the ones the filter shows", async () => {
  const publishCalls: { cases: { case_id: number }[] }[] = [];
  renderReview(SEND_RUN, {
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    extra: (cmd, args) => {
      if (cmd === "auto_run_publish") {
        publishCalls.push(args as { cases: { case_id: number }[] });
        return { status: "sent", run_id: 9, web_url: "https://example.test/9", sent: [1, 2], skipped: [], problems: [] };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);

  fireEvent.click(filterButton(/^Not run/));
  fireEvent.click(screen.getByRole("button", { name: "Send to Azure DevOps" }));
  fireEvent.click(screen.getByRole("button", { name: "Confirm" }));

  await waitFor(() => expect(publishCalls).toHaveLength(1));
  expect(publishCalls[0].cases.map((c) => c.case_id)).toEqual([1, 2]);
});

// Review's own flow: filter to Failed, find a false failure, mark it Passed
// - and keep its card to check it and write the note. The counts move at
// once; the list only when a filter is picked again.
test("a case re-bucketed under a filter stays listed, with its note field and focus", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);

  fireEvent.click(filterButton(/^Failed/));
  const passed = within(caseCard(201)).getByRole("button", { name: "Passed" });
  passed.focus();
  fireEvent.click(passed);

  expect(caseCard(201)).toBeInTheDocument();
  expect(within(caseCard(201)).getByLabelText("Note for #201")).toBeInTheDocument();
  expect(document.activeElement).toBe(passed);
  expect(filterButton(/^Failed \(0\)$/)).toBeInTheDocument();
  expect(filterButton(/^Passed \(2\)$/)).toBeInTheDocument();
  expect(screen.queryByText("No case in this run matches that filter.")).not.toBeInTheDocument();

  // Picking the filter again re-reads it: #201 is no longer Failed.
  fireEvent.click(filterButton(/^Passed/));
  fireEvent.click(filterButton(/^Failed/));
  expect(screen.queryByRole("listitem", { name: /#201/ })).not.toBeInTheDocument();
  expect(screen.getByText("No case in this run matches that filter.")).toBeInTheDocument();
});

test("a case run a second time after a transient failure is labelled Retried", async () => {
  const first = "the browser stopped answering at step 1: the browser did not respond in time";
  const retried = {
    ...RUN,
    cases: RUN.cases.map((c) =>
      c.case_id === 202
        ? { ...c, retried: first, reason: `passed on a second try after a transient failure: ${first}` }
        : c,
    ),
  };
  renderReview(retried);

  await screen.findByText(/proposed: passed - passed on a second try/i);
  // Badge text sits in its centring span; the badge is its parent.
  const label = within(caseCard(202)).getByText("Retried").parentElement!;
  expect(label).toHaveAttribute("title", `Run a second time after a transient failure: ${first}`);
  expect(label).toHaveClass("text-warning");
  expect(within(caseCard(201)).queryByText("Retried")).not.toBeInTheDocument();
});

test("a case whose script flagged page errors carries the count", async () => {
  renderReview({ ...RUN, cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, page_errors_seen: 2 } : c)) });

  const label = (await waitFor(() => within(caseCard(202)).getByText("page errors seen: 2"))).parentElement!;
  expect(label).toHaveClass("text-warning");
  expect(within(caseCard(201)).queryByText(/page errors seen/)).not.toBeInTheDocument();
});

test("a case whose preconditions were not checked is labelled Not checked, with the sentence", async () => {
  const notice = "preconditions were not checked: the Database Access module is off in Settings";
  renderReview({ ...RUN, cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, notice } : c)) });

  const label = (await waitFor(() => within(caseCard(202)).getByText("Not checked"))).parentElement!;
  expect(label).toHaveAttribute("title", notice);
  expect(label).toHaveClass("text-warning");
  expect(within(caseCard(201)).queryByText("Not checked")).not.toBeInTheDocument();
});

test("a case with a product bug shows the badge, listing the bugs", async () => {
  const bugs = ["q1: the date picker drops the year", "q2: Save twice creates a duplicate"];
  renderReview({ ...RUN, cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, product_bugs: bugs } : c)) });

  const label = (await waitFor(() => within(caseCard(202)).getByText("Product bug"))).parentElement!;
  expect(label).toHaveAttribute("title", bugs.join("\n"));
  expect(label).toHaveClass("text-danger");
  expect(within(caseCard(201)).queryByText("Product bug")).not.toBeInTheDocument();
});

test("a case's downloads show under its steps with their sizes, and Open opens one", async () => {
  const opened: unknown[] = [];
  const run = structuredClone(RUN);
  (run.cases[0].steps[1] as Record<string, unknown>).downloads = ["Template.xlsx", "x (2).csv"];
  renderReview(run, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_download_sizes")
        return [
          { name: "Template.xlsx", size: 5427 },
          { name: "x (2).csv", size: 512 },
        ];
      if (cmd === "auto_run_open_download") {
        opened.push(args);
        return null;
      }
      return undefined;
    },
  });

  const card = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  const list = within(card).getByRole("list", { name: "Downloads" });
  expect(await within(list).findByText("5.3 KB")).toBeInTheDocument();
  expect(within(list).getByText("512 bytes")).toBeInTheDocument();
  fireEvent.click(within(list).getByRole("button", { name: "Open x (2).csv" }));
  await waitFor(() => expect(opened).toEqual([{ runId: "run-1", name: "x (2).csv" }]));

  // A case that saved nothing has no list.
  const other = screen.getByRole("listitem", { name: "Case #202 Locked account" });
  expect(within(other).queryByRole("list", { name: "Downloads" })).not.toBeInTheDocument();
});

test("a case with a failed step offers Replay to that step; the others do not", async () => {
  const onReplay = vi.fn();
  renderReview(RUN, { onReplay });

  const failed = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  // Step 2 failed; step 3 was only skipped because of it.
  const replay = within(failed).getByRole("button", { name: "Replay to step 2 for case 201" });
  expect(replay).toHaveTextContent("Replay to step 2");

  for (const name of ["Case #202 Locked account", "Case #203 Password reset"]) {
    expect(within(screen.getByRole("listitem", { name })).queryByRole("button", { name: /Replay/ })).not.toBeInTheDocument();
  }

  fireEvent.click(replay);
  expect(onReplay).toHaveBeenCalledWith(201, "Valid login", 2);
});

test("a run for another PBI offers no Replay", async () => {
  renderReview(RUN, { onReplay: vi.fn(), pbiId: 7 });

  await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(screen.queryByRole("button", { name: /Replay/ })).not.toBeInTheDocument();
});

test("calling a failed case Passed takes its Replay away", async () => {
  renderReview(RUN, { onReplay: vi.fn() });

  const failed = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(within(failed).getByRole("button", { name: "Replay to step 2 for case 201" })).toBeInTheDocument();

  fireEvent.click(within(failed).getByRole("button", { name: "Passed" }));
  await waitFor(() => expect(within(failed).queryByRole("button", { name: /Replay/ })).not.toBeInTheDocument());
});

/** The run paused before case 202 to put "cycle published" back, and went on. */
const RESET_RUN = {
  ...RUN,
  resets: [
    { before_case_id: 202, names: ["cycle published"], changed_by: [["cycle published", [201]]], waited_ms: 900, outcome: "continued" },
  ],
};

test("the review shows the reset line between the cases where the run paused", async () => {
  renderReview(RESET_RUN);
  const line = await screen.findByText('Reset: revert "cycle published" - continued');
  const items = Array.from(line.closest("ul")!.children);
  const at = items.indexOf(line);
  expect(items.indexOf(caseCard(201))).toBeLessThan(at);
  expect(items.indexOf(caseCard(202))).toBe(at + 1);
});

test("saving a review keeps the run's reset points", async () => {
  let saved: { run: typeof RESET_RUN } | null = null;
  renderReview(RESET_RUN, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_save_run") saved = args as { run: typeof RESET_RUN };
      return null;
    },
  });
  await screen.findByText(/proposed: failed/i);
  fireEvent.click(within(caseCard(201)).getByRole("button", { name: "Failed" }));
  fireEvent.click(screen.getByRole("button", { name: "Save review" }));
  await waitFor(() => expect(saved).not.toBeNull());
  expect(saved!.run.resets).toEqual(RESET_RUN.resets);
});

/** A run in two batches: before Batch 1 it made sure a setting was on;
 * before Batch 2 (case 203) it switched it off and put state back. */
const BATCH_RUN = {
  ...RUN,
  resets: [
    { before_case_id: 201, batch: 1, set: [["Approval workflow", "ON"]], waited_ms: 5, outcome: "continued" },
    {
      before_case_id: 203,
      batch: 2,
      set: [["Approval workflow", "OFF"]],
      names: ["cycle published"],
      waited_ms: 5,
      outcome: "continued",
    },
  ],
};

test("the review groups the cases under their batches with each pause between them", async () => {
  renderReview(BATCH_RUN);
  const one = (await screen.findByRole("heading", { name: "Batch 1" })).closest("li")!;
  const items = Array.from(one.closest("ul")!.children);
  const at = (el: Element) => items.indexOf(el.closest("li")!);
  const two = screen.getByRole("heading", { name: "Batch 2" });
  const first = screen.getByText("Before Batch 1: make sure Approval workflow is ON - continued");
  const set = screen.getByText("Set Approval workflow to OFF - continued");
  const back = screen.getByText('Reset: revert "cycle published" - continued');
  expect(at(one)).toBeLessThan(at(first));
  expect(at(first)).toBeLessThan(at(caseCard(201)));
  expect(at(caseCard(202))).toBeLessThan(at(two));
  expect(at(two)).toBeLessThan(at(set));
  expect(at(set)).toBeLessThan(at(back));
  expect(at(back)).toBeLessThan(at(caseCard(203)));
});

test("a batch heading stays when the filter hides the case its batch starts with", async () => {
  renderReview(BATCH_RUN);
  await screen.findByRole("heading", { name: "Batch 1" });
  // 202 passed; 201, which Batch 1 starts with, failed.
  fireEvent.click(filterButton(/^Passed/));
  expect(screen.getByRole("heading", { name: "Batch 1" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Batch 2" })).not.toBeInTheDocument();
  fireEvent.click(filterButton(/^Not run/));
  expect(screen.getByRole("heading", { name: "Batch 2" })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Batch 1" })).not.toBeInTheDocument();
});

test("a run recorded before batches shows no batch heading", async () => {
  renderReview(RESET_RUN);
  await screen.findByText('Reset: revert "cycle published" - continued');
  expect(screen.queryByText(/^Batch \d/)).not.toBeInTheDocument();
});

test("while discovery holds the browser, Replay to step is off and says why", async () => {
  const onReplay = vi.fn();
  renderReview(RUN, { onReplay, replayBlocked: "Discovery is using the Auto Test browser" });

  const failed = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  const replay = within(failed).getByRole("button", { name: "Replay to step 2 for case 201" });
  expect(replay).toBeDisabled();
  expect(replay).toHaveAttribute("title", "Discovery is using the Auto Test browser");
  fireEvent.click(replay);
  expect(onReplay).not.toHaveBeenCalled();
});

test("a case's clean-up is listed last as the Clean-up, and its failure is said under the case", async () => {
  const run = {
    ...RUN,
    cases: [
      {
        ...RUN.cases[1],
        reason: "every action of 2 steps passed, but its clean-up failed",
        cleanup: { step_number: 3, outcomes: [{ ok: false, detail: 'button "Delete" not found' }] },
      },
    ],
  };
  renderReview(run);
  await screen.findByText(/proposed: passed/i);
  const card = caseCard(202);
  expect(within(card).getByText('Clean-up: button "Delete" not found')).toHaveClass("text-warning");
  fireEvent.click(within(card).getByRole("button", { name: "Show steps" }));
  expect(within(card).getByText("Clean-up")).toBeInTheDocument();
  expect(within(card).queryByText("Step 3")).not.toBeInTheDocument();
});

test("a clean-up that passed adds no line under the case", async () => {
  const run = {
    ...RUN,
    cases: [{ ...RUN.cases[1], cleanup: { step_number: 3, outcomes: [{ ok: true, detail: "clicked" }] } }],
  };
  renderReview(run);
  await screen.findByText(/proposed: passed/i);
  expect(within(caseCard(202)).queryByText(/^Clean-up:/)).not.toBeInTheDocument();
});

// Raise bug: a failed case offers the Bug dialog already filled in from the run.
const BUG_RUN = {
  id: "run-bug",
  pbi_id: 42,
  started_at: "1786000200000",
  mode: "unattended",
  environment: "Staging",
  cases: [
    {
      case_id: 201,
      title: "Valid login",
      verdict: "",
      note: "",
      proposed: "Failed",
      reason: "step 2 failed",
      account: "tester1",
      steps: [
        { step_number: 1, outcomes: [{ ok: true, detail: "page contains Welcome" }] },
        {
          step_number: 2,
          outcomes: [{ ok: false, detail: 'button "Save" not found', screenshot: "out-201-2.png" }],
          screenshot: "shot-201-2.png",
        },
        { step_number: 3, outcomes: [{ ok: false, detail: "not run: an earlier step of this case failed" }] },
      ],
    },
    {
      case_id: 202,
      title: "Locked account",
      verdict: "",
      note: "",
      proposed: "Passed",
      reason: "ok",
      steps: [{ step_number: 1, outcomes: [{ ok: true, detail: "fine" }] }],
    },
  ],
};

const BUG_CASE = {
  id: 201,
  title: "Valid login",
  tags: "",
  automation_status: "Planned",
  steps: [
    { action: "Open the page", expected: "It shows" },
    { action: "Press Save", expected: "Saved" },
    { action: "Log out afterwards", expected: "Gone" },
  ],
  step_ids: ["2", "3", "4"],
  module_value: "",
  preconditions: "",
  steps_xml: "",
  attachments_read: true,
  priority: 2,
};

test("Raise bug is offered on a failed case only and opens a filled-in bug", async () => {
  let filed: Record<string, unknown> = {};
  let kept: Record<string, unknown> | null = null;
  renderReview(BUG_RUN, {
    extra: (cmd, args) => {
      if (cmd === "test_cases_by_ids") return [BUG_CASE];
      if (cmd === "file_bug") {
        filed = args as Record<string, unknown>;
        return { id: 777, url: "https://x/bug/777", screenshots_total: 2, screenshots_failed: 0 };
      }
      if (cmd === "auto_run_record_bug") kept = args as Record<string, unknown>;
      return null;
    },
  });
  await screen.findByText("Valid login");
  expect(within(caseCard(202)).queryByRole("button", { name: /Raise bug/ })).toBeNull();
  fireEvent.click(within(caseCard(201)).getByRole("button", { name: /Raise bug/ }));

  const title = (await screen.findByLabelText("Bug title")) as HTMLInputElement;
  expect(title.value).toBe("Bug: Valid login");
  const repro = (screen.getByLabelText("Repro steps") as HTMLTextAreaElement).value;
  expect(repro).toContain("1. Open the page");
  expect(repro).toContain("2. Press Save");
  expect(repro).toContain('button "Save" not found');
  expect(repro).toContain("Staging");
  expect(repro).toContain("tester1");
  expect(repro).not.toContain("Log out afterwards");

  await waitFor(() => expect(screen.getByRole("button", { name: /File bug/ })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: /File bug/ }));
  await waitFor(() => expect(filed.testCaseId).toBe(201));
  expect(filed.pbiId).toBe(42);
  expect(filed.screenshotsB64).toEqual(["shot-201-2.png", "out-201-2.png"]);
  expect(await within(caseCard(201)).findByText("Bug #777")).toBeTruthy();
  expect(screen.queryByLabelText("Bug title")).toBeNull();
  // The bug is kept on the case's saved record, with where it was filed.
  await waitFor(() => expect(kept).not.toBeNull());
  expect(kept).toEqual({ runId: "run-1", caseId: 201, bugId: 777, org: "acme", project: "Web" });
});

test("a bug filed earlier shows when the review is opened again, and opens its work item", async () => {
  const withBug = {
    ...BUG_RUN,
    cases: BUG_RUN.cases.map((c) =>
      c.case_id === 201 ? { ...c, bugs: [{ id: 777, org: "acme", project: "Web App" }] } : c,
    ),
  };
  renderReview(withBug);
  await screen.findByText("Valid login");
  const bug = await within(caseCard(201)).findByRole("button", { name: "Bug #777" });
  expect(within(caseCard(202)).queryByText(/^Bug #/)).toBeNull();
  fireEvent.click(bug);
  expect(openUrl).toHaveBeenCalledWith("https://dev.azure.com/acme/Web%20App/_workitems/edit/777");
});

test("a run saved before bugs were kept shows no bug, and saving it adds no bugs field", async () => {
  let saved: { cases: { bugs?: unknown }[] } | null = null;
  renderReview(BUG_RUN, {
    extra: (cmd, args) => {
      if (cmd === "auto_run_save_run") saved = (args as { run: { cases: { bugs?: unknown }[] } }).run;
      return null;
    },
  });
  await screen.findByText("Valid login");
  expect(screen.queryByText(/^Bug #/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /Save review/ }));
  await waitFor(() => expect(saved).not.toBeNull());
  expect(saved!.cases.every((c) => c.bugs === undefined)).toBe(true);
});

test("Raise bug still opens when one of the failure's screenshots is gone", async () => {
  renderReview(BUG_RUN, {
    extra: (cmd) => (cmd === "test_cases_by_ids" ? [BUG_CASE] : null),
    shot: (name) => {
      if (name === "out-201-2.png") throw new Error("no such file");
      return `data:image/png;base64,${name}`;
    },
  });
  render(<Toaster />);
  await screen.findByText("Valid login");
  fireEvent.click(within(caseCard(201)).getByRole("button", { name: /Raise bug/ }));
  expect(await screen.findByLabelText("Bug title")).toBeTruthy();
  expect(screen.getByText(/1 screenshot\(s\) attached/)).toBeTruthy();
  expect(await screen.findByText(/1 screenshot of this failure is no longer on this machine/)).toBeTruthy();
});

// Flaky: a failed case whose script is marked Flaky is counted apart in the review and tagged.
test("a flaky-marked failure is tagged and counted as flaky, not failed", async () => {
  renderReview(RUN, { extra: (cmd) => (cmd === "auto_run_flaky_marks" ? [201] : null) });

  const row = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(await within(row).findByText("Flaky")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Failed (0)" })).toBeInTheDocument();
  expect(screen.getByText(/1 failed case is marked as flaky/)).toBeInTheDocument();
});

test("the Flaky filter shows only the flaky-marked failures, and is offered only while there is one", async () => {
  renderReview(RUN, { extra: (cmd) => (cmd === "auto_run_flaky_marks" ? [201] : null) });
  await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  const flakyButton = await screen.findByRole("button", { name: "Flaky (1)" });
  expect(flakyButton).toHaveAttribute("aria-pressed", "false");

  fireEvent.click(flakyButton);
  expect(flakyButton).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("listitem", { name: "Case #201 Valid login" })).toBeInTheDocument();
  expect(screen.getAllByRole("listitem", { name: /^Case #/ })).toHaveLength(1);
  // The raw failure is still there.
  expect(screen.getByText(/button "Save" not found/)).toBeInTheDocument();
});

test("no Flaky filter while no failure is marked flaky", async () => {
  renderReview(RUN);
  await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(screen.queryByRole("button", { name: /^Flaky/ })).toBeNull();
});

test("an unmarked failure is counted as failed and carries no flaky tag", async () => {
  renderReview(RUN);

  const row = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(within(row).queryByText("Flaky")).toBeNull();
  expect(screen.getByRole("button", { name: "Failed (1)" })).toBeInTheDocument();
  expect(screen.queryByText(/marked as flaky/)).toBeNull();
});

test("a failed case's kept video shows Play and Download, and Raise bug offers it as an attachment", async () => {
  const VIDEO = "video-1700000000000-000009.mp4";
  const withVideo = {
    ...BUG_RUN,
    cases: [{ ...BUG_RUN.cases[0], video: VIDEO }, BUG_RUN.cases[1]],
  };
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  renderReview(withVideo, {
    extra: (cmd, args) => {
      calls.push({ cmd, args: args as Record<string, unknown> });
      if (cmd === "test_cases_by_ids") return [BUG_CASE];
      if (cmd === "auto_run_video_info") return { size: 2048, playable: true, attachable: true };
      if (cmd === "file_bug") return { id: 778, url: "https://x/bug/778", screenshots_total: 2, screenshots_failed: 0 };
      return null;
    },
  });
  await screen.findByText("Valid login");
  expect(await within(caseCard(201)).findByRole("button", { name: "Watch video" })).toBeInTheDocument();
  expect(within(caseCard(201)).getByRole("button", { name: "Download video" })).toBeInTheDocument();
  expect(within(caseCard(202)).queryByRole("button", { name: "Watch video" })).toBeNull();

  fireEvent.click(within(caseCard(201)).getByRole("button", { name: /Raise bug/ }));
  const box = await screen.findByRole("checkbox", { name: "Attach the video of the failure" });
  expect(box).toHaveAttribute("aria-checked", "true");
  await waitFor(() => expect(screen.getByRole("button", { name: /File bug/ })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: /File bug/ }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "attach_case_video")).toBe(true));
  expect(calls.find((c) => c.cmd === "attach_case_video")?.args).toMatchObject({ bugId: 778, video: VIDEO });
});

test("Simple hides Replay to step in the run review", async () => {
  renderReview(RUN, { onReplay: vi.fn(), extra: (cmd) => (cmd === "get_app_settings" ? { autorun_mode: "simple" } : null) });
  const failed = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  await waitFor(() => expect(within(failed).queryByRole("button", { name: /Replay/ })).toBeNull());
});

test("Advanced keeps Replay to step in the run review", async () => {
  renderReview(RUN, { onReplay: vi.fn(), extra: (cmd) => (cmd === "get_app_settings" ? { autorun_mode: "advanced" } : null) });
  const failed = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(within(failed).getByRole("button", { name: "Replay to step 2 for case 201" })).toBeInTheDocument();
});

test("a mode that never answers shows Replay to step in the run review", async () => {
  renderReview(RUN, { onReplay: vi.fn(), extra: (cmd) => (cmd === "get_app_settings" ? new Promise(() => {}) : null) });
  const failed = await screen.findByRole("listitem", { name: "Case #201 Valid login" });
  expect(within(failed).getByRole("button", { name: "Replay to step 2 for case 201" })).toBeInTheDocument();
});

test("Simple keeps Raise bug and the failure video in the run review", async () => {
  const withVideo = { ...BUG_RUN, cases: [{ ...BUG_RUN.cases[0], video: "video-1700000000000-000009.mp4" }, BUG_RUN.cases[1]] };
  renderReview(withVideo, {
    extra: (cmd) => {
      if (cmd === "get_app_settings") return { autorun_mode: "simple" };
      if (cmd === "test_cases_by_ids") return [BUG_CASE];
      if (cmd === "auto_run_video_info") return { size: 2048, playable: true, attachable: true };
      return null;
    },
  });
  await screen.findByText("Valid login");
  expect(await within(caseCard(201)).findByRole("button", { name: "Watch video" })).toBeInTheDocument();
  expect(within(caseCard(201)).getByRole("button", { name: /Raise bug/ })).toBeInTheDocument();
});

// ---- A run over a test suite ----

const SUITE_REF = { plan_id: 9, suite_id: 92, title: "Password reset" };
const SUITE_RUN = { ...SEND_RUN, pbi_id: 0, suite: SUITE_REF };

test("a suite's run is sent under the suite's name, with pbi_id 0 for the publish", async () => {
  const publishCalls: Array<Record<string, unknown>> = [];
  renderReview(SUITE_RUN, {
    pbiId: 0,
    suite: SUITE_REF,
    pbiTitle: "Password reset",
    runId: "run-9",
    stepIds: SEND_STEP_IDS,
    extra: (cmd, args) => {
      if (cmd === "auto_run_publish") {
        publishCalls.push(args as Record<string, unknown>);
        return { status: "sent", run_id: 9, web_url: "https://dev.azure.com/acme/_testManagement/runs/9", sent: [1, 2], skipped: [], problems: [] };
      }
      return null;
    },
  });
  await screen.findByText(/proposed: passed/i);
  const send = screen.getByRole("button", { name: "Send to Azure DevOps" });
  expect(send).toBeEnabled();
  fireEvent.click(send);
  fireEvent.click(await screen.findByRole("button", { name: "Confirm" }));
  await waitFor(() => expect(publishCalls).toHaveLength(1));
  expect(publishCalls[0]).toMatchObject({ pbiId: 0, runId: "run-9", runName: "Password reset - Auto Test" });
});

test("a run of another suite cannot be sent from here, and says which suite it is for", async () => {
  renderReview(SUITE_RUN, { pbiId: 0, suite: { plan_id: 9, suite_id: 93, title: "Other" } });
  await screen.findByText(/proposed: passed/i);
  const send = screen.getByRole("button", { name: "Send to Azure DevOps" });
  expect(send).toBeDisabled();
  expect(send).toHaveAttribute("title", "this run is for suite Password reset - select that suite to send it");
});

test("a PBI run cannot be sent while a suite is the scope", async () => {
  renderReview(SEND_RUN, { pbiId: 0, suite: SUITE_REF });
  await screen.findByText(/proposed: passed/i);
  expect(screen.getByRole("button", { name: "Send to Azure DevOps" })).toBeDisabled();
});

test("a switch of environment closes the review, so the run is not saved into the new one", async () => {
  setActiveEnvId("env-a");
  const calls: string[] = [];
  const { onClose } = renderReview(RUN, {
    extra: (cmd) => {
      calls.push(cmd);
      return null;
    },
  });
  await screen.findByRole("button", { name: "Save review" });
  act(() => setActiveEnvId("env-b"));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  expect(calls).not.toContain("auto_run_save_run");
  localStorage.removeItem("tcm-v2-active-env");
});

test("holds unsaved work from an edited note until the review is saved", async () => {
  renderReview(RUN);
  await screen.findByText(/proposed: failed/i);
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.change(within(caseCard(201)).getByLabelText("Note for #201"), { target: { value: "wrong label" } });
  expect(unsavedWorkHeld()).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Save review" }));
  await waitFor(() => expect(unsavedWorkHeld()).toBe(false));
});

test("a bug half written in the review is unsaved work, a bug only opened is not", async () => {
  renderReview(BUG_RUN, { extra: (cmd) => (cmd === "test_cases_by_ids" ? [BUG_CASE] : null) });
  await screen.findByText("Valid login");
  fireEvent.click(within(caseCard(201)).getByRole("button", { name: /Raise bug/ }));
  const title = await screen.findByLabelText("Bug title");
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.change(title, { target: { value: "Bug: the button is dead" } });
  expect(unsavedWorkHeld()).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(unsavedWorkHeld()).toBe(false);
});

test("a case with data built before it says so in a neutral badge", async () => {
  renderReview({ ...RUN, cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, built: ["Rating scale", "Grade band"] } : c)) });

  const label = (await waitFor(() => within(caseCard(202)).getByText("Built data"))).parentElement!;
  expect(label).toHaveAttribute("title", "Built before the run: Rating scale, Grade band");
  expect(label).not.toHaveClass("text-warning");
  expect(within(caseCard(201)).queryByText("Built data")).not.toBeInTheDocument();
});

test("an empty list of built data shows nothing", async () => {
  renderReview({ ...RUN, cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, built: [] } : c)) });

  await waitFor(() => expect(caseCard(202)).toBeInTheDocument());
  expect(screen.queryByText("Built data")).not.toBeInTheDocument();
});

test("a case whose build may not be on the Clean up list says so beside what was built", async () => {
  renderReview({
    ...RUN,
    cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, built: ["Rating scale"], not_listed: ["Rating scale"] } : c)),
  });

  const label = (await waitFor(() => within(caseCard(202)).getByText("Not on Clean up list"))).parentElement!;
  expect(label).toHaveAttribute("title", "What Rating scale made may still be there and is not on the Clean up list");
  expect(within(caseCard(202)).queryByText("Not checked")).not.toBeInTheDocument();
  expect(within(caseCard(201)).queryByText("Not on Clean up list")).not.toBeInTheDocument();
});

test("a case that had an error pop-up closed says so, whatever its result", async () => {
  renderReview({
    ...RUN,
    cases: RUN.cases.map((c) => (c.case_id === 202 ? { ...c, closed_errors: { "page load error": 1 } } : c)),
  });

  const label = (await waitFor(() => within(caseCard(202)).getByText("Error pop-up closed"))).parentElement!;
  expect(label).toHaveAttribute(
    "title",
    "The application's own error message was closed during the run: page load error. The result was not changed",
  );
  expect(within(caseCard(201)).queryByText("Error pop-up closed")).not.toBeInTheDocument();
});
