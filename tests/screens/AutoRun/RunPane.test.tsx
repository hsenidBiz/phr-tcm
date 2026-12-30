// Walking a selection of cases in one supervised session.
//
// The invariant under test: a selection is ONE run. Verdicts are banked as
// the person moves through the cases and written once at the end (or when
// they walk away), never one file per case.

import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { resetModulesStore, setModulesForTest } from "../../../src/lib/modules";
import { toast } from "../../../src/lib/toast";
import RunPane from "../../../src/screens/AutoRun/RunPane";
import { unsavedWorkHeld } from "../../../src/lib/unsavedWork";

// Auto Test sits under Database Access, which these tests expect on.
beforeEach(() => setModulesForTest(["db_access", "auto_run"]));

afterEach(() => {
  resetModulesStore();
  clearMocks();
  localStorage.clear();
  vi.restoreAllMocks();
});

const STEPS = [{ step_number: 1, actions: [{ kind: "check_text", value: "ok" }] }];

type Saved = { id: string; pbi_id: number; cases: { case_id: number; verdict: string }[] };

/** Records every run written to disk and every browser launch, so a test
 * can assert on how MANY of each happened, not just that they did. */
function mockSession(opts: { saveFails?: boolean } = {}) {
  const saved: Saved[] = [];
  const launched: string[] = [];
  const closes: number[] = [];
  const counted: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_count_evidence") {
      counted.push(args);
      return true;
    }
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS };
    if (cmd === "auto_run_open_browser") {
      launched.push((args as { browserName: string }).browserName);
      return null;
    }
    if (cmd === "auto_run_close_browser") {
      closes.push(1);
      return null;
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") {
      if (opts.saveFails) throw new Error("disk full");
      saved.push((args as { run: Saved }).run);
      return null;
    }
    return null;
  });
  return { saved, launched, closes, counted };
}

function renderPane(cases: { id: number; title: string }[], onClose = vi.fn()) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunPane org="acme" project="Web" pbiId={42} cases={cases} onClose={onClose} />
    </QueryClientProvider>,
  );
  return onClose;
}

/** Presses Save once it can be pressed: it waits out the case's start. */
async function pressSave(name: RegExp) {
  await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name }));
}

// The panel was re-laid out: its progress line now reads "Case N of M"
// (capital C) at the right of the header, which these tests find by text.
test("two cases are one run: the browser opens once and one file is written", async () => {
  const s = mockSession();
  const onClose = renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["edge"]));

  // Case 1: mark, then advance. Nothing may reach disk yet.
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  expect(await screen.findByText("Case 2 of 2")).toBeInTheDocument();
  expect(s.saved).toHaveLength(0);

  // The verdict does not carry over to the next case - each is decided
  // on its own, so Save is unavailable until this one is marked too.
  expect(screen.getByRole("button", { name: /Save result/ })).toBeDisabled();

  fireEvent.click(screen.getByRole("button", { name: "Failed" }));
  await pressSave(/Save result/);

  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases.map((c) => [c.case_id, c.verdict])).toEqual([
    [1, "Passed"],
    [2, "Failed"],
  ]);
  await waitFor(() => expect(onClose).toHaveBeenCalled());
});

test("closing part-way keeps the verdicts already marked", async () => {
  const s = mockSession();
  renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  await screen.findByText("Case 2 of 2");

  // Walking away with case 2 unmarked must not throw away case 1.
  fireEvent.click(screen.getByRole("button", { name: /Close/ }));
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases.map((c) => c.case_id)).toEqual([1]);
});

test("closing with nothing marked writes no run at all", async () => {
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: /Close/ }));
  await waitFor(() => expect(s.saved).toHaveLength(0));
});

test("the browser choice is remembered and sent to the launcher", async () => {
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  // The app's Select is a themed listbox, not a native <select> - drive it
  // the way a person does: open the trigger, pick the option.
  fireEvent.click(await screen.findByRole("combobox", { name: "Browser to run in" }));
  fireEvent.click(screen.getByRole("option", { name: "Google Chrome" }));
  fireEvent.click(screen.getByRole("button", { name: "Open browser" }));

  await waitFor(() => expect(s.launched).toEqual(["chrome"]));
  expect(localStorage.getItem("tcm-v2-autorun-browser")).toBe("chrome");
});

test("a single case shows no progress counter and saves on the first verdict", async () => {
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(screen.queryByText(/Case 1 of/)).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases).toHaveLength(1);
});

test("each case in a selection gets a fresh browser, so none inherits the last one's state", async () => {
  const s = mockSession();
  renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toHaveLength(1));

  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  await screen.findByText("Case 2 of 2");

  // Case 1 signed in; case 2 must not start signed in. The old window is
  // closed and a new one - new profile, no cookies - takes its place.
  await waitFor(() => expect(s.launched).toEqual(["edge", "edge"]));
  expect(s.closes.length).toBeGreaterThanOrEqual(1);
});

test("a failed write keeps the pane open instead of closing over lost verdicts", async () => {
  const s = mockSession({ saveFails: true });
  const failed = vi.spyOn(toast, "error").mockImplementation(() => "");
  const onClose = renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  await screen.findByText("Case 2 of 2");
  // Case 2 gets a fresh browser, and Close is unavailable while that is
  // being opened: wait for it, or the click below does nothing at all and
  // the assertions after it pass without the write ever being tried.
  await waitFor(() => expect(s.launched).toEqual(["edge", "edge"]));
  await waitFor(() => expect(screen.getByRole("button", { name: /Close/ })).toBeEnabled());

  fireEvent.click(screen.getByRole("button", { name: /Close/ }));

  // The write was tried and failed ...
  await waitFor(() => expect(failed).toHaveBeenCalledWith(expect.stringContaining("Could not save the result")));
  // ... so the pane stays put with the verdict still in hand - closing
  // here would destroy it with no way back.
  expect(screen.getByText("Case 2 of 2")).toBeInTheDocument();
  expect(onClose).not.toHaveBeenCalled();
  expect(s.saved).toHaveLength(0);
  expect(s.counted, "nothing on disk, nothing counted").toEqual([]);
});

test("Close keeps a verdict marked on the case in front of you", async () => {
  const s = mockSession();
  renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  // Marked but never saved - the buttons show it as chosen, so dropping
  // it silently would contradict what is on screen.
  fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
  fireEvent.click(screen.getByRole("button", { name: /Close/ }));

  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases.map((c) => [c.case_id, c.verdict])).toEqual([[1, "Blocked"]]);
});

test("the remembered browser is used on the next run without picking it again", async () => {
  localStorage.setItem("tcm-v2-autorun-browser", "chrome");
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["chrome"]));
});

test("a stored browser the picker cannot show falls back to Edge on screen and in the launch", async () => {
  localStorage.setItem("tcm-v2-autorun-browser", "netscape");
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  // A blank trigger with Rust quietly starting Edge would have the screen
  // and the run disagreeing about what was tested.
  expect(await screen.findByRole("combobox", { name: "Browser to run in" })).toHaveTextContent(
    "Microsoft Edge",
  );
  fireEvent.click(screen.getByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["edge"]));
});

test("a failed action offers the screenshot taken when it failed", async () => {
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS };
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_step")
      return { outcomes: [
        { ok: true, detail: "loaded https://app.example/" },
        { ok: false, detail: 'waited 15000ms: button "Save" not found', screenshot: "shot-1-000001.jpg" },
      ], tab: null };
    if (cmd === "auto_run_shot") {
      expect((args as { name: string }).name).toBe("shot-1-000001.jpg");
      return "data:image/jpeg;base64,AAAA";
    }
    return null;
  });
  const onClose = renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  const run = await screen.findByRole("button", { name: "Run step 1" });
  await waitFor(() => expect(run).toBeEnabled());
  fireEvent.click(run);

  expect(await screen.findByText(/button "Save" not found/)).toBeInTheDocument();
  // Only the failed action has one, and its name says which action.
  expect(screen.getAllByRole("button", { name: /^Screenshot/ })).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Screenshot for action 2" }));
  const img = await screen.findByRole("img", { name: "Screenshot of the failed action" });
  expect(img).toHaveAttribute("src", "data:image/jpeg;base64,AAAA");

  // The preview is a Modal nested inside the run pane's own Modal. Escape
  // must close only the preview - not the whole run underneath it.
  fireEvent.keyDown(window, { key: "Escape" });
  expect(screen.queryByRole("img", { name: "Screenshot of the failed action" })).not.toBeInTheDocument();
  expect(onClose).not.toHaveBeenCalled();
});

test("a step that ran in another tab says which, and one in main says nothing", async () => {
  const steps = [
    { step_number: 1, actions: [{ kind: "check_text", value: "ok" }] },
    { step_number: 2, actions: [{ kind: "check_text", value: "ok" }] },
  ];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps };
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_step") {
      const n = (args as { step: { step_number: number } }).step.step_number;
      return { outcomes: [{ ok: true, detail: "ok" }], tab: n === 1 ? "report" : null };
    }
    return null;
  });
  renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  const one = await screen.findByRole("button", { name: "Run step 1" });
  await waitFor(() => expect(one).toBeEnabled());
  fireEvent.click(one);
  expect(await screen.findByText("in tab report")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Run step 2" }));
  await waitFor(() => expect(screen.getAllByText("ok")).toHaveLength(2));
  expect(screen.getAllByText(/^in tab /)).toHaveLength(1);
});

test("a second Save while the first is still writing does not write twice", async () => {
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));

  // `new_run_id` is millisecond-resolution, so two writes a few ms apart
  // can land on one filename - and the shorter record list would win.
  const saveBtn = screen.getByRole("button", { name: /Save result/ });
  fireEvent.click(saveBtn);
  fireEvent.click(saveBtn);

  await waitFor(() => expect(s.saved).toHaveLength(1));
  // Settle any second write that a broken guard would have let through.
  await waitFor(() => expect(s.saved).toHaveLength(1));
});

/** A session whose scripts name accounts, recording every sign-in asked for. */
function mockSignIn(scripts: Record<number, unknown>, outcome: (key: string, nth: number) => unknown) {
  const asked: { organization: string; project: string; accountKey: string }[] = [];
  const forgotten: string[] = [];
  const stepped: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") return scripts[(args as { caseId: number }).caseId] ?? null;
    if (cmd === "auto_run_sign_in") {
      const a = args as { organization: string; project: string; accountKey: string };
      asked.push(a);
      return outcome(a.accountKey, asked.length);
    }
    if (cmd === "auto_run_forget_session") {
      forgotten.push((args as { accountKey: string }).accountKey);
      return null;
    }
    if (cmd === "auto_run_step") {
      stepped.push(args);
      return { outcomes: [{ ok: true, detail: "ok" }], tab: null };
    }
    if (cmd === "auto_run_new_id") return "run-1";
    return null;
  });
  return { asked, forgotten, stepped };
}

const OK = { ok: true, detail: "signed in as HR Admin from a saved session", used_saved_session: true, steps: [] };

test("a case that names an account is signed in once the browser opens", async () => {
  const s = mockSignIn({ 1: { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" } }, () => OK);
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  // The case too: the app reads its script to guard the browser before the sign-in.
  expect(s.asked).toEqual([{ organization: "acme", project: "Web", accountKey: "hr.admin", caseId: 1, environment: "" }]);
});

test("a case with no account signs nobody in", async () => {
  const s = mockSignIn({ 1: { case_id: 1, title: "s", steps: STEPS } }, () => OK);
  renderPane([{ id: 1, title: "Public page" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(await screen.findByRole("button", { name: /Run step 1/ }));
  await waitFor(() => expect(s.stepped).toHaveLength(1));
  expect(s.asked).toEqual([]);
});

test("the next case signs its own account into its own fresh browser", async () => {
  const s = mockSignIn(
    {
      1: { case_id: 1, title: "a", steps: STEPS, account: "employee" },
      2: { case_id: 2, title: "b", steps: STEPS, account: "supervisor" },
    },
    (key) => ({ ...OK, detail: `signed in as ${key}` }),
  );
  renderPane([{ id: 1, title: "Submit" }, { id: 2, title: "Approve" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("signed in as employee")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  expect(await screen.findByText("signed in as supervisor")).toBeInTheDocument();
  expect(s.asked.map((a) => a.accountKey)).toEqual(["employee", "supervisor"]);
});

test("a sign-in that fails is shown with its steps, and the steps can still be run", async () => {
  const failed = {
    ok: false,
    detail: "sign-in stopped at step 3: button \"Login\" not found",
    used_saved_session: false,
    steps: [{ ok: true, detail: "loaded https://hr.example.internal/" }, { ok: false, detail: "button \"Login\" not found" }],
  };
  const s = mockSignIn({ 1: { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" } }, (_k, nth) => (nth === 1 ? failed : OK));
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText(/sign-in stopped at step 3/)).toBeInTheDocument();
  expect(screen.getByText("loaded https://hr.example.internal/")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeEnabled();

  fireEvent.click(screen.getByRole("button", { name: "Sign in again" }));
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(s.forgotten).toEqual(["hr.admin"]);
  expect(s.asked).toHaveLength(2);
});

// The case too: the app reads its script on this machine to decide whether
// the browser must stop the page's saves (Must not save).
test("a step is sent with the project and the case it belongs to", async () => {
  const s = mockSignIn({ 1: { case_id: 1, title: "s", steps: STEPS } }, () => OK);
  renderPane([{ id: 1, title: "Public page" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(await screen.findByRole("button", { name: /Run step 1/ }));
  await waitFor(() =>
    expect(s.stepped).toEqual([{ organization: "acme", project: "Web", caseId: 1, step: STEPS[0], dbReadAccess: true, environment: "" }]),
  );
});

test("a verdict waits for the case's own sign-in to finish; Close stays available regardless", async () => {
  let resolveSignIn: (out: unknown) => void = () => {};
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
    if (cmd === "auto_run_sign_in") {
      // Never resolves until the test says so - the Rust side takes one
      // SESSION mutex per browser, so this stands in for a slow sign-in
      // without the test racing real IPC timing.
      return new Promise((resolve) => {
        resolveSignIn = resolve;
      });
    }
    if (cmd === "auto_run_new_id") return "run-1";
    return null;
  });
  renderPane([{ id: 1, title: "Leave request" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await screen.findByText("Signing in as hr.admin");

  // A verdict can be picked while the sign-in is still running - only
  // banking it is blocked.
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  expect(screen.getByRole("button", { name: /Save result/ })).toBeDisabled();
  // Walking away from a slow sign-in must still work: the Rust-side mutex
  // makes it safe, and a person must never be stuck waiting on it.
  expect(screen.getByRole("button", { name: /Close/ })).toBeEnabled();

  await act(async () => {
    resolveSignIn({ ok: true, detail: "signed in as HR Admin from a saved session", used_saved_session: true, steps: [] });
    await Promise.resolve();
  });
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Save result/ })).toBeEnabled();
});

test("closing while a sign-in is in flight does not break when the result lands afterward", async () => {
  let resolveSignIn: (out: unknown) => void = () => {};
  const consoleError = vi.spyOn(console, "error").mockImplementation(() => {});
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
    if (cmd === "auto_run_sign_in") {
      return new Promise((resolve) => {
        resolveSignIn = resolve;
      });
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") return null;
    return null;
  });
  const onClose = renderPane([{ id: 1, title: "Leave request" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await screen.findByText("Signing in as hr.admin");

  fireEvent.click(screen.getByRole("button", { name: /Close/ }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());

  // The sign-in was still in flight when Close was pressed (the Rust mutex
  // queued the browser close behind it) - its result landing afterward
  // must not throw or update state outside of React's control.
  await act(async () => {
    resolveSignIn({ ok: true, detail: "signed in as HR Admin from a saved session", used_saved_session: true, steps: [] });
    await Promise.resolve();
  });
  expect(consoleError).not.toHaveBeenCalled();
});

test("the verdict row is the shared picker: one labelled group of three toggles", async () => {
  mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  const group = await screen.findByRole("group", { name: "Your verdict" });
  const buttons = within(group).getAllByRole("button");
  expect(buttons.map((b) => b.textContent)).toEqual(["Passed", "Failed", "Blocked"]);
  for (const b of buttons) expect(b).toHaveAttribute("aria-pressed", "false");

  fireEvent.click(within(group).getByRole("button", { name: "Failed" }));
  expect(within(group).getByRole("button", { name: "Failed" })).toHaveAttribute("aria-pressed", "true");
  expect(within(group).getByRole("button", { name: "Passed" })).toHaveAttribute("aria-pressed", "false");
});

test("the verdict group is named once, by its visible label", async () => {
  mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);

  const group = await screen.findByRole("group", { name: "Your verdict" });
  // Named BY the visible "Your verdict" text (aria-labelledby), not by an
  // aria-label repeating it - otherwise a screen reader reads it twice.
  expect(group).not.toHaveAttribute("aria-label");
  const labelId = group.getAttribute("aria-labelledby");
  expect(labelId).toBeTruthy();
  expect(document.getElementById(labelId!)).toHaveTextContent("Your verdict");
});

/// The quirks' evidence is counted from a supervised run exactly once,
/// right after the run is on disk (a failed save counts nothing - see the
/// failed-write test above).
test("a saved run is counted toward the project's quirks once", async () => {
  const s = mockSession();
  const onClose = renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(await screen.findByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(s.saved).toHaveLength(1);
  expect(s.counted).toEqual([{ organization: "acme", project: "Web", runId: "run-1" }]);
});

/** A session whose one case has preconditions, answering the check with
 * `answer`. Records the checks and sign-ins asked. */
function mockPreconditions(answer: { blocked: string | null; notice: string | null; built?: string[] }) {
  const checked: unknown[] = [];
  const asked: unknown[] = [];
  const saved: { cases: Record<string, unknown>[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script")
      return {
        case_id: 1,
        title: "s",
        steps: STEPS,
        account: "hr.admin",
        preconditions: [{ flow: "pms-performance-cycle", stage: "publish", value: 274 }],
      };
    if (cmd === "auto_run_check_preconditions") {
      checked.push(args);
      return answer;
    }
    if (cmd === "auto_run_sign_in") {
      asked.push(args);
      return OK;
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") {
      saved.push((args as { run: { cases: Record<string, unknown>[] } }).run);
      return null;
    }
    return null;
  });
  return { checked, asked, saved };
}

const NOT_MET = "precondition not met: Publish for 274 (Performance cycle wizard)";

test("a case whose precondition is not met is Blocked before its sign-in and runs no step", async () => {
  const s = mockPreconditions({ blocked: NOT_MET, notice: null });
  renderPane([{ id: 1, title: "Open a published cycle" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));

  expect(await screen.findByText(`Blocked before step 1: ${NOT_MET}`)).toBeInTheDocument();
  expect(s.checked).toEqual([{ organization: "acme", project: "Web", caseId: 1, dbReadAccess: true, environment: "" }]);
  expect(s.asked).toEqual([]);
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeDisabled();

  // The verdict is still the person's; the record carries the reason.
  fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases[0]).toMatchObject({ verdict: "Blocked", proposed: "Blocked", reason: NOT_MET });
});

test("a case whose preconditions are met signs in as usual", async () => {
  const s = mockPreconditions({ blocked: null, notice: null });
  renderPane([{ id: 1, title: "Open a published cycle" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));

  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(s.checked).toHaveLength(1);
  expect(s.asked).toHaveLength(1);
  expect(screen.queryByText(/Blocked before step 1/)).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeEnabled();
});

test("a case with no preconditions is never checked", async () => {
  const seen: string[] = [];
  mockIPC((cmd) => {
    seen.push(cmd);
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
    if (cmd === "auto_run_sign_in") return OK;
    return null;
  });
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(seen).not.toContain("auto_run_check_preconditions");
});

const NOT_CHECKED = "preconditions were not checked: the Database Access module is off in Settings";

test("with the Database Access module off the case says its preconditions were not checked and carries on", async () => {
  // The Database Access module being on is what lets a database precondition be checked.
  setModulesForTest(["auto_run"]);
  const s = mockPreconditions({ blocked: null, notice: NOT_CHECKED });
  renderPane([{ id: 1, title: "Open a published cycle" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));

  const notice = await screen.findByText(NOT_CHECKED);
  expect(notice).toHaveClass("text-warning");
  expect(s.checked).toEqual([{ organization: "acme", project: "Web", caseId: 1, dbReadAccess: false, environment: "" }]);
  // Not a block: the case signs in and its steps can run.
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(s.asked).toHaveLength(1);
  expect(screen.queryByText(/Blocked before step 1/)).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeEnabled();

  // The record carries it, as an unattended run's does.
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases[0]).toMatchObject({ verdict: "Passed", notice: NOT_CHECKED });
  expect(s.saved[0].cases[0]).not.toHaveProperty("proposed");
});


test("what the start built is said in the pane and kept on the saved case", async () => {
  const s = mockPreconditions({ blocked: null, notice: null, built: ["Rating scale", "Grade band"] });
  renderPane([{ id: 1, title: "Open a published cycle" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));

  const line = await screen.findByText("Built before the run: Rating scale, Grade band");
  expect(line).not.toHaveClass("text-warning");
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases[0]).toMatchObject({ built: ["Rating scale", "Grade band"] });
});

test("a case Blocked after a build still says what was built", async () => {
  const s = mockPreconditions({ blocked: NOT_MET, notice: null, built: ["Rating scale"] });
  renderPane([{ id: 1, title: "Open a published cycle" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));

  expect(await screen.findByText("Built before the run: Rating scale")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases[0]).toMatchObject({ proposed: "Blocked", built: ["Rating scale"] });
});

test("a start that built nothing says nothing and saves no list", async () => {
  const s = mockPreconditions({ blocked: null, notice: null, built: [] });
  renderPane([{ id: 1, title: "Open a published cycle" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(screen.queryByText(/Built before the run/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(s.saved).toHaveLength(1));
  expect(s.saved[0].cases[0]).not.toHaveProperty("built");
});

test.each([
  ["needed records", { needs_records: [{ setup: "Rating scale", why: "the scale" }], steps: STEPS }],
  [
    "a shared fixture",
    { steps: [{ step_number: 1, actions: [{ kind: "check_text", value: "{{fixture.shared.cycle_id}}" }] }] },
  ],
  [
    "a shared fixture written with spaces",
    { steps: [{ step_number: 1, actions: [{ kind: "check_text", value: "{{ fixture.shared.cycle_id }}" }] }] },
  ],
])("a case with only %s is prepared before its sign-in, so its data can be built", async (_what, script) => {
  const seen: string[] = [];
  mockIPC((cmd) => {
    seen.push(cmd);
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", account: "hr.admin", ...script };
    if (cmd === "auto_run_check_preconditions") return { blocked: null, notice: null, built: ["Rating scale"] };
    if (cmd === "auto_run_sign_in") return OK;
    return null;
  });
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("signed in as HR Admin from a saved session")).toBeInTheDocument();
  expect(seen).toContain("auto_run_check_preconditions");
  expect(screen.getByText("Built before the run: Rating scale")).toBeInTheDocument();
});

/** A case with preconditions whose start answers only when `answer` is
 * called, or fails with `reject`. */
function mockHeldStart() {
  const asked: unknown[] = [];
  const seen: string[] = [];
  const saved: { cases: Record<string, unknown>[] }[] = [];
  let answer: (v: unknown) => void = () => {};
  let reject: (e: unknown) => void = () => {};
  mockIPC((cmd, args) => {
    seen.push(cmd);
    if (cmd === "auto_run_load_script") {
      const id = (args as { caseId: number }).caseId;
      return id === 1
        ? { case_id: 1, title: "s", steps: STEPS, account: "hr.admin", preconditions: [{ flow: "f", stage: "s", value: 1 }] }
        : { case_id: id, title: "s", steps: STEPS, account: "hr.admin" };
    }
    if (cmd === "auto_run_check_preconditions")
      return new Promise((ok, no) => {
        answer = ok;
        reject = no;
      });
    if (cmd === "auto_run_sign_in") {
      asked.push(args);
      return OK;
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") {
      saved.push((args as { run: { cases: Record<string, unknown>[] } }).run);
      return null;
    }
    return null;
  });
  return {
    asked,
    seen,
    saved,
    checking: () => screen.findByText("Checking and preparing the data this case needs"),
    answer: (v: unknown) => act(async () => answer(v)),
    reject: (e: unknown) => act(async () => reject(e)),
  };
}

const TWO = [
  { id: 1, title: "Open a published cycle" },
  { id: 2, title: "Leave request" },
];
const STOPPED_START = { blocked: null, notice: null, stopped: true };

test("Save waits while the start is checking and preparing", async () => {
  const s = mockHeldStart();
  renderPane(TWO);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await s.checking();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  expect(screen.getByRole("button", { name: /Save and next case/ })).toBeDisabled();
  await s.answer({ blocked: null, notice: null });
  await waitFor(() => expect(screen.getByRole("button", { name: /Save and next case/ })).toBeEnabled());
});

test("a stopped start is not Blocked, signs nobody in and never lands on the next case", async () => {
  const s = mockHeldStart();
  renderPane(TWO);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await s.checking();
  await s.answer({ ...STOPPED_START, built: ["Rating scale"] });
  expect(screen.queryByText("Checking and preparing the data this case needs")).not.toBeInTheDocument();
  expect(screen.queryByText(/Blocked before step 1/)).not.toBeInTheDocument();
  expect(s.asked).toEqual([]);

  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  expect(await screen.findByText("Case 2 of 2")).toBeInTheDocument();
  expect(screen.queryByText(/Blocked before step 1/)).not.toBeInTheDocument();
  expect(screen.queryByText(/Built before the run/)).not.toBeInTheDocument();
});

test("closing while the start is checking saves no Blocked, and a late answer is dropped", async () => {
  const s = mockHeldStart();
  const onClose = renderPane(TWO);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await s.checking();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(s.saved[0].cases[0]).not.toHaveProperty("proposed");
  expect(s.saved[0].cases[0]).not.toHaveProperty("reason");

  // The pane is left mounted here: the answer to the start it closed on.
  await s.answer({ blocked: NOT_MET, notice: null });
  expect(screen.queryByText(/Blocked before step 1/)).not.toBeInTheDocument();
  expect(s.asked).toEqual([]);
});

test("a start refused because the last one is still preparing is not Blocked, and can be started again", async () => {
  const s = mockHeldStart();
  renderPane(TWO);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await s.checking();
  await s.reject("the last case is still being prepared - wait a moment and start again");
  expect(await screen.findByRole("button", { name: "Open browser" })).toBeInTheDocument();
  expect(screen.queryByText(/Blocked before step 1/)).not.toBeInTheDocument();
  expect(s.seen).toContain("auto_run_close_browser");
  expect(s.asked).toEqual([]);
});

const NO_GUARD = "the no-save guard could not be set up: Fetch.enable was refused";

test("a guard that cannot start at the sign-in Blocks the case, and is no failed sign-in", async () => {
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin", no_save: true };
    if (cmd === "auto_run_sign_in") throw NO_GUARD;
    if (cmd === "auto_run_new_id") return "run-1";
    return null;
  });
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText(`Blocked before step 1: ${NO_GUARD}`)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Sign in again" })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeDisabled();
});

test("a no-save case whose guard cannot start is Blocked with the sentence, as an unattended run records it", async () => {
  const saved: { cases: Record<string, unknown>[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, no_save: true };
    if (cmd === "auto_run_step") throw NO_GUARD;
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") {
      saved.push((args as { run: { cases: Record<string, unknown>[] } }).run);
      return null;
    }
    return null;
  });
  renderPane([{ id: 1, title: "Read a shared draft" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  fireEvent.click(await screen.findByRole("button", { name: /Run step 1/ }));

  expect(await screen.findByText(`Blocked before step 1: ${NO_GUARD}`)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeDisabled();

  fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(saved).toHaveLength(1));
  expect(saved[0].cases[0]).toMatchObject({ verdict: "Blocked", proposed: "Blocked", reason: NO_GUARD });
});

// ---- Replay to step N, started from Past runs or the review ----

const THREE = [1, 2, 3].map((n) => ({ step_number: n, actions: [{ kind: "click", target: `Button ${n}` }] }));

/** A pane opened to replay case 1. The replay command waits for `finish`
 * with what it answers, so a test can look at the pane mid-replay. */
function mockReplay(opts: { account?: string } = {}) {
  const calls: { cmd: string; args: unknown }[] = [];
  let finish: (answer: unknown) => void = () => {};
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "auto_run_load_script") {
        return { case_id: 1, title: "s", steps: THREE, ...(opts.account ? { account: opts.account } : {}) };
      }
      if (cmd === "auto_run_replay_to_step") return new Promise((resolve) => (finish = resolve));
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    named: (cmd: string) => calls.filter((c) => c.cmd === cmd),
    /** The answer, with no step outside main unless it names `tabs`. */
    finish: (answer: object) =>
      act(async () => {
        finish({ tabs: [], ...answer });
      }),
  };
}

function renderReplay(step: number) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <RunPane
        org="acme"
        project="Web"
        pbiId={42}
        cases={[{ id: 1, title: "Valid login" }]}
        replayTo={step}
        onClose={vi.fn()}
      />
    </QueryClientProvider>,
  );
}

const READY = {
  end: { kind: "ready", detail: { case_id: 1, step: 3, notice: null } },
  sentence: "replayed case 1 to step 3 - the browser is on the page before step 3 runs",
};

/** The row of step `n` in the pane's step list. */
async function stepRow(n: number) {
  return (await screen.findByRole("button", { name: `Run step ${n}` })).closest("li")!;
}

test("a pane opened for a replay starts it at once, for that case and step, without Open browser", async () => {
  const r = mockReplay();
  renderReplay(3);

  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));
  expect(r.named("auto_run_replay_to_step")[0].args).toEqual({
    organization: "acme",
    project: "Web",
    caseId: 1,
    step: 3,
    dbReadAccess: true,
    environment: "",
  });
  // The replay opens the browser itself.
  expect(r.named("auto_run_open_browser")).toHaveLength(0);
});

test("the replay is told the Database Access module is off", async () => {
  // The Database Access module being on is what lets a database precondition be checked.
  setModulesForTest(["auto_run"]);
  const r = mockReplay();
  renderReplay(2);

  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));
  expect((r.named("auto_run_replay_to_step")[0].args as { dbReadAccess: boolean }).dbReadAccess).toBe(false);
});

test("the pane says which step the replay is on, from its progress", async () => {
  const r = mockReplay();
  renderReplay(3);
  // Progress is said once the replay has started.
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("autorun-replay-progress", { case_id: 1, step: 1, of: 2 });
  });
  expect(await screen.findByText("replaying step 1 of 2")).toBeInTheDocument();

  // Another case's replay is not this pane's.
  await act(async () => {
    await emit("autorun-replay-progress", { case_id: 9, step: 7, of: 8 });
  });
  expect(screen.queryByText("replaying step 7 of 8")).not.toBeInTheDocument();

  await act(async () => {
    await emit("autorun-replay-progress", { case_id: 1, step: 2, of: 2 });
  });
  expect(await screen.findByText("replaying step 2 of 2")).toBeInTheDocument();
});

test("Stop replay asks the replay to stop", async () => {
  const r = mockReplay();
  renderReplay(3);

  fireEvent.click(await screen.findByRole("button", { name: "Stop replay" }));
  await waitFor(() => expect(r.named("auto_run_stop_replay")).toHaveLength(1));

  // Gone once the replay has answered.
  await r.finish({ end: { kind: "stopped", detail: { step: 2 } }, sentence: "the replay was stopped at step 2" });
  expect(await screen.findByText("the replay was stopped at step 2")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Stop replay" })).not.toBeInTheDocument();
});

test.each([
  [READY, "text-success"],
  [
    {
      end: { kind: "stopped_at", detail: { phase: "step", step: 2, why: 'button "Save" not found', outcomes: [] } },
      sentence: 'replay stopped at step 2: button "Save" not found',
    },
    "text-danger",
  ],
  [{ end: { kind: "stopped", detail: { step: 2 } }, sentence: "the replay was stopped at step 2" }, "text-muted"],
  [
    {
      end: { kind: "browser_gone", detail: { step: 1, why: null, outcomes: [] } },
      sentence: "replay stopped at step 1: the Auto Test browser closed before the step finished",
    },
    "text-warning",
  ],
  [
    { end: { kind: "refused", detail: "case 1 has no saved script" }, sentence: "case 1 has no saved script" },
    "text-warning",
  ],
  [
    {
      end: { kind: "blocked", detail: "precondition not met: Publish for 274" },
      sentence: "precondition not met: Publish for 274",
    },
    "text-warning",
  ],
])("the replay's answer is shown as its own sentence (%#)", async (answer, tone) => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish(answer);
  expect(await screen.findByText(answer.sentence)).toHaveClass(tone);
});

test("a replay whose browser closed under it says why and leaves the pane with no browser", async () => {
  const r = mockReplay({ account: "hr.admin" });
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));
  const sentence =
    "replay stopped at step 1: the Auto Test browser closed before the step finished (its window was closed, or it stopped answering), so the app let it go - replay again and a new browser opens";
  await r.finish({ end: { kind: "browser_gone", detail: { step: 1, why: null, outcomes: [] } }, sentence });
  expect(await screen.findByText(sentence)).toBeInTheDocument();
  // The app let that browser go: the pane offers to open one, and never
  // signs in over a browser that is not there.
  expect(await screen.findByRole("button", { name: "Open browser" })).toBeInTheDocument();
  expect(r.named("auto_run_sign_in")).toHaveLength(0);
});

test("after a replay to step 3, steps 1 and 2 are marked and step 3 is next, with no second sign-in", async () => {
  const r = mockReplay({ account: "hr.admin" });
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish(READY);

  for (const n of [1, 2]) expect(within(await stepRow(n)).getByText("replayed")).toBeInTheDocument();
  const next = await stepRow(3);
  expect(within(next).queryByText("replayed")).not.toBeInTheDocument();
  expect(next).toHaveAttribute("aria-current", "step");
  expect(within(next).getByRole("button", { name: "Run step 3" })).toBeEnabled();

  // The replay signed the case in: the pane shows its browser as open and
  // does not sign in over it.
  expect(screen.queryByRole("button", { name: "Open browser" })).not.toBeInTheDocument();
  await act(async () => {});
  expect(r.named("auto_run_sign_in")).toHaveLength(0);
  expect(r.named("auto_run_check_preconditions")).toHaveLength(0);
});

test("a replayed step that ran in another tab says which tab, as a live step does", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish({ ...READY, tabs: [{ step: 2, tab: "report" }] });

  const second = await stepRow(2);
  expect(within(second).getByText("replayed")).toBeInTheDocument();
  expect(within(second).getByText("in tab report")).toBeInTheDocument();
  expect(within(await stepRow(1)).queryByText(/^in tab /)).not.toBeInTheDocument();
  expect(screen.getAllByText(/^in tab /)).toHaveLength(1);
});

test("a replay that is ready with a notice shows the notice", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish({
    end: {
      kind: "ready",
      detail: { case_id: 1, step: 3, notice: "preconditions not checked: the Database Access module is off" },
    },
    sentence: READY.sentence,
  });
  expect(await screen.findByText("preconditions not checked: the Database Access module is off")).toBeInTheDocument();
});

test("a replay that built data says what it built", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish({ ...READY, built: ["Rating scale"] });
  expect(await screen.findByText("Built before the run: Rating scale")).toBeInTheDocument();
});

test("a replay stopped at step 2 marks step 1, shows step 2's outcomes as failed, and leaves step 2 to run", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish({
    end: {
      kind: "stopped_at",
      detail: {
        phase: "step",
        step: 2,
        why: 'button "Save" not found',
        outcomes: [
          { ok: true, detail: "clicked Edit" },
          { ok: false, detail: 'button "Save" not found', screenshot: "shot-1-2.png" },
        ],
      },
    },
    sentence: 'replay stopped at step 2: button "Save" not found',
  });

  expect(within(await stepRow(1)).getByText("replayed")).toBeInTheDocument();
  const failed = await stepRow(2);
  expect(within(failed).queryByText("replayed")).not.toBeInTheDocument();
  expect(within(failed).getByText(/^button "Save" not found/)).toHaveClass("text-danger");
  expect(within(failed).getByRole("button", { name: "Screenshot for action 2" })).toBeInTheDocument();
  expect(within(failed).getByRole("button", { name: "Run step 2" })).toBeEnabled();
  expect(within(await stepRow(3)).queryByText("replayed")).not.toBeInTheDocument();
});

test("a replay whose browser would not open says so and offers Open browser", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: THREE };
      if (cmd === "auto_run_replay_to_step") return Promise.reject("Edge could not be started");
      return null;
    },
    { shouldMockEvents: true },
  );
  const error = vi.spyOn(toast, "error");
  renderReplay(3);

  await waitFor(() => expect(error).toHaveBeenCalledWith("Could not open the browser: Edge could not be started"));
  expect(await screen.findByRole("button", { name: "Open browser" })).toBeEnabled();
  expect(screen.queryByRole("button", { name: "Stop replay" })).not.toBeInTheDocument();
});

test("the first progress is heard: the pane listens before the replay starts", async () => {
  const { emit } = await import("@tauri-apps/api/event");
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: THREE };
      if (cmd === "auto_run_replay_to_step") {
        // Said the moment the replay begins, before anything else happens.
        void emit("autorun-replay-progress", { case_id: 1, step: 1, of: 2 });
        return new Promise(() => {});
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  renderReplay(3);

  expect(await screen.findByText("replaying step 1 of 2")).toBeInTheDocument();
});

test("saving after a replay keeps each replayed step with one outcome, never an empty step", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));
  await r.finish(READY);
  await stepRow(3);

  fireEvent.click(screen.getByRole("button", { name: "Failed" }));
  await pressSave(/Save result/);

  await waitFor(() => expect(r.named("auto_run_save_run")).toHaveLength(1));
  const run = (r.named("auto_run_save_run")[0].args as {
    run: { cases: { steps: { step_number: number; outcomes: unknown[] }[] }[] };
  }).run;
  expect(run.cases[0].steps).toEqual([
    { step_number: 1, outcomes: [{ ok: true, detail: "replayed before healing" }] },
    { step_number: 2, outcomes: [{ ok: true, detail: "replayed before healing" }] },
    { step_number: 3, outcomes: [] },
  ]);
});

/** The steps the pane hands to `auto_run_save_run`, after Failed and Save. */
async function saveFailed(r: ReturnType<typeof mockReplay>) {
  fireEvent.click(screen.getByRole("button", { name: "Failed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(r.named("auto_run_save_run")).toHaveLength(1));
  return (r.named("auto_run_save_run")[0].args as {
    run: { cases: { proposed?: string; reason?: string; steps: { step_number: number; outcomes: unknown[] }[] }[] };
  }).run.cases[0];
}

test("a replay stopped while signing in keeps its outcomes under the sign-in, never step 1", async () => {
  const r = mockReplay({ account: "hr.admin" });
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  const failed = { ok: false, detail: "nothing matched #go", screenshot: "shot-1-0.png" };
  await r.finish({
    end: { kind: "stopped_at", detail: { phase: "sign_in", step: 1, why: "nothing matched #go", outcomes: [failed] } },
    sentence: "replay stopped while signing in: nothing matched #go",
  });
  expect(await screen.findByText("replay stopped while signing in: nothing matched #go")).toHaveClass("text-danger");
  // The sign-in box says it, with the way to try again.
  expect(screen.getByRole("button", { name: "Sign in again" })).toBeInTheDocument();
  expect(within(await stepRow(1)).queryByText(/nothing matched/)).not.toBeInTheDocument();

  const saved = await saveFailed(r);
  expect(saved.steps).toEqual([
    { step_number: 0, outcomes: [failed] },
    { step_number: 1, outcomes: [] },
    { step_number: 2, outcomes: [] },
    { step_number: 3, outcomes: [] },
  ]);
});

test("a replay stopped going to the area keeps its outcomes under the module step", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  const failed = { ok: false, detail: "the Leave link never appeared" };
  await r.finish({
    end: { kind: "stopped_at", detail: { phase: "area", step: 1, why: failed.detail, outcomes: [failed] } },
    sentence: "replay stopped while going to the case's area: the Leave link never appeared",
  });
  await screen.findByText("replay stopped while going to the case's area: the Leave link never appeared");
  expect(screen.getByText("Going to the area").closest("li")).toHaveTextContent("the Leave link never appeared");

  const saved = await saveFailed(r);
  expect(saved.steps[0]).toEqual({ step_number: -1, outcomes: [failed] });
  expect(saved.steps.find((s) => s.step_number === 1)?.outcomes).toEqual([]);
});

test("a replay blocked by a precondition blocks the case, as a watched start does", async () => {
  const r = mockReplay({ account: "hr.admin" });
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish({
    end: { kind: "blocked", detail: "precondition not met: Publish for 274" },
    sentence: "precondition not met: Publish for 274",
  });
  expect(await screen.findByText("Blocked before step 1: precondition not met: Publish for 274")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Run step 1" })).toBeDisabled();

  const saved = await saveFailed(r);
  expect(saved.proposed).toBe("Blocked");
  expect(saved.reason).toBe("precondition not met: Publish for 274");
  expect(r.named("auto_run_sign_in")).toHaveLength(0);
});

test("a refused replay leaves the shared browser alone: closing the pane neither stops nor closes it", async () => {
  const r = mockReplay();
  const onClose = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunPane org="acme" project="Web" pbiId={42} cases={[{ id: 1, title: "Valid login" }]} replayTo={3} onClose={onClose} />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  await r.finish({
    end: { kind: "refused", detail: "a replay is already running - wait for it to finish" },
    sentence: "a replay is already running - wait for it to finish",
  });
  await screen.findByText("a replay is already running - wait for it to finish");

  fireEvent.click(screen.getByRole("button", { name: /Close/ }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(r.named("auto_run_close_browser")).toHaveLength(0);
  expect(r.named("auto_run_stop_replay")).toHaveLength(0);
});

test("a pane closed while its replay goes stops the replay and closes no browser", async () => {
  const r = mockReplay();
  const view = renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));

  view.unmount();
  await waitFor(() => expect(r.named("auto_run_stop_replay")).toHaveLength(1));
  expect(r.named("auto_run_close_browser")).toHaveLength(0);
});

test("a browser another replay opened is shown as open, and never opened again", async () => {
  const calls: string[] = [];
  mockIPC(
    (cmd) => {
      calls.push(cmd);
      if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS };
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([{ id: 1, title: "Valid login" }]);
  expect(await screen.findByRole("button", { name: "Open browser" })).toBeInTheDocument();

  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("autorun-session-changed", { opened: true, account: null });
  });
  expect(await screen.findByRole("button", { name: "Run step 1" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Open browser" })).not.toBeInTheDocument();
  expect(calls).not.toContain("auto_run_open_browser");
});

test("a browser the app let go is no longer this pane's, and Open browser comes back", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS };
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([{ id: 1, title: "Valid login" }]);
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("autorun-session-changed", { opened: true, account: null });
  });
  expect(await screen.findByRole("button", { name: "Run step 1" })).toBeInTheDocument();
  // Release, or the app finding the browser had closed.
  await act(async () => {
    await emit("autorun-session-changed", { opened: false, account: null });
  });
  expect(await screen.findByRole("button", { name: "Open browser" })).toBeInTheDocument();
});

test("a replay whose browser closed after a failed step says both, and leaves the pane with no browser", async () => {
  const r = mockReplay();
  renderReplay(3);
  await waitFor(() => expect(r.named("auto_run_replay_to_step")).toHaveLength(1));
  const why = 'button "Save" not found';
  await r.finish({
    end: { kind: "browser_gone", detail: { step: 2, why, outcomes: [{ ok: false, detail: why }] } },
    sentence: `replay stopped at step 2: ${why}; then the Auto Test browser closed`,
  });
  expect(await screen.findByText(`replay stopped at step 2: ${why}; then the Auto Test browser closed`)).toBeInTheDocument();
  expect(await screen.findByRole("button", { name: "Open browser" })).toBeInTheDocument();
});

test("a replay that signs the browser in as another account is said, and this case signs in again before its next step", async () => {
  const order: string[] = [];
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
      if (cmd === "auto_run_sign_in") {
        order.push("sign in");
        return OK;
      }
      if (cmd === "auto_run_step") {
        order.push("step");
        return { outcomes: [{ ok: true, detail: "ok" }], tab: null };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  // The pane's own sign-in, once the browser opened.
  await waitFor(() => expect(order).toEqual(["sign in"]));
  const run = await screen.findByRole("button", { name: "Run step 1" });
  await waitFor(() => expect(run).toBeEnabled());

  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("autorun-session-changed", { opened: true, account: "clerk" });
  });
  expect(
    await screen.findByText(
      "the Auto Test browser was signed in as clerk by a replay - sign in again before the next step",
    ),
  ).toBeInTheDocument();

  fireEvent.click(run);
  await waitFor(() => expect(order).toEqual(["sign in", "sign in", "step"]));
  await waitFor(() =>
    expect(screen.queryByText(/was signed in as clerk by a replay/)).not.toBeInTheDocument(),
  );

  // Once signed in again, the next step needs no second sign-in.
  await waitFor(() => expect(run).toBeEnabled());
  fireEvent.click(run);
  await waitFor(() => expect(order).toEqual(["sign in", "sign in", "step", "step"]));
});

test("a sign-in forgotten under the pane is said, and this case signs in again before its next step", async () => {
  const order: string[] = [];
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
      if (cmd === "auto_run_sign_in") {
        order.push("sign in");
        return OK;
      }
      if (cmd === "auto_run_step") {
        order.push("step");
        return { outcomes: [{ ok: true, detail: "ok" }], tab: null };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(order).toEqual(["sign in"]));
  const run = await screen.findByRole("button", { name: "Run step 1" });
  await waitFor(() => expect(run).toBeEnabled());

  // The assistant's reset found the sign-in gone.
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("autorun-session-changed", { opened: true, account: null });
  });
  expect(
    await screen.findByText("the Auto Test browser is no longer signed in - sign in again before the next step"),
  ).toBeInTheDocument();

  fireEvent.click(run);
  await waitFor(() => expect(order).toEqual(["sign in", "sign in", "step"]));
});

/** Three cases; the plan has a reset before case 2. */
const RESET_PLAN = {
  order: [1, 2, 3],
  phases: [[1], [2, 3]],
  pauses: [
    {
      batch: 2,
      before_case_id: 2,
      set: [] as [string, string][],
      names: ["cycle published"],
      changed_by: [["cycle published", [1]]] as [string, number[]][],
    },
  ],
  counts: null,
  saved: false,
};

const RESET_CASES = [
  { id: 1, title: "Publish the cycle" },
  { id: 2, title: "Edit a draft cycle" },
  { id: 3, title: "Other" },
];

function renderPlanned(onClose = vi.fn()) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunPane org="acme" project="Web" pbiId={42} cases={RESET_CASES} plan={RESET_PLAN} onClose={onClose} />
    </QueryClientProvider>,
  );
  return onClose;
}

/** Open the browser, pass case 1 and move on: the pane pauses at the reset. */
async function reachTheReset(s: ReturnType<typeof mockSession>) {
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["edge"]));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  // The pause heading is sentence case now ("Before batch N"); the region is named by it.
  return screen.findByRole("region", { name: "Before batch 2" });
}

test("the supervised pane pauses at a reset point before the next case's browser is used", async () => {
  const s = mockSession();
  renderPlanned();
  const panel = await reachTheReset(s);

  // Case 1's browser closed, and no browser opened for case 2 yet.
  expect(s.closes.length).toBeGreaterThanOrEqual(1);
  expect(s.launched).toEqual(["edge"]);
  expect(
    within(panel).getByText('Reset: revert "cycle published" (changed by #1 Publish the cycle)'),
  ).toBeInTheDocument();
  // The panel now groups cases by area; titles without " - " fall in "Other".
  const left = within(panel).getByRole("list", { name: "Cases in Other" });
  expect(within(left).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
    "#2 Edit a draft cycle",
    "#3 Other",
  ]);
  // Nothing to mark while paused.
  expect(screen.queryByRole("button", { name: /Save and next case/ })).not.toBeInTheDocument();
  expect(s.saved).toHaveLength(0);
});

test("Continue at a reset point opens a fresh browser for the next case and the run keeps the pause", async () => {
  const s = mockSession();
  const onClose = renderPlanned();
  await reachTheReset(s);

  fireEvent.click(screen.getByRole("button", { name: "Continue the run" }));
  expect(await screen.findByText("Case 2 of 3")).toBeInTheDocument();
  await waitFor(() => expect(s.launched).toEqual(["edge", "edge"]));
  expect(screen.queryByRole("region", { name: "Before batch 2" })).not.toBeInTheDocument();

  // Case 2 and 3, then the one write.
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  expect(await screen.findByText("Case 3 of 3")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(onClose).toHaveBeenCalled());

  expect(s.saved).toHaveLength(1);
  const run = s.saved[0] as Saved & { resets?: { before_case_id: number; names: string[]; outcome: string; waited_ms: number }[] };
  expect(run.cases.map((c) => c.case_id)).toEqual([1, 2, 3]);
  expect(run.resets).toHaveLength(1);
  expect(run.resets?.[0]).toMatchObject({ before_case_id: 2, names: ["cycle published"], outcome: "continued" });
  expect(run.resets?.[0].waited_ms).toBeGreaterThanOrEqual(0);
});

test("Stop at a reset point ends the supervised run with the rest recorded as not run", async () => {
  const s = mockSession();
  const onClose = renderPlanned();
  await reachTheReset(s);

  fireEvent.click(screen.getByRole("button", { name: "Stop the run at this pause" }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());

  expect(s.launched).toEqual(["edge"]);
  expect(s.saved).toHaveLength(1);
  const run = s.saved[0] as unknown as {
    cases: { case_id: number; verdict: string; reason?: string; proposed?: string }[];
    resets?: { outcome: string }[];
  };
  expect(run.cases.map((c) => [c.case_id, c.verdict, c.reason ?? ""])).toEqual([
    [1, "Passed", ""],
    [2, "", "not run: the run stopped at a pause before Batch 2"],
    [3, "", "not run: the run stopped at a pause before Batch 2"],
  ]);
  expect(run.resets?.map((r) => r.outcome)).toEqual(["stopped"]);
});

test("without a plan the supervised pane never pauses", async () => {
  const s = mockSession();
  renderPane(RESET_CASES);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["edge"]));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  expect(await screen.findByText("Case 2 of 3")).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Before batch 2" })).not.toBeInTheDocument();
});

test("while discovery holds the browser, Open browser is off and says why", async () => {
  const s = mockSession();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunPane
        org="acme"
        project="Web"
        pbiId={42}
        cases={[{ id: 1, title: "Valid login" }]}
        onClose={vi.fn()}
        browserBlocked="Discovery is using the Auto Test browser"
      />
    </QueryClientProvider>,
  );
  const open = await screen.findByRole("button", { name: "Open browser" });
  expect(open).toBeDisabled();
  expect(open).toHaveAttribute("title", "Discovery is using the Auto Test browser");
  fireEvent.click(open);
  expect(s.launched).toEqual([]);
});

/** Two batches by a setting: Batch 1 needs it ON, Batch 2 OFF, with a
 * reset too. */
const BATCH_PLAN = {
  order: [1, 2, 3],
  phases: [[1], [2, 3]],
  pauses: [
    { batch: 1, before_case_id: 1, set: [["Approval workflow", "ON"]] as [string, string][], names: [], changed_by: [] },
    {
      batch: 2,
      before_case_id: 2,
      set: [["Approval workflow", "OFF"]] as [string, string][],
      names: ["cycle published"],
      changed_by: [["cycle published", [1]]] as [string, number[]][],
    },
  ],
  counts: null,
  saved: false,
};

test("a run whose Batch 1 needs settings starts paused, then pauses again with Set and Put back", async () => {
  const s = mockSession();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onClose = vi.fn();
  render(
    <QueryClientProvider client={qc}>
      <RunPane org="acme" project="Web" pbiId={42} cases={RESET_CASES} plan={BATCH_PLAN} onClose={onClose} />
    </QueryClientProvider>,
  );
  const first = await screen.findByRole("region", { name: "Before batch 1" });
  // Heading is sentence case now and the Set list is the "Set up" checklist.
  expect(within(first).getByRole("list", { name: "Set up" })).toHaveTextContent("Make sure Approval workflow is ON");
  expect(within(first).queryByRole("list", { name: "Put back" })).not.toBeInTheDocument();
  // The panel was re-laid out: a "Batch" label row with "1 of 2" beside
  // it, and one small tab per batch ("1 · 1 case").
  expect(screen.getByRole("status")).toHaveTextContent("1 of 2");
  const tabs = within(screen.getByRole("list", { name: "Batches" })).getAllByRole("listitem");
  expect(tabs.map((li) => li.textContent)).toEqual(["1 · 1 case", "2 · 2 cases"]);
  expect(tabs[0]).toHaveAttribute("aria-current", "step");
  expect(tabs[1]).not.toHaveAttribute("aria-current");
  expect(tabs[0]).toHaveAccessibleName("Batch 1 (1 case)");
  // Nothing opened before Continue.
  expect(s.launched).toEqual([]);

  fireEvent.click(within(first).getByRole("button", { name: "Continue the run" }));
  const panel = await reachTheResetNamed(s, "Before batch 2");
  // The "Set" list is now the "Set up" checklist.
  expect(within(panel).getByRole("list", { name: "Set up" })).toHaveTextContent("Set Approval workflow to OFF");
  expect(within(panel).getByRole("list", { name: "Put back" })).toHaveTextContent(
    'Reset: revert "cycle published" (changed by #1 Publish the cycle)',
  );
  // Re-laid out panel: the label row reads "2 of 2".
  expect(screen.getByRole("status")).toHaveTextContent("2 of 2");

  fireEvent.click(within(panel).getByRole("button", { name: "Stop the run at this pause" }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  const run = s.saved[0] as unknown as { resets?: { batch?: number; set?: [string, string][]; outcome: string }[] };
  expect(run.resets?.map((r) => [r.batch, r.set, r.outcome])).toEqual([
    [1, [["Approval workflow", "ON"]], "continued"],
    [2, [["Approval workflow", "OFF"]], "stopped"],
  ]);
});

test("Stop before Batch 1 records every case as not run and opens nothing", async () => {
  const s = mockSession();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const onClose = vi.fn();
  render(
    <QueryClientProvider client={qc}>
      <RunPane org="acme" project="Web" pbiId={42} cases={RESET_CASES} plan={BATCH_PLAN} onClose={onClose} />
    </QueryClientProvider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: "Stop the run at this pause" }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(s.launched).toEqual([]);
  const run = s.saved[0] as unknown as { cases: { case_id: number; reason?: string }[] };
  expect(run.cases.map((c) => [c.case_id, c.reason])).toEqual([
    [1, "not run: the run stopped at a pause before Batch 1"],
    [2, "not run: the run stopped at a pause before Batch 1"],
    [3, "not run: the run stopped at a pause before Batch 1"],
  ]);
});

/** Open the browser, pass case 1 and move on: the pane pauses before the
 * next batch, whose panel is named `name`. */
async function reachTheResetNamed(s: ReturnType<typeof mockSession>, name: string) {
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["edge"]));
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  return screen.findByRole("region", { name });
}

test("a clean-up step is run as the Clean-up and saved apart from the case's steps", async () => {
  const steps = [
    { step_number: 1, actions: [{ kind: "check_text", value: "ok" }] },
    { step_number: 2, actions: [{ kind: "click", selector: "#delete" }], unchecked: "tidy", cleanup: true },
  ];
  const saved: { cases: { steps: { step_number: number }[]; cleanup?: { step_number: number; outcomes: unknown[] } }[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps };
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_step") {
      const n = (args as { step: { step_number: number } }).step.step_number;
      return { outcomes: [{ ok: true, detail: n === 2 ? "deleted" : "ok" }] };
    }
    if (cmd === "auto_run_save_run") {
      saved.push((args as { run: (typeof saved)[number] }).run);
      return null;
    }
    return null;
  });
  renderPane([{ id: 1, title: "Valid login" }]);

  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("Clean-up")).toBeInTheDocument();
  expect(screen.queryByText("Step 2")).not.toBeInTheDocument();
  const tidy = screen.getByRole("button", { name: "Run clean-up" });
  await waitFor(() => expect(tidy).toBeEnabled());
  fireEvent.click(tidy);
  expect(await screen.findByText("deleted")).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(saved).toHaveLength(1));
  const c = saved[0].cases[0];
  expect(c.steps.map((s) => s.step_number)).toEqual([1]);
  expect(c.cleanup?.step_number).toBe(2);
  expect(c.cleanup?.outcomes).toEqual([{ ok: true, detail: "deleted" }]);
});

test("a case that needs a ruling is blocked before it signs in", async () => {
  const sentence =
    'needs a ruling: step 2: the case says "exactly 4 levels" but the app shows "6 levels" (data) - a person rules on it in Auto Test';
  const seen: string[] = [];
  mockIPC((cmd) => {
    seen.push(cmd);
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
    if (cmd === "auto_run_needs_ruling") return sentence;
    if (cmd === "auto_run_sign_in") return OK;
    return null;
  });
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));

  expect(await screen.findByText(`Blocked before step 1: ${sentence}`)).toBeInTheDocument();
  expect(seen).not.toContain("auto_run_sign_in");
  expect(seen).not.toContain("auto_run_check_preconditions");
  expect(screen.getByRole("button", { name: /Run step 1/ })).toBeDisabled();
});

// The panel was re-laid out: the verdict is one joined group, and the
// footer sits inside the panel.
test("the verdict group still picks Passed, Failed and Blocked, and Save follows a pick", async () => {
  mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);
  const group = await screen.findByRole("group", { name: "Your verdict" });
  const save = screen.getByRole("button", { name: /Save result/ });
  expect(save).toBeDisabled();
  for (const v of ["Passed", "Failed", "Blocked"]) {
    fireEvent.click(within(group).getByRole("button", { name: v }));
    expect(within(group).getByRole("button", { name: v })).toHaveAttribute("aria-pressed", "true");
    expect(save).toBeEnabled();
  }
  expect(within(group).getByRole("button", { name: "Passed" })).toHaveAttribute("aria-pressed", "false");
});

test("Save and next case is enabled once a verdict is picked", async () => {
  mockSession();
  renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);
  const next = await screen.findByRole("button", { name: /Save and next case/ });
  expect(next).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Blocked" }));
  expect(next).toBeEnabled();
});

test("the batch label row shows 1 of N and the current batch tab is marked current", async () => {
  mockSession();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <RunPane org="acme" project="Web" pbiId={42} cases={RESET_CASES} plan={BATCH_PLAN} onClose={vi.fn()} />
    </QueryClientProvider>,
  );
  await screen.findByRole("list", { name: "Batches" });
  const label = screen.getAllByRole("status").find((n) => /^Batch \d+ of \d+$/.test(n.textContent ?? ""));
  expect(label).toHaveTextContent("Batch 1 of 2");
  const current = within(screen.getByRole("list", { name: "Batches" }))
    .getAllByRole("listitem")
    .filter((li) => li.getAttribute("aria-current") === "step");
  expect(current.map((li) => li.textContent)).toEqual(["1 · 1 case"]);
});

// A window shorter than the panel must not push Save off-screen: the panel
// is capped to the space under the title bar (max-h-full), not 90vh.
test("the run panel is capped to the space it sits in so Save stays reachable", async () => {
  mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);
  const dialog = await screen.findByRole("dialog");
  expect(dialog.className).toContain("max-h-full");
  expect(dialog.className).not.toContain("90vh");
});

test("a switch of environment closes the pane without saving its run", async () => {
  setActiveEnvId("env-a");
  const { saved } = mockSession();
  const onClose = renderPane([{ id: 1, title: "Valid login" }]);
  await screen.findByText(/Valid login/);
  act(() => setActiveEnvId("env-b"));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  expect(saved).toEqual([]);
  localStorage.removeItem("tcm-v2-active-env");
});

test("a clean pane holds no unsaved work, and a marked verdict does", async () => {
  const s = mockSession();
  renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(s.launched).toEqual(["edge"]));
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  expect(unsavedWorkHeld()).toBe(true);
});

test("verdicts held only in memory at a pause between batches are unsaved work", async () => {
  const s = mockSession();
  renderPlanned();
  await reachTheReset(s);
  expect(s.saved).toHaveLength(0);
  expect(unsavedWorkHeld()).toBe(true);
});

// A switch can land before the window has caught up: the app is told which
// environment the pane was opened in, and refuses the rest.
test("every start names the environment the pane was opened in", async () => {
  setActiveEnvId("env-a");
  const sent: [string, unknown][] = [];
  const names = [
    "auto_run_open_browser",
    "auto_run_check_preconditions",
    "auto_run_sign_in",
    "auto_run_step",
  ];
  mockIPC((cmd, args) => {
    if (names.includes(cmd)) sent.push([cmd, (args as { environment?: string }).environment]);
    if (cmd === "auto_run_load_script") {
      return { case_id: 1, title: "s", steps: STEPS, account: "admin", preconditions: [{ sql: "select 1" }] };
    }
    if (cmd === "auto_run_check_preconditions") return { blocked: null, notice: null };
    if (cmd === "auto_run_sign_in") return { ok: true, detail: "", used_saved_session: false, steps: [] };
    if (cmd === "auto_run_step") return { outcomes: [], tab: null, page_errors_seen: 0, dialog: null };
    return null;
  });
  renderPane([{ id: 1, title: "Valid login" }]);
  await screen.findByRole("button", { name: "Open browser" });
  act(() => setActiveEnvId("env-b"));
  fireEvent.click(screen.getByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(sent.map((s) => s[0])).toContain("auto_run_sign_in"));
  fireEvent.click(await screen.findByRole("button", { name: "Run step 1" }));
  await waitFor(() => expect(sent.map((s) => s[0])).toContain("auto_run_step"));
  expect(sent).toEqual(names.map((n) => [n, "env-a"]));
});

// "Sign in again" means afresh. With the saved session not dropped, signing
// in would quietly use it: the refusal is shown and nothing is signed in.
test("a saved session that could not be dropped is said, and nothing signs in", async () => {
  const said = "The environment changed, so nothing was started. Check the environment and start again.";
  let signIns = 0;
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "hr.admin" };
    if (cmd === "auto_run_sign_in") {
      signIns += 1;
      return { ok: false, detail: "the password was refused", used_saved_session: false, steps: [] };
    }
    if (cmd === "auto_run_forget_session") throw said;
    if (cmd === "auto_run_new_id") return "run-1";
    return null;
  });
  renderPane([{ id: 1, title: "Leave request" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(await screen.findByText("the password was refused")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Sign in again" }));
  expect(await screen.findByText(said)).toBeInTheDocument();
  expect(signIns).toBe(1);
});

// An answer the pane drops must not leave it stuck, and the buttons that
// would cause one wait; Close never does.
test("Save waits while the case's start is still asking, and Close does not", async () => {
  let answer: (v: null) => void = () => {};
  mockIPC((cmd) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS };
    if (cmd === "auto_run_needs_ruling") return new Promise((resolve) => (answer = resolve));
    return null;
  });
  renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Run step 1" })).toBeDisabled());
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  expect(screen.getByRole("button", { name: /Save and next case/ })).toBeDisabled();
  expect(screen.getByRole("button", { name: /Close/ })).toBeEnabled();
  await act(async () => answer(null));
  await waitFor(() => expect(screen.getByRole("button", { name: /Save and next case/ })).toBeEnabled());
});

/** A planned run whose second browser opens only when the test says. */
function slowReopen() {
  const calls: string[] = [];
  let opens = 0;
  let opened: (v: null) => void = () => {};
  mockIPC((cmd) => {
    calls.push(cmd);
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: STEPS, account: "admin" };
    if (cmd === "auto_run_open_browser") {
      opens += 1;
      return opens === 1 ? null : new Promise((resolve) => (opened = resolve));
    }
    if (cmd === "auto_run_sign_in") return { ok: true, detail: "signed in", used_saved_session: false, steps: [] };
    if (cmd === "auto_run_new_id") return "run-1";
    return null;
  });
  return { calls, open: () => act(async () => opened(null)) };
}

async function continueIntoTheReopen() {
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await screen.findByText("signed in");
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save and next case/);
  fireEvent.click(await screen.findByRole("button", { name: "Continue the run" }));
}

test("no step runs while the browser reopens after a pause, and the case then starts", async () => {
  const s = slowReopen();
  renderPlanned();
  await continueIntoTheReopen();
  await waitFor(() => expect(s.calls.filter((c) => c === "auto_run_open_browser")).toHaveLength(2));

  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  expect(screen.getByRole("button", { name: "Run step 1" })).toBeDisabled();
  expect(screen.getByRole("button", { name: /Save and next case/ })).toBeDisabled();
  expect(screen.getByRole("button", { name: /Close/ })).toBeEnabled();

  await s.open();
  await screen.findByText("signed in");
  await waitFor(() => expect(screen.getByRole("button", { name: "Run step 1" })).toBeEnabled());
});

test("a pane closed while its browser reopens closes that browser once it opens", async () => {
  const s = slowReopen();
  const onClose = renderPlanned();
  await continueIntoTheReopen();
  await waitFor(() => expect(s.calls.filter((c) => c === "auto_run_open_browser")).toHaveLength(2));

  fireEvent.click(screen.getByRole("button", { name: /Close/ }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  const closed = s.calls.filter((c) => c === "auto_run_close_browser").length;
  await s.open();
  await waitFor(() => expect(s.calls.filter((c) => c === "auto_run_close_browser")).toHaveLength(closed + 1));
});

test("what was built and not listed is said in the pane and kept on the record", async () => {
  const saved: { cases: { not_listed?: string[]; notice?: string }[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") {
      return { case_id: 1, title: "s", steps: STEPS, needs_records: [{ setup: "Rating scale", why: "x" }] };
    }
    if (cmd === "auto_run_check_preconditions") {
      return { blocked: null, notice: null, built: ["Rating scale"], not_listed: ["Rating scale"] };
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") saved.push((args as { run: (typeof saved)[number] }).run);
    return null;
  });
  renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(
    await screen.findByText("What Rating scale made may still be there and is not on the Clean up list"),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(saved).toHaveLength(1));
  expect(saved[0].cases[0].not_listed).toEqual(["Rating scale"]);
  expect(saved[0].cases[0].notice).toBeUndefined();
});

test("an error pop-up closed is said in the pane and counted on the record", async () => {
  const saved: { cases: { closed_errors?: Record<string, number>; proposed: string }[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") {
      return { case_id: 1, title: "s", steps: STEPS, needs_records: [{ setup: "Rating scale", why: "x" }] };
    }
    if (cmd === "auto_run_check_preconditions") {
      return { blocked: null, notice: null, built: [], closed_errors: { "page load error": 2 } };
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") saved.push((args as { run: (typeof saved)[number] }).run);
    return null;
  });
  renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  expect(
    await screen.findByText(
      "The application's own error message was closed during the run: page load error (2 times). The result was not changed",
    ),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(saved).toHaveLength(1));
  expect(saved[0].cases[0].closed_errors).toEqual({ "page load error": 2 });
});

test("pop-ups closed by the sign-in and by a step add up on the case, not on the next one", async () => {
  const saved: { cases: { closed_errors?: Record<string, number> }[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") {
      const id = (args as { caseId: number }).caseId;
      return { case_id: id, title: "s", steps: STEPS, account: id === 1 ? "employee" : undefined };
    }
    if (cmd === "auto_run_sign_in") return { ...OK, closed_errors: { "page load error": 1 } };
    if (cmd === "auto_run_step") {
      const first = (args as { caseId: number }).caseId === 1;
      return { outcomes: [{ ok: true, detail: "ok" }], tab: null, closed_errors: first ? { "page load error": 2 } : {} };
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") saved.push((args as { run: (typeof saved)[number] }).run);
    return null;
  });
  renderPane([
    { id: 1, title: "Valid login" },
    { id: 2, title: "Locked account" },
  ]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  await screen.findByText("signed in as HR Admin from a saved session");
  fireEvent.click(await screen.findByRole("button", { name: /Run step 1/ }));
  expect(await screen.findByText(/closed during the run: page load error \(3 times\)/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save/);
  expect(await screen.findByText("Case 2 of 2")).toBeInTheDocument();
  expect(screen.queryByText(/closed during the run/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save/);
  await waitFor(() => expect(saved[saved.length - 1]?.cases).toHaveLength(2));
  expect(saved[saved.length - 1].cases[0].closed_errors).toEqual({ "page load error": 3 });
  expect(saved[saved.length - 1].cases[1].closed_errors).toBeUndefined();
});

test("what a step's trips said of the side is on the case notice and its record once", async () => {
  const side = "Opened on the Admin side; the area has no side saved.";
  const two = [...STEPS, { step_number: 2, actions: [{ kind: "return_to_area" }] }];
  const saved: { cases: { notice?: string }[] }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_load_script") return { case_id: 1, title: "s", steps: two };
    if (cmd === "auto_run_step") {
      return { outcomes: [{ ok: true, detail: "done" }], tab: null, dialog: null, page_errors_seen: 0, closed_errors: {}, side_notes: [side] };
    }
    if (cmd === "auto_run_new_id") return "run-1";
    if (cmd === "auto_run_save_run") saved.push((args as { run: (typeof saved)[number] }).run);
    return null;
  });
  renderPane([{ id: 1, title: "Valid login" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Open browser" }));
  const one = await screen.findByRole("button", { name: "Run step 1" });
  await waitFor(() => expect(one).toBeEnabled());
  fireEvent.click(one);
  await screen.findByText(side);
  const next = screen.getByRole("button", { name: "Run step 2" });
  await waitFor(() => expect(next).toBeEnabled());
  fireEvent.click(next);
  await waitFor(() => expect(next).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: "Passed" }));
  await pressSave(/Save result/);
  await waitFor(() => expect(saved).toHaveLength(1));
  expect(saved[0].cases[0].notice).toBe(side);
});
