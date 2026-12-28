// Starting and watching an unattended run.
//
// The invariant under test: `auto_run_replay` is one call for the whole
// selection, progress arrives as events keyed to the run it belongs to, and
// walking away from the dialog while a run is going sends the run to the
// background - only Stop ends it. The run lives in lib/backgroundRun; the
// dialog is a view of it.

import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));
import { toast } from "../../../src/lib/toast";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { resetModulesStore, setModulesForTest } from "../../../src/lib/modules";
import {
  backgroundRunSnapshot,
  openRunSetup,
  resetBackgroundRun,
  sendRunToBackground,
  startRun as startStoreRun,
} from "../../../src/lib/backgroundRun";
import ReplayPane, { statusOf } from "../../../src/screens/AutoRun/ReplayPane";

// Auto Test sits under Database Access, which these tests expect on.
beforeEach(() => setModulesForTest(["db_access", "auto_run"]));

afterEach(() => {
  resetModulesStore();
  resetBackgroundRun();
  clearMocks();
  localStorage.clear();
  vi.restoreAllMocks();
});

type PaneCase = { id: number; title: string; module?: string; steps?: { action: string; expected: string }[] };

/** Opens the run window on its setup for `cases`, the way the Auto Test
 * screen's Run N unattended does, and mounts it. Any earlier run in the
 * store is forgotten first, so each mount starts from a fresh setup. */
function mountPane(cases: PaneCase[], plan: never | null = null) {
  resetBackgroundRun();
  act(() => {
    openRunSetup({
      org: "acme",
      project: "Web",
      scope: { kind: "pbi", pbi: { id: 42, title: "Login work", work_item_type: "Product Backlog Item", project: "Web" } },
      cases,
      plan,
    });
  });
  return render(<ReplayPane />);
}

function renderPane(cases: PaneCase[]) {
  return mountPane(cases);
}

/** A payload for one `replay-progress` event, with sane defaults for the
 * fields a given phase doesn't care about. */
function progress(overrides: Partial<Record<string, unknown>>) {
  return {
    run_id: "run-9",
    index: 0,
    total: 1,
    case_id: 1,
    title: "Case A",
    phase: "opening",
    step_number: 0,
    steps: 1,
    proposed: "",
    ...overrides,
  };
}

test("statusOf reads a progress event's phase", () => {
  expect(statusOf({ phase: "opening", step_number: 0, steps: 3, proposed: "" })).toBe(
    "Opening the browser",
  );
  expect(statusOf({ phase: "signing_in", step_number: 0, steps: 3, proposed: "" })).toBe(
    "Signing in",
  );
  expect(statusOf({ phase: "step", step_number: 2, steps: 3, proposed: "" })).toBe("Step 2 of 3");
  expect(statusOf({ phase: "done", step_number: 3, steps: 3, proposed: "Failed" })).toBe(
    "Proposed: Failed",
  );
  expect(statusOf({ phase: "done", step_number: 3, steps: 3, proposed: "" })).toBe(
    "Nothing proposed",
  );
  expect(statusOf({ phase: "module", step_number: -1, steps: 3, proposed: "" })).toBe(
    "Going to the module",
  );
});

test("start sends the selection, the browser and the watch choice", async () => {
  const calls: unknown[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "auto_run_replay") {
        calls.push(args);
        return new Promise(() => {});
      }
      return null;
    },
    { shouldMockEvents: true },
  );

  renderPane([
    { id: 1, title: "A" },
    { id: 2, title: "B" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Start" }));

  await waitFor(() => expect(calls).toHaveLength(1));
  expect(calls[0]).toEqual({
    organization: "acme",
    project: "Web",
    setUp: { scope: { kind: "pbi", pbi_id: 42 }, environment: "" },
    cases: [
      { case_id: 1, title: "A", module: null },
      { case_id: 2, title: "B", module: null },
    ],
    account: null,
    browserName: "edge",
    watch: false,
    retryTransient: true,
    dbReadAccess: true,
  });
});

test("the run is told the Database Access module is off, so it checks no precondition", async () => {
  // The Database Access module being on is what lets a database precondition be checked.
  setModulesForTest(["auto_run"]);
  const calls: { dbReadAccess: boolean }[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "auto_run_replay") {
        calls.push(args as { dbReadAccess: boolean });
        return new Promise(() => {});
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  mountPane([{ id: 1, title: "A" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));
  await waitFor(() => expect(calls).toEqual([expect.objectContaining({ dbReadAccess: false })]));
});

test("retrying transient failures is on by default and a remembered choice", async () => {
  const calls: { retryTransient: boolean }[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "auto_run_replay") {
        calls.push(args as { retryTransient: boolean });
        return new Promise(() => {});
      }
      return null;
    },
    { shouldMockEvents: true },
  );

  const { unmount } = mountPane([{ id: 1, title: "A" }]);

  const option = await screen.findByRole("checkbox", { name: "Retry transient failures once" });
  expect(option).toHaveAttribute("aria-checked", "true");
  fireEvent.click(option);
  fireEvent.click(screen.getByRole("button", { name: "Start" }));

  await waitFor(() => expect(calls).toEqual([expect.objectContaining({ retryTransient: false })]));
  expect(localStorage.getItem("tcm-v2-autorun-retry-transient")).toBe("0");
  unmount();

  mountPane([{ id: 1, title: "A" }]);
  expect(
    await screen.findByRole("checkbox", { name: "Retry transient failures once" }),
  ).toHaveAttribute("aria-checked", "false");
});

test("watching is a remembered choice", async () => {
  const calls: { watch: boolean }[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "auto_run_replay") {
        calls.push(args as { watch: boolean });
        return new Promise(() => {});
      }
      return null;
    },
    { shouldMockEvents: true },
  );

  const { unmount } = mountPane([{ id: 1, title: "A" }]);

  fireEvent.click(await screen.findByRole("checkbox", { name: "Watch the browser" }));
  fireEvent.click(screen.getByRole("button", { name: "Start" }));

  await waitFor(() => expect(calls).toEqual([expect.objectContaining({ watch: true })]));
  expect(localStorage.getItem("tcm-v2-autorun-watch")).toBe("1");
  unmount();

  mountPane([{ id: 1, title: "A" }]);
  expect(await screen.findByRole("checkbox", { name: "Watch the browser" })).toHaveAttribute(
    "aria-checked",
    "true",
  );
});

test("the highlight box saves the setting", async () => {
  const saved: boolean[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "get_app_settings") return { autorun_highlight: true };
      if (cmd === "set_autorun_highlight") {
        saved.push((args as { on: boolean }).on);
        return { autorun_highlight: (args as { on: boolean }).on };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  mountPane([{ id: 1, title: "A" }]);
  const box = await screen.findByRole("checkbox", { name: "Pause before each action" });
  expect(box).toHaveAttribute("aria-checked", "true");
  fireEvent.click(box);
  await waitFor(() => expect(saved).toEqual([false]));
  expect(screen.getByRole("checkbox", { name: "Pause before each action" })).toHaveAttribute("aria-checked", "false");
});

test("the failed-case video box starts off, saves the setting, and shows what was saved", async () => {
  const saved: boolean[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "get_app_settings") return { autorun_highlight: true, autorun_failed_video: false };
      if (cmd === "set_autorun_failed_video") {
        saved.push((args as { on: boolean }).on);
        return { autorun_failed_video: (args as { on: boolean }).on };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  mountPane([{ id: 1, title: "A" }]);
  const box = await screen.findByRole("checkbox", { name: "Keep a video of failed cases" });
  expect(box).toHaveAttribute("aria-checked", "false");
  fireEvent.click(box);
  await waitFor(() => expect(saved).toEqual([true]));
  expect(screen.getByRole("checkbox", { name: "Keep a video of failed cases" })).toHaveAttribute("aria-checked", "true");
});

test("the failed-case video box reads a saved on", async () => {
  mockIPC(
    (cmd) => (cmd === "get_app_settings" ? { autorun_highlight: true, autorun_failed_video: true } : null),
    { shouldMockEvents: true },
  );
  mountPane([{ id: 1, title: "A" }]);
  const box = await screen.findByRole("checkbox", { name: "Keep a video of failed cases" });
  await waitFor(() => expect(box).toHaveAttribute("aria-checked", "true"));
});

test("progress moves the rows and the finished run is handed on", async () => {
  let resolveReplay: (run: { id: string }) => void = () => {};
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_replay") {
        return new Promise((resolve) => {
          resolveReplay = resolve as (run: { id: string }) => void;
        });
      }
      return null;
    },
    { shouldMockEvents: true },
  );

  renderPane([
    { id: 1, title: "Case A" },
    { id: 2, title: "Case B" },
  ]);

  fireEvent.click(await screen.findByRole("button", { name: "Start" }));

  const { emit } = await import("@tauri-apps/api/event");
  const send = (overrides: Partial<Record<string, unknown>>) =>
    act(async () => {
      await emit("replay-progress", progress(overrides));
    });

  await send({ phase: "opening" });
  expect(await screen.findByText("Case 1 of 1")).toBeInTheDocument();
  expect(
    within(screen.getByText("Case A").closest("li")!).getByText("Opening the browser"),
  ).toBeInTheDocument();

  await send({ phase: "signing_in" });
  expect(
    within(screen.getByText("Case A").closest("li")!).getByText("Signing in"),
  ).toBeInTheDocument();

  await send({ phase: "step", step_number: 2, steps: 3 });
  expect(
    within(screen.getByText("Case A").closest("li")!).getByText("Step 2 of 3"),
  ).toBeInTheDocument();

  await send({ phase: "done", proposed: "Failed" });
  expect(
    within(screen.getByText("Case A").closest("li")!).getByText("Proposed: Failed"),
  ).toBeInTheDocument();

  await send({ index: 1, total: 2, case_id: 2, title: "Case B", phase: "opening" });
  expect(await screen.findByText("Case 2 of 2")).toBeInTheDocument();

  await send({ index: 1, total: 2, case_id: 2, title: "Case B", phase: "done", proposed: "" });
  expect(
    within(screen.getByText("Case B").closest("li")!).getByText("Nothing proposed"),
  ).toBeInTheDocument();

  await act(async () => {
    resolveReplay({ id: "run-9" });
    await Promise.resolve();
  });
  // Its window was open: the finished run goes straight to its review.
  expect(backgroundRunSnapshot().review).toEqual(expect.objectContaining({ runId: "run-9", toPastRuns: false }));
  expect(backgroundRunSnapshot().run).toBeNull();
});

test("progress for another run is ignored", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_replay") return new Promise(() => {});
      return null;
    },
    { shouldMockEvents: true },
  );

  renderPane([{ id: 1, title: "Case A" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));

  const { emit } = await import("@tauri-apps/api/event");
  // The first event this pane sees fixes which run_id it now belongs to.
  await act(async () => {
    await emit("replay-progress", progress({ run_id: "run-1", phase: "opening" }));
  });
  expect(
    within(screen.getByText("Case A").closest("li")!).getByText("Opening the browser"),
  ).toBeInTheDocument();

  // An event for a DIFFERENT run must not touch what is on screen.
  await act(async () => {
    await emit("replay-progress", progress({ run_id: "run-2", phase: "done", proposed: "Passed" }));
  });
  expect(
    within(screen.getByText("Case A").closest("li")!).getByText("Opening the browser"),
  ).toBeInTheDocument();
  expect(screen.queryByText("Proposed: Passed")).not.toBeInTheDocument();
});

test("stop asks the run to stop and says so, and Escape meanwhile sends the run to the background", async () => {
  let cancelCalls = 0;
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_replay") return new Promise(() => {});
      if (cmd === "auto_run_replay_cancel") {
        cancelCalls += 1;
        return null;
      }
      return null;
    },
    { shouldMockEvents: true },
  );

  renderPane([{ id: 1, title: "Case A" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));

  fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
  const stopBtn = await screen.findByRole("button", { name: "Stopping after this step" });
  expect(stopBtn).toBeDisabled();
  await waitFor(() => expect(cancelCalls).toBe(1));

  fireEvent.keyDown(window, { key: "Escape" });
  // The window goes; the run, still stopping, does not.
  await waitFor(() => expect(screen.queryByRole("heading", { name: "Unattended run" })).not.toBeInTheDocument());
  expect(backgroundRunSnapshot().run).toEqual(expect.objectContaining({ phase: "running", open: false, stopping: true }));
  expect(cancelCalls).toBe(1);
});

test("a run that cannot start says why and lets the person try again", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_replay") {
        // A plain (non-Error) throw is what `typedError` turns into
        // `{status: "error", error}` - the shape the pane's own error
        // discipline is built around.
        // eslint-disable-next-line no-throw-literal
        throw "an unattended run is already going - wait for it, or stop it first";
      }
      return null;
    },
    { shouldMockEvents: true },
  );

  renderPane([{ id: 1, title: "Case A" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));

  expect(
    await screen.findByText("an unattended run is already going - wait for it, or stop it first"),
  ).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Start" })).toBeEnabled();
  expect(backgroundRunSnapshot().review).toBeNull();
});

const ACCOUNTS = [{ key: "hr.admin", label: "HR Admin", username: "kim", password: "p" }];

function mountForAccount(calls: unknown[], asked: string[] = []) {
  mockIPC(
    (cmd, args) => {
      asked.push(String(cmd));
      if (cmd === "auto_run_list_accounts") return ACCOUNTS;
      if (cmd === "auto_run_replay") {
        calls.push(args);
        return new Promise(() => {});
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return mountPane([{ id: 1, title: "A", module: " Leave " }]);
}

test("the account for the run is remembered per project and sent with each case's module", async () => {
  const calls: unknown[] = [];
  const { unmount } = mountForAccount(calls);
  const pick = await screen.findByRole("combobox", { name: "Sign in as" });
  expect(pick).toHaveTextContent("Each script's own account");
  // The picker is searchable: it opens like a combobox and the account is picked from its list.
  fireEvent.click(pick);
  fireEvent.click(await screen.findByRole("option", { name: "HR Admin (hr.admin)" }));
  expect(localStorage.getItem("tcm-v2-autorun-run-account:acme/Web")).toBe("hr.admin");
  fireEvent.click(screen.getByRole("button", { name: "Start" }));
  await waitFor(() => expect(calls).toHaveLength(1));
  expect(calls[0]).toEqual(
    expect.objectContaining({ account: "hr.admin", cases: [{ case_id: 1, title: "A", module: "Leave" }] }),
  );
  unmount();

  mountForAccount([]);
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Sign in as" })).toHaveTextContent("HR Admin (hr.admin)"),
  );
});

/// Review focus 3.
test("an account removed since it was picked falls back to each script's own, silently", async () => {
  localStorage.setItem("tcm-v2-autorun-run-account:acme/Web", "gone.user");
  const calls: unknown[] = [];
  const asked: string[] = [];
  mountForAccount(calls, asked);
  const pick = await screen.findByRole("combobox", { name: "Sign in as" });
  // Let the accounts list arrive, so the fallback is judged against it.
  await waitFor(() => expect(asked).toContain("auto_run_list_accounts"));
  await act(async () => {
    await Promise.resolve();
  });
  expect(pick).toHaveTextContent("Each script's own account");
  fireEvent.click(screen.getByRole("button", { name: "Start" }));
  await waitFor(() => expect(calls).toHaveLength(1));
  expect(calls[0]).toEqual(expect.objectContaining({ account: null }));
  expect(screen.queryByText(/not on this machine/)).not.toBeInTheDocument();
});

// ---------------------------------------------------------------------------
// The dialog shows each case's written steps, live.
// ---------------------------------------------------------------------------

const STEPS = [
  { action: "Open the leave form", expected: "The form shows" },
  { action: "Pick a date", expected: "The date is accepted" },
  { action: "Submit it", expected: "A receipt shows" },
];

type StepCase = { id: number; title: string; steps?: { action: string; expected: string }[] };

const CASES: StepCase[] = [
  { id: 1, title: "Case A", steps: STEPS },
  { id: 2, title: "Case B", steps: STEPS },
  { id: 3, title: "Case C", steps: STEPS },
];

/** A fake `matchMedia` for the window-height query: `set` flips the answer
 * and fires `change` on every listener, as a resize across 900px would. */
function mockTallWindow(initial: boolean) {
  const real = window.matchMedia;
  let matches = initial;
  const listeners = new Set<() => void>();
  window.matchMedia = ((query: string) => ({
    get matches() {
      return matches;
    },
    media: query,
    onchange: null,
    addListener: (l: () => void) => listeners.add(l),
    removeListener: (l: () => void) => listeners.delete(l),
    addEventListener: (_t: string, l: () => void) => listeners.add(l),
    removeEventListener: (_t: string, l: () => void) => listeners.delete(l),
    dispatchEvent: () => false,
  })) as unknown as typeof window.matchMedia;
  return {
    set(next: boolean) {
      matches = next;
      act(() => listeners.forEach((l) => l()));
    },
    restore() {
      window.matchMedia = real;
    },
  };
}

type RunFile = { cases: unknown[] } | null;

/** Open the pane on `cases` and press Start; `loadRun` answers
 * `auto_run_load_run` (a throw is a failed load). */
async function startRun(cases: StepCase[], loadRun: () => RunFile = () => null) {
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_replay") return new Promise(() => {});
      if (cmd === "auto_run_load_run") return loadRun();
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane(cases);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));
  const { emit } = await import("@tauri-apps/api/event");
  return (overrides: Partial<Record<string, unknown>>) =>
    act(async () => {
      await emit("replay-progress", progress({ total: cases.length, steps: 3, ...overrides }));
    });
}

const toggle = (id: number, shown: boolean) =>
  screen.getByRole("button", { name: `${shown ? "Hide" : "Show"} steps for #${id}` });
const stepsOf = (id: number) => screen.queryByRole("list", { name: `Steps of #${id}` });

test("the running case opens by itself, locked, with the current step marked", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun(CASES);

    await send({ phase: "opening" });
    const t = toggle(1, true);
    expect(t).toHaveAttribute("aria-expanded", "true");
    expect(t).toBeDisabled();
    expect(t).toHaveAttribute("title", "Open while it runs");
    expect(document.getElementById(t.getAttribute("aria-controls")!)).toContainElement(stepsOf(1));
    // The phase line sits above the steps, before step 1 has started.
    const open = screen.getByText("Case A").closest("li")!;
    expect(within(open).getAllByText("Opening the browser")).toHaveLength(2);
    expect(within(stepsOf(1)!).queryByText("Checking now")).not.toBeInTheDocument();

    await send({ phase: "step", step_number: 2 });
    const items = within(stepsOf(1)!).getAllByRole("listitem");
    expect(items).toHaveLength(3);
    expect(items[0]).not.toHaveAttribute("aria-current");
    expect(within(items[0]).getByText("Done")).toBeInTheDocument();
    expect(items[1]).toHaveAttribute("aria-current", "step");
    expect(within(items[1]).getByText("Checking now")).toBeInTheDocument();
    expect(within(items[1]).getByText(/Pick a date/)).toBeInTheDocument();
    expect(items[2]).not.toHaveAttribute("aria-current");
    expect(within(items[2]).queryByText("Done")).not.toBeInTheDocument();
    expect(within(items[2]).queryByText("Checking now")).not.toBeInTheDocument();

    // Other rows stay shut: only the running case opens in a short window.
    expect(toggle(2, false)).toHaveAttribute("aria-expanded", "false");
    expect(stepsOf(2)).not.toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("the next case's first event closes the finished one and opens the new one", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun(CASES);
    await send({ phase: "step", step_number: 1 });
    expect(stepsOf(1)).toBeInTheDocument();

    await send({ phase: "done", step_number: 3, proposed: "Passed" });
    expect(toggle(1, false)).toHaveAttribute("aria-expanded", "false");
    expect(stepsOf(1)).not.toBeInTheDocument();

    await send({ index: 1, case_id: 2, title: "Case B", phase: "opening" });
    expect(toggle(2, true)).toBeDisabled();
    expect(stepsOf(2)).toBeInTheDocument();
    expect(stepsOf(1)).not.toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("any row that is not running opens and closes by hand", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun(CASES);
    await send({ phase: "step", step_number: 1 });

    // A future case.
    fireEvent.click(toggle(3, false));
    expect(toggle(3, true)).toHaveAttribute("aria-expanded", "true");
    expect(toggle(3, true)).toBeEnabled();
    expect(within(stepsOf(3)!).getAllByRole("listitem")).toHaveLength(3);
    expect(within(stepsOf(3)!).queryByText("Checking now")).not.toBeInTheDocument();
    fireEvent.click(toggle(3, true));
    expect(toggle(3, false)).toHaveAttribute("aria-expanded", "false");
    expect(stepsOf(3)).not.toBeInTheDocument();

    // A finished case reopens and closes the same way.
    await send({ phase: "done", proposed: "Passed" });
    fireEvent.click(toggle(1, false));
    expect(stepsOf(1)).toBeInTheDocument();
    fireEvent.click(toggle(1, true));
    expect(stepsOf(1)).not.toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("a finished case shows Passed, Failed with its detail, and Not reached", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun(CASES, () => ({
      id: "run-9",
      cases: [
        {
          case_id: 1,
          title: "Case A",
          steps: [
            { step_number: 1, outcomes: [{ ok: true, detail: "ok" }, { ok: true, detail: "ok" }] },
            {
              step_number: 2,
              outcomes: [
                { ok: true, detail: "ok" },
                { ok: false, detail: "No element matched #date" },
                { ok: false, detail: "second failure" },
              ],
            },
          ],
        },
      ],
    }));
    await send({ phase: "step", step_number: 1 });
    await send({ phase: "done", proposed: "Failed" });

    fireEvent.click(toggle(1, false));
    const items = within(stepsOf(1)!).getAllByRole("listitem");
    expect(within(items[0]).getByText("Passed")).toBeInTheDocument();
    expect(within(items[1]).getByText("Failed")).toBeInTheDocument();
    expect(within(items[1]).getByText("No element matched #date")).toBeInTheDocument();
    expect(within(items[1]).queryByText("second failure")).not.toBeInTheDocument();
    expect(within(items[2]).getByText("Not reached")).toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("a run file that cannot be read leaves a finished case on its status line", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun(CASES, () => {
      // eslint-disable-next-line no-throw-literal
      throw "no such run";
    });
    await send({ phase: "step", step_number: 1 });
    await send({ phase: "done", proposed: "Passed" });

    fireEvent.click(toggle(1, false));
    const items = within(stepsOf(1)!).getAllByRole("listitem");
    expect(items).toHaveLength(3);
    expect(screen.queryByText("Passed")).not.toBeInTheDocument();
    expect(screen.queryByText("Not reached")).not.toBeInTheDocument();
    expect(
      within(screen.getByText("Case A").closest("li")!).getByText("Proposed: Passed"),
    ).toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("a case with no written steps keeps to its status line", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun([{ id: 1, title: "Case A" }]);
    await send({ phase: "step", step_number: 2 });
    const li = screen.getByText("Case A").closest("li")!;
    expect(within(li).getAllByText("Step 2 of 3")).toHaveLength(1);
    expect(within(li).queryByRole("list")).not.toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("a tall window also opens the next case, and only the running one is locked", async () => {
  const mq = mockTallWindow(true);
  try {
    const send = await startRun(CASES);
    await send({ phase: "step", step_number: 1 });

    expect(stepsOf(1)).toBeInTheDocument();
    expect(stepsOf(2)).toBeInTheDocument();
    expect(stepsOf(3)).not.toBeInTheDocument();
    expect(toggle(1, true)).toBeDisabled();
    expect(toggle(2, true)).toBeEnabled();
    // The next case's steps are plain: nothing is checked there yet.
    expect(within(stepsOf(2)!).queryByText("Checking now")).not.toBeInTheDocument();

    // The person can close it ...
    fireEvent.click(toggle(2, true));
    expect(stepsOf(2)).not.toBeInTheDocument();
    // ... and it stays closed when the window changes size.
    mq.set(false);
    mq.set(true);
    expect(stepsOf(2)).not.toBeInTheDocument();

    // Until it is the case running: then it opens, locked, and the case
    // after it opens too, while the finished one folds.
    await send({ phase: "done", proposed: "Passed" });
    await send({ index: 1, case_id: 2, title: "Case B", phase: "opening" });
    expect(stepsOf(1)).not.toBeInTheDocument();
    expect(stepsOf(2)).toBeInTheDocument();
    expect(toggle(2, true)).toBeDisabled();
    expect(stepsOf(3)).toBeInTheDocument();
    expect(toggle(3, true)).toBeEnabled();
  } finally {
    mq.restore();
  }
});

test("a short window opens only the running case, and a resize switches between the two", async () => {
  const mq = mockTallWindow(false);
  try {
    const send = await startRun(CASES);
    await send({ phase: "step", step_number: 1 });
    expect(stepsOf(1)).toBeInTheDocument();
    expect(stepsOf(2)).not.toBeInTheDocument();

    mq.set(true);
    expect(stepsOf(1)).toBeInTheDocument();
    expect(stepsOf(2)).toBeInTheDocument();

    mq.set(false);
    expect(stepsOf(1)).toBeInTheDocument();
    expect(stepsOf(2)).not.toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

test("the list follows the running case until the person scrolls it, then offers Follow the run", async () => {
  const mq = mockTallWindow(false);
  const scroll = vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {});
  try {
    const send = await startRun(CASES);
    expect(scroll).not.toHaveBeenCalled();

    await send({ phase: "opening" });
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(scroll).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(scroll.mock.contexts[0]).toBe(screen.getByText("Case A").closest("li"));
    expect(screen.queryByRole("button", { name: "Follow the run" })).not.toBeInTheDocument();

    // More events for the SAME case do not scroll again.
    await send({ phase: "step", step_number: 1 });
    expect(scroll).toHaveBeenCalledTimes(1);

    // The person takes the wheel: the next case does not pull the list.
    fireEvent.wheel(screen.getByRole("list", { name: "Cases in this run" }));
    expect(await screen.findByRole("button", { name: "Follow the run" })).toBeInTheDocument();
    await send({ phase: "done", proposed: "Passed" });
    await send({ index: 1, case_id: 2, title: "Case B", phase: "opening" });
    expect(scroll).toHaveBeenCalledTimes(1);

    // Follow the run scrolls to the case running now and resumes.
    fireEvent.click(screen.getByRole("button", { name: "Follow the run" }));
    expect(scroll).toHaveBeenCalledTimes(2);
    expect(scroll.mock.contexts[1]).toBe(screen.getByText("Case B").closest("li"));
    expect(screen.queryByRole("button", { name: "Follow the run" })).not.toBeInTheDocument();

    await send({ index: 2, case_id: 3, title: "Case C", phase: "opening" });
    expect(scroll).toHaveBeenCalledTimes(3);
    expect(scroll.mock.contexts[2]).toBe(screen.getByText("Case C").closest("li"));
  } finally {
    mq.restore();
  }
});

test("scrolling the list by keyboard or touch also pauses following, but a plain scroll does not", async () => {
  const mq = mockTallWindow(false);
  vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {});
  try {
    const send = await startRun(CASES);
    await send({ phase: "opening" });
    const list = screen.getByRole("list", { name: "Cases in this run" });

    // A scroll event alone is what scrollIntoView itself causes.
    fireEvent.scroll(list);
    expect(screen.queryByRole("button", { name: "Follow the run" })).not.toBeInTheDocument();

    fireEvent.keyDown(list, { key: "PageDown" });
    expect(screen.getByRole("button", { name: "Follow the run" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Follow the run" }));
    expect(screen.queryByRole("button", { name: "Follow the run" })).not.toBeInTheDocument();

    fireEvent.touchMove(list);
    expect(screen.getByRole("button", { name: "Follow the run" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Follow the run" }));

    // Dragging the scrollbar: a press on the list itself, then it scrolls.
    fireEvent.pointerDown(list);
    fireEvent.scroll(list);
    expect(screen.getByRole("button", { name: "Follow the run" })).toBeInTheDocument();
  } finally {
    mq.restore();
  }
});

// ---- the plan in the run dialog ----

const planOf = (phases: number[][], pauses: unknown[]) =>
  ({ order: phases.flat(), phases, pauses, counts: null, saved: false }) as never;

test("with a pause the dialog lists the batches and the pause line", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  mountPane([
        { id: 1, title: "Publish the cycle" },
        { id: 2, title: "Open the report" },
      ], planOf([[1], [2]], [{ batch: 2, before_case_id: 2, set: [], names: ["Cycle"], changed_by: [["Cycle", [1]]] }]));
  const plan = await screen.findByLabelText("Run plan");
  expect(within(plan).getByText("Batch 1 (1 case)")).toBeInTheDocument();
  expect(within(plan).getByText("Batch 2 (1 case)")).toBeInTheDocument();
  expect(
    within(plan).getByText('Reset: revert "Cycle" (changed by #1 Publish the cycle)'),
  ).toBeInTheDocument();
});

test("with no pause the dialog shows nothing extra", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  mountPane([{ id: 1, title: "A" }, { id: 2, title: "B" }], planOf([[1, 2]], []));
  await screen.findByRole("button", { name: "Start" });
  expect(screen.queryByLabelText("Run plan")).not.toBeInTheDocument();
  expect(screen.queryByText(/Batch \d/)).not.toBeInTheDocument();
});

/** A run of three cases that pauses before case 2 to put "cycle published"
 * back, which case 1 changed. Answers go to `answers`. */
async function pausedRun(answers: { runId: string; continueRun: boolean }[]) {
  mockIPC(
    (cmd, args) => {
      if (cmd === "auto_run_replay") return new Promise(() => {});
      if (cmd === "auto_run_answer_reset") {
        answers.push(args as { runId: string; continueRun: boolean });
        return null;
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([
    { id: 1, title: "Publish the cycle" },
    { id: 2, title: "Edit a draft cycle" },
    { id: 3, title: "Other" },
  ]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("replay-progress", progress({ total: 3, phase: "done", proposed: "Passed" }));
  });
  await act(async () => {
    await emit("autorun-reset-needed", {
      run_id: "run-9",
      before_case_id: 2,
      batch: 2,
      set: [],
      names: ["cycle published"],
      changed_by: [["cycle published", [1]]],
      remaining: [2, 3],
    });
  });
  return emit;
}

// The pause heading is sentence case now ("Before batch N"); the region is named by it.
test("a run paused before a batch shows Before batch N, what to put back and what is left", async () => {
  await pausedRun([]);
  const panel = await screen.findByRole("region", { name: "Before batch 2" });
  expect(within(panel).getByRole("heading", { name: "Before batch 2" })).toBeInTheDocument();
  expect(
    within(panel).getByText('Reset: revert "cycle published" (changed by #1 Publish the cycle)'),
  ).toBeInTheDocument();
  // The panel now groups cases by area; titles without " - " fall in "Other".
  const left = within(panel).getByRole("list", { name: "Cases in Other" });
  expect(within(left).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
    "#2 Edit a draft cycle",
    "#3 Other",
  ]);
  // Visible labels stay short; the accessible names say what they do.
  expect(within(panel).getByRole("button", { name: "Continue the run" })).toHaveTextContent("Continue");
  expect(within(panel).getByRole("button", { name: "Stop the run at this pause" })).toHaveTextContent("Stop");
});

test("Continue at a reset point answers the run and the panel goes", async () => {
  const answers: { runId: string; continueRun: boolean }[] = [];
  await pausedRun(answers);
  fireEvent.click(await screen.findByRole("button", { name: "Continue the run" }));
  await waitFor(() => expect(answers).toEqual([{ runId: "run-9", continueRun: true }]));
  await waitFor(() => expect(screen.queryByRole("region", { name: "Before batch 2" })).not.toBeInTheDocument());
});

test("Stop at a reset point answers Stop, and the run is shown stopping", async () => {
  const answers: { runId: string; continueRun: boolean }[] = [];
  await pausedRun(answers);
  fireEvent.click(await screen.findByRole("button", { name: "Stop the run at this pause" }));
  await waitFor(() => expect(answers).toEqual([{ runId: "run-9", continueRun: false }]));
  expect(await screen.findByRole("button", { name: "Stopping after this step" })).toBeDisabled();
  expect(screen.queryByRole("region", { name: "Before batch 2" })).not.toBeInTheDocument();
});

test("a reset point of another run is not shown", async () => {
  mockIPC((cmd) => (cmd === "auto_run_replay" ? new Promise(() => {}) : null), { shouldMockEvents: true });
  renderPane([{ id: 1, title: "A" }, { id: 2, title: "B" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("replay-progress", progress({ total: 2, phase: "done" }));
  });
  await act(async () => {
    await emit("autorun-reset-needed", {
      run_id: "run-other",
      before_case_id: 2,
      batch: 2,
      set: [],
      names: ["x"],
      changed_by: [["x", [1]]],
      remaining: [2],
    });
  });
  expect(screen.queryByRole("region", { name: "Before batch 2" })).not.toBeInTheDocument();
});

// ---- the run outlives its window ----

test("Run in background sits left of Stop, closes the window, and the run carries on", async () => {
  mockIPC((cmd) => (cmd === "auto_run_replay" ? new Promise(() => {}) : null), { shouldMockEvents: true });
  renderPane([{ id: 1, title: "Case A" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));
  const background = await screen.findByRole("button", { name: "Run in background" });
  const stop = screen.getByRole("button", { name: "Stop" });
  // Leaving on the left, ending on the right.
  expect(background.compareDocumentPosition(stop) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

  fireEvent.click(background);
  await waitFor(() => expect(screen.queryByRole("heading", { name: "Unattended run" })).not.toBeInTheDocument());
  expect(backgroundRunSnapshot().run).toEqual(expect.objectContaining({ phase: "running", open: false }));

  // Progress still lands in the store while the window is shut.
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("replay-progress", progress({ phase: "step", step_number: 1 }));
  });
  expect(backgroundRunSnapshot().run?.rows[1]).toBe("Step 1 of 1");
});

test("Escape while a run goes sends it to the background rather than doing nothing", async () => {
  let cancels = 0;
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_replay") return new Promise(() => {});
      if (cmd === "auto_run_replay_cancel") cancels += 1;
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([{ id: 1, title: "Case A" }]);
  fireEvent.click(await screen.findByRole("button", { name: "Start" }));
  await screen.findByRole("button", { name: "Run in background" });
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("heading", { name: "Unattended run" })).not.toBeInTheDocument());
  expect(backgroundRunSnapshot().run).toEqual(expect.objectContaining({ phase: "running", open: false, stopping: false }));
  expect(cancels).toBe(0);
});

test("Escape on the setup still cancels it", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  renderPane([{ id: 1, title: "Case A" }]);
  await screen.findByRole("button", { name: "Start" });
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(backgroundRunSnapshot().run).toBeNull());
});

test("statusOf names a case's clean-up as such, not as a step", () => {
  expect(statusOf({ phase: "cleanup", step_number: 4, steps: 3, proposed: "" })).toBe("Clean-up");
});

test("the run window warns of accounts whose password is expired or due within a week", async () => {
  const asked: unknown[] = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "auto_run_expiring_accounts") {
        asked.push(args);
        return ["admin: password expired 2026-10-01", "sup: password due 2026-11-02, 3 days"];
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  renderPane([{ id: 1, title: "A" }]);
  expect(await screen.findByText("admin: password expired 2026-10-01")).toBeInTheDocument();
  expect(screen.getByText("sup: password due 2026-11-02, 3 days")).toBeInTheDocument();
  expect(screen.getByRole("status")).toHaveTextContent("expired or due within a week");
  expect(asked[0]).toMatchObject({ accountKey: null });
});

test("the run window says nothing when no password is near its end", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  renderPane([{ id: 1, title: "A" }]);
  await screen.findByRole("button", { name: "Start" });
  expect(screen.queryByText(/expired or due within a week/)).not.toBeInTheDocument();
});

test("the run window's dialog is named by its Unattended run title", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  renderPane([{ id: 1, title: "A" }]);
  expect(await screen.findByRole("dialog", { name: "Unattended run" })).toBeInTheDocument();
});

test("searching the Sign in as list narrows it to the matching accounts, and picking one is remembered by key", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "auto_run_list_accounts") {
        return [
          { key: "evelyn1", label: "Evelyn Perez (001739)", username: "e", password: "p" },
          { key: "kim.lee", label: "Kim Lee (000214)", username: "k", password: "p" },
        ];
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  mountPane([{ id: 1, title: "A", module: "Leave" }]);
  fireEvent.click(await screen.findByRole("combobox", { name: "Sign in as" }));
  await screen.findByRole("option", { name: "Kim Lee (000214) (kim.lee)" });
  fireEvent.change(screen.getByPlaceholderText("Search…"), { target: { value: "Perez" } });
  expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["Evelyn Perez (001739) (evelyn1)"]);
  fireEvent.click(screen.getByRole("option", { name: "Evelyn Perez (001739) (evelyn1)" }));
  expect(localStorage.getItem("tcm-v2-autorun-run-account:acme/Web")).toBe("evelyn1");
});

// The window holds one environment's plan, order and accounts: Start after a
// switch would run them against an environment nobody chose.
describe("a switch of environment and the run window", () => {
  beforeEach(() => setActiveEnvId("env-a"));

  function mockRun(replay: () => unknown) {
    const calls: string[] = [];
    mockIPC(
      (cmd) => {
        calls.push(cmd);
        if (cmd === "auto_run_replay") return replay();
        return null;
      },
      { shouldMockEvents: true },
    );
    return calls;
  }

  test("closes a setup without running anything", async () => {
    const calls = mockRun(() => null);
    renderPane([{ id: 1, title: "A" }]);
    await screen.findByRole("button", { name: "Start" });
    act(() => setActiveEnvId("env-b"));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(backgroundRunSnapshot().run).toBeNull();
    expect(calls).not.toContain("auto_run_replay");
    expect(toast.info).toHaveBeenCalledWith("The environment changed, so this was closed without saving.");
  });

  test("closes a run that failed to start", async () => {
    const calls = mockRun(() => Promise.reject(new Error("no browser")));
    renderPane([{ id: 1, title: "A" }]);
    fireEvent.click(await screen.findByRole("button", { name: "Start" }));
    await waitFor(() => expect(backgroundRunSnapshot().run?.phase).toBe("failed"));
    act(() => setActiveEnvId("env-b"));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(backgroundRunSnapshot().run).toBeNull();
    expect(calls.filter((c) => c === "auto_run_replay")).toHaveLength(1);
  });

  test("sends the environment the run was set up in", async () => {
    const sent: unknown[] = [];
    mockIPC(
      (cmd, args) => {
        if (cmd === "auto_run_replay") sent.push((args as { setUp: { environment: string } }).setUp.environment);
        return cmd === "auto_run_replay" ? new Promise(() => {}) : null;
      },
      { shouldMockEvents: true },
    );
    renderPane([{ id: 1, title: "A" }]);
    fireEvent.click(await screen.findByRole("button", { name: "Start" }));
    await waitFor(() => expect(sent).toEqual(["env-a"]));
  });

  /** A run going, a switch heard while it goes, then the run's end as a
   * failure: the store holds a failed run of an environment no longer on. */
  async function failAfterASwitch(windowShut: boolean) {
    let reject: (e: Error) => void = () => {};
    const calls = mockRun(() => new Promise((_, no) => (reject = no)));
    renderPane([{ id: 1, title: "A" }]);
    fireEvent.click(await screen.findByRole("button", { name: "Start" }));
    await waitFor(() => expect(calls).toContain("auto_run_replay"));
    if (windowShut) act(() => sendRunToBackground());
    act(() => setActiveEnvId("env-b"));
    await act(async () => reject(new Error("The environment changed")));
    await waitFor(() => expect(backgroundRunSnapshot().run?.phase).toBe("failed"));
    return calls;
  }

  test("Start on a run that failed just after a switch drops it instead", async () => {
    const calls = await failAfterASwitch(false);
    vi.mocked(toast.info).mockClear();
    await act(() => startStoreRun({ account: null, browserName: "edge", watch: false, retryTransient: true, dbReadAccess: true }));
    expect(backgroundRunSnapshot().run).toBeNull();
    expect(calls.filter((c) => c === "auto_run_replay")).toHaveLength(1);
    expect(toast.info).toHaveBeenCalledWith("The environment changed, so this was closed without saving.");
  });

  test("a failed run whose window is shut goes without saying it was not saved", async () => {
    await failAfterASwitch(true);
    vi.mocked(toast.info).mockClear();
    act(() => setActiveEnvId("env-c"));
    expect(backgroundRunSnapshot().run).toBeNull();
    expect(toast.info).not.toHaveBeenCalled();
  });

  test("leaves a run that is going", async () => {
    mockRun(() => new Promise(() => {}));
    renderPane([{ id: 1, title: "A" }]);
    fireEvent.click(await screen.findByRole("button", { name: "Start" }));
    await waitFor(() => expect(backgroundRunSnapshot().run?.phase).toBe("running"));
    act(() => setActiveEnvId("env-b"));
    expect(backgroundRunSnapshot().run?.phase).toBe("running");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
