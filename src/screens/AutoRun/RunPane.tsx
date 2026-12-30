// Driving one case while a person watches.
//
// The action outcomes are EVIDENCE, never a vote. Nothing here
// pre-selects a verdict: a green run can still be a failure the person
// spotted with their eyes, and a red action can be the harness's fault
// rather than the app's. The human presses the button.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState } from "react";
import { builtLine, closedErrorsLine, notListedLine, type ClosedErrors } from "./BuiltBadge";
import { invalidateRuns } from "./flaky";
import { toast } from "../../lib/toast";
import {
  commands,
  events,
  type ActionOutcome,
  type AutoRunSuiteRef,
  type CaseRecord,
  type PlanView,
  type ReplayEnd,
  type Pause,
  type ResetRecord_Serialize,
  type SignInOutcome,
  type StepDialog,
} from "../../bindings";
import { loadScript } from "../../lib/scriptBatch";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { MODAL_LARGE } from "./modalWidths";
import { Textarea } from "../../components/ui/input";
import { Select } from "../../components/ui/select";
import { cn } from "../../lib/cn";
import { unwrapStr } from "../../lib/ipc";
import { IconCancel, IconConfirm } from "../../lib/actionIcons";
import { dbReadAccessOn } from "../../lib/mcpTools";
import OutcomeGroups from "./OutcomeGroups";
import VerdictPicker from "./VerdictPicker";
import ResetNeededPanel from "./ResetNeededPanel";
import BatchList from "./BatchList";
import { stoppedAtPause } from "./plan";
import { useCloseOnEnvironmentChange } from "../../hooks/useCloseOnEnvironmentChange";
import { useSetUpEnvironment } from "../../hooks/useSetUpEnvironment";
import { useHoldsUnsavedWork } from "../../hooks/useHoldsUnsavedWork";

const BROWSERS = [
  { value: "edge", label: "Microsoft Edge" },
  { value: "chrome", label: "Google Chrome" },
];

/** How the app's refusal begins when a no-save case's guard cannot start. */
const GUARD_NOT_SET_UP = "the no-save guard could not be set up: ";

/** The outcome a step the replay ran is saved with. */
const REPLAYED_OUTCOME = "replayed before healing";

/** How a replay's answer is coloured, by how it ended. */
const REPLAY_TONE: Record<ReplayEnd["kind"], string> = {
  ready: "text-success",
  stopped_at: "text-danger",
  stopped: "text-muted",
  browser_gone: "text-warning",
  refused: "text-warning",
  blocked: "text-warning",
};

/** Where a record keeps the sign-in's outcomes and the trip to the module's,
 * as an unattended run's does (`autorun::replay`'s SIGN_IN_STEP and
 * MODULE_STEP): never under step 1. */
const SIGN_IN_STEP = 0;
const MODULE_STEP = -1;

/** `autorun::case_start::STILL_PREPARING`, as the app says it. */
const STILL_PREPARING = "the last case is still being prepared - wait a moment and start again";

export default function RunPane({
  org,
  project,
  pbiId,
  suite = null,
  cases,
  replayTo,
  plan = null,
  onClose,
  browserBlocked,
  preconditionsRef = null,
}: {
  org: string;
  project: string;
  pbiId: number;
  /** Set when the run is over a test suite (then `pbiId` is 0). */
  suite?: AutoRunSuiteRef | null;
  /** The selection, run one after another in this order. One case is a
   * selection of one - there is no separate single-case path. */
  cases: { id: number; title: string }[];
  /** Set when the pane opens for Replay to step N (Past runs, the review):
   * the first case's saved steps before this one are replayed at once, in a
   * browser the replay opens itself when none is open, and the person
   * carries on from this step by hand. */
  replayTo?: number;
  /** The plan for `cases`: before a case a pause names, the pane pauses
   * with the pause panel, once the case before has ended and before the
   * next case's browser is used - and before the first case, when Batch 1
   * needs settings. */
  plan?: PlanView | null;
  onClose: () => void;
  /** Why Open browser waits, when it does: a discovery holds the Auto Test
   * browser, and opening one would end it. */
  browserBlocked?: string;
  /** The project's prerequisites field, when one is set. */
  preconditionsRef?: string | null;
}) {
  const queryClient = useQueryClient();

  // Between browsers a switch can land, and what has run belongs to the
  // environment it ran in: close without saving.
  useCloseOnEnvironmentChange(onClose);
  const setUpIn = useSetUpEnvironment();

  // Which of these cases were edited since their scripts were written, asked
  // as the run starts and kept with it. Never waited for: a run saved first,
  // or a failed read, simply carries no marks.
  const changedCases = useRef<number[]>([]);
  useEffect(() => {
    commands
      .autoRunChangedCases(org, project, cases.map((c) => c.id), preconditionsRef, setUpIn())
      .then((r) => {
        if (r.status === "ok") changedCases.current = r.data ?? [];
      })
      .catch(() => {});
    // Once, at the start: later edits are not what this run ran against.
  }, []);
  // Where we are in the selection.
  const [idx, setIdx] = useState(0);
  const current = cases[idx] ?? cases[0];
  const caseId = current?.id ?? 0;
  const title = current?.title ?? "";
  const isLast = idx >= cases.length - 1;

  /** Verdicts marked so far. Kept here rather than written per case so a
   * bulk run is ONE run in the results view, the way a person thinks of
   * it - and flushed on close as well as on finish, so walking away
   * half-way through does not throw away the verdicts already given. */
  const [records, setRecords] = useState<CaseRecord[]>([]);

  /** The pause the pane is at, since when, and the index of the case it
   * comes before. The case before it is banked; that case starts on
   * Continue. A run whose Batch 1 needs settings starts paused. */
  const [pausedAt, setPausedAt] = useState<{ reset: Pause; since: number; next: number } | null>(() => {
    const first = plan?.pauses?.find((p) => p.batch === 1 && p.before_case_id === cases[0]?.id);
    return first ? { reset: first, since: Date.now(), next: 0 } : null;
  });
  /** Each pause this run made, kept with the run. */
  const [resets, setResets] = useState<ResetRecord_Serialize[]>([]);

  /** Which browser to watch in. Remembered, because a person who prefers
   * Chrome prefers it every time - but only a name the picker can show:
   * anything else would leave the dropdown blank while Rust quietly fell
   * back to Edge, so the screen and the run would disagree. */
  const [browserName, setBrowserName] = useState(() => {
    const saved = localStorage.getItem("tcm-v2-autorun-browser");
    return BROWSERS.some((b) => b.value === saved) ? (saved as string) : "edge";
  });

  /** When the person started, not when the file happened to be written -
   * a twelve-case selection takes long enough that stamping it at the end
   * would sort the run under the wrong time. */
  const [startedAt] = useState(() => String(Date.now()));

  const script = useQuery({
    queryKey: ["autorun-script", caseId],
    queryFn: () => loadScript(caseId),
    retry: false,
  });

  const [opened, setOpened] = useState(false);
  const [busy, setBusy] = useState(false);
  /** Save and Close both write and both end the session, so exactly one
   * of them may be in flight. Without this, a backdrop click landing
   * while Save awaits its write starts a SECOND write from a shorter
   * record list - and `new_run_id` is millisecond-resolution, so the two
   * can collide on one filename and the shorter list wins. */
  const inFlight = useRef(false);
  const [saving, setSaving] = useState(false);
  /** A case's start is asking whether it needs a ruling: moving on would
   * drop the answer. */
  const [asking, setAsking] = useState(false);
  /** The browser is being reopened after a pause: nothing may run in it,
   * and Close stays available. */
  const [reopening, setReopening] = useState(false);
  const [results, setResults] = useState<Record<number, ActionOutcome[]>>({});
  /** The tab a step ran in, for a step that ran outside `main`. */
  const [stepTabs, setStepTabs] = useState<Record<number, string>>({});
  // The browser dialog each step met, kept on its record as a run keeps it.
  const [stepDialogs, setStepDialogs] = useState<Record<number, StepDialog>>({});
  // The page errors each step counted under `"page_errors": "flag"`; the
  // case's record carries their sum.
  const [stepPageErrors, setStepPageErrors] = useState<Record<number, number>>({});
  const [verdict, setVerdict] = useState("");
  const verdictLabelId = useId();
  const [note, setNote] = useState("");

  /** How many browsers this pane has successfully opened. A sign-in belongs
   * to a BROWSER, not to a case: keying it on the case would fire it at the
   * old window in the moment between moving on and the fresh one opening. */
  const [launches, setLaunches] = useState(0);
  const signedFor = useRef(0);
  // Mirrors `launches` for `signInAs` to read AFTER its await, when the
  // closure's own `launches` is frozen at whatever it was when that call
  // started - see the comment in `signInAs`.
  const launchRef = useRef(0);
  useEffect(() => {
    launchRef.current = launches;
  }, [launches]);
  /** Before this pane closes a browser or moves to another case: whatever
   * is still in flight for the one it leaves is dropped when it answers. */
  const leaveLaunch = () => {
    launchRef.current += 1;
  };
  const [signIn, setSignIn] = useState<{ state: "idle" | "working" | "done"; account: string; out: SignInOutcome | null }>({
    state: "idle",
    account: "",
    out: null,
  });
  /** The current case's preconditions, checked once per browser before its
   * sign-in. "blocked" carries the sentence: the case never signs in and
   * none of its steps can run. `notice` is said and the case goes on (the
   * checks were skipped while the Database Access module is off). */
  const [pre, setPre] = useState<{ state: "idle" | "checking" | "blocked"; reason: string; notice: string }>({
    state: "idle",
    reason: "",
    notice: "",
  });
  /** What was built before each case, by case id: a start and a replay both
   * add to it, and a later start of the same case finds the record there and
   * builds nothing, so it is only ever added to. */
  const [builtFor, setBuiltFor] = useState<Record<number, string[]>>({});
  const addBuilt = (id: number, names: string[] | undefined) => {
    if (!names?.length) return;
    setBuiltFor((prev) => ({ ...prev, [id]: [...new Set([...(prev[id] ?? []), ...names])] }));
  };
  const built = builtFor[caseId] ?? [];
  /** Beside it, what of that may not be on the Clean up list. */
  const [notListedFor, setNotListedFor] = useState<Record<number, string[]>>({});
  const addNotListed = (id: number, names: string[] | undefined) => {
    if (!names?.length) return;
    setNotListedFor((prev) => ({ ...prev, [id]: [...new Set([...(prev[id] ?? []), ...names])] }));
  };
  const notListed = notListedFor[caseId] ?? [];
  /** The application's own error messages closed while the case ran. */
  const [closedFor, setClosedFor] = useState<Record<number, Record<string, number>>>({});
  const addClosed = (id: number, more: ClosedErrors) => {
    const entries = Object.entries(more ?? {});
    if (!entries.length) return;
    setClosedFor((prev) => {
      const sum = { ...prev[id] };
      for (const [name, n] of entries) sum[name] = (sum[name] ?? 0) + (n ?? 0);
      return { ...prev, [id]: sum };
    });
  };
  const closedErrors = closedFor[caseId] ?? {};
  const hasClosedErrors = Object.keys(closedErrors).length > 0;

  // The failure screenshot on show, as a data URL, or null.
  const [shot, setShot] = useState<string | null>(null);
  const openShot = (name: string) =>
    unwrapStr(commands.autoRunShot(name))
      .then(setShot)
      .catch((e) => toast.error(`Could not open the screenshot: ${e.message ?? e}`));

  // The browser is a real Edge/Chrome process with a temp profile directory - it
  // has to be closed on every path that ends this session, not just the
  // ones the brief spells out (Close, Save). If the person navigates away
  // instead, this component unmounts without either firing, and the
  // process + its temp dir would otherwise leak for the rest of the app's
  // lifetime. `openedRef` (not state) means this effect's cleanup always
  // sees the latest answer without re-subscribing on every render, and the
  // `closedRef` guard stops it from ever firing twice (unmount racing an
  // in-flight explicit close).
  const openedRef = useRef(false);
  const closedRef = useRef(false);
  useEffect(() => {
    openedRef.current = opened;
  }, [opened]);
  /** Whether a replay this pane started is still going. */
  const replayGoing = useRef(false);
  useEffect(() => {
    return () => {
      // A replay this pane started ends with it. Stopping it is all: a
      // browser the pane never opened is left alone.
      if (replayGoing.current) void commands.autoRunStopReplay().catch(() => {});
      if (openedRef.current && !closedRef.current) {
        closedRef.current = true;
        void commands.autoRunCloseBrowser().catch(() => {});
      }
    };
  }, []);

  const openBrowser = async () => {
    setBusy(true);
    try {
      const r = await commands.autoRunOpenBrowser(browserName, setUpIn());
      if (r.status === "error") {
        toast.error(`Could not open the browser: ${r.error}`);
        return;
      }
      setOpened(true);
      setLaunches((n) => n + 1);
    } catch (e) {
      // The generated `typedError` wrapper rethrows when the IPC call itself
      // rejects with an Error (rather than resolving to {status: "error"}) -
      // without this catch that propagates as an unhandled rejection AND,
      // because setBusy(false) below never runs, leaves this button
      // permanently disabled with no explanation.
      toast.error(`Could not open the browser: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  /** What the case's trips said of the side goes on its notice, as an
   * unattended run records it: each distinct sentence once. */
  const addSide = (sentences: string[] = []) => {
    if (sentences.length === 0) return;
    setPre((p) => ({
      ...p,
      notice: sentences.reduce((n, s) => (n.includes(s) ? n : n ? `${n}; ${s}` : s), p.notice),
    }));
  };

  const runStep = async (stepNumber: number) => {
    const step = script.data?.steps.find((s) => s.step_number === stepNumber);
    if (!step) return;
    // A replay signed the browser in as another account (or opened it with
    // nobody signed in): this case signs in again before its next step.
    const own = script.data?.account ?? "";
    if (mustSignIn.current && own !== "") {
      if (!(await signInAs(own, false))) return;
    }
    setBusy(true);
    try {
      const r = await commands.autoRunStep(org, project, caseId, step, dbReadAccessOn(), setUpIn());
      if (r.status === "error") {
        // A no-save case whose guard could not be set up never runs
        // unguarded: Blocked, with the sentence, as an unattended run
        // records it - the same way a precondition blocks a case.
        if (r.error.startsWith(GUARD_NOT_SET_UP)) {
          setPre((p) => ({ state: "blocked", reason: r.error, notice: p.notice }));
          return;
        }
        toast.error(r.error);
        return;
      }
      setResults((prev) => ({ ...prev, [stepNumber]: r.data.outcomes }));
      addClosed(caseId, r.data.closed_errors);
      addSide(r.data.side_notes);
      const ranIn = r.data.tab;
      setStepTabs((prev) => {
        const { [stepNumber]: _gone, ...rest } = prev;
        return ranIn ? { ...rest, [stepNumber]: ranIn } : rest;
      });
      const counted = r.data.page_errors_seen;
      setStepPageErrors((prev) => ({ ...prev, [stepNumber]: counted }));
      const met = r.data.dialog;
      setStepDialogs((prev) => {
        const { [stepNumber]: _gone, ...rest } = prev;
        return met ? { ...rest, [stepNumber]: met } : rest;
      });
    } catch (e) {
      // See openBrowser above: a rethrown Error here would otherwise wedge
      // every "Run step N" button disabled for the rest of the session.
      toast.error(`Could not run step ${stepNumber}: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  /** Whether this case must sign in again before its next step: a replay
   * changed the browser's account under it (`autorun-session-changed`).
   * Cleared by a sign-in as the case's own account that succeeds. */
  const mustSignIn = useRef(false);
  const [resign, setResign] = useState<string | null>(null);

  /** Sign the browser in as `account`. True when it signed in. */
  const signInAs = async (account: string, afresh: boolean): Promise<boolean> => {
    // The Rust side takes one SESSION mutex per browser command, so this
    // result cannot land ON TOP of a browser close - it just queues behind
    // one. What it CAN do is land AFTER the pane has already moved on to
    // the next case's fresh browser (a new `launches`): `forLaunch` is
    // this render's value, frozen for the life of this call; `launchRef`
    // is mutable, so comparing them after the await tells whether this
    // result is still for the browser the person is looking at.
    const forLaunch = launches;
    setBusy(true);
    setSignIn({ state: "working", account, out: null });
    try {
      if (afresh) {
        // Still saved, the sign-in below would use it: stop and say why.
        const forgot = await commands.autoRunForgetSession(account, setUpIn());
        if (forgot.status === "error") throw new Error(forgot.error);
      }
      const r = await commands.autoRunSignIn(org, project, account, caseId, setUpIn());
      // Nobody was signed in: the case is Blocked, as a step's guard does.
      if (r.status === "error" && r.error.startsWith(GUARD_NOT_SET_UP)) {
        if (launchRef.current !== forLaunch) return false;
        setPre((p) => ({ state: "blocked", reason: r.error, notice: p.notice }));
        setSignIn({ state: "idle", account: "", out: null });
        return false;
      }
      const out: SignInOutcome =
        r.status === "error" ? { ok: false, detail: r.error, used_saved_session: false, steps: [] } : r.data;
      if (launchRef.current !== forLaunch) return false;
      addClosed(caseId, out.closed_errors);
      setSignIn({ state: "done", account, out });
      if (out.ok && account === (script.data?.account ?? "")) {
        mustSignIn.current = false;
        setResign(null);
      }
      return out.ok;
    } catch (e) {
      const detail = e instanceof Error ? e.message : String(e);
      if (launchRef.current === forLaunch) {
        setSignIn({ state: "done", account, out: { ok: false, detail, used_saved_session: false, steps: [] } });
      }
      return false;
    } finally {
      // A result for a launch the pane has already moved past must not
      // clear busy: a newer launch's own sign-in (or step) may genuinely
      // be running right now, and this stale call finishing must not
      // re-enable its buttons out from under it.
      if (launchRef.current === forLaunch) setBusy(false);
    }
  };

  // Once per browser, and only once the CURRENT case's script is in hand:
  // while the next case's script is still loading, `script.data` is
  // undefined (a new query key has no data yet), so this waits for it.
  // Also waits out `busy`: without it, this rests on effect timing alone
  // to never overlap a browser command already in flight (a step, another
  // sign-in) - an explicit guard instead of a lucky race.
  const scriptAccount = script.isSuccess ? (script.data?.account ?? "") : null;
  // A setup is prepared by the same check, after the preconditions and
  // before the sign-in: it makes the case's draft. So are a needed record
  // and a shared fixture, which the check builds when they are missing.
  const checksFirst =
    (script.data?.preconditions?.length ?? 0) > 0 ||
    (script.data?.needs_records?.length ?? 0) > 0 ||
    script.data?.setup != null ||
    /\{\{\s*fixture\./.test(JSON.stringify(script.data?.steps ?? []));
  useEffect(() => {
    if (!opened || launches === 0 || scriptAccount === null || busy) return;
    if (signedFor.current === launches) return;
    signedFor.current = launches;
    void beginCase(scriptAccount);
    // startCase and signInAs are recreated every render; the values below
    // are the only things that should start a case.
  }, [opened, launches, scriptAccount, checksFirst, busy]);

  /** Where a case starts: first the question of a reported divergence a
   * person has yet to rule on (the case is Blocked with its sentence and
   * never signs in), then the precondition check or the sign-in. */
  const beginCase = async (account: string) => {
    const forLaunch = launches;
    setBusy(true);
    setAsking(true);
    let sentence: string | null = null;
    try {
      const r = await commands.autoRunNeedsRuling(org, project, caseId);
      if (r.status === "ok") sentence = r.data;
    } catch {
      // Rust logs it; the run goes on.
    }
    if (launchRef.current !== forLaunch) return;
    setAsking(false);
    if (sentence) {
      setPre({ state: "blocked", reason: sentence, notice: "" });
      setBusy(false);
      return;
    }
    setBusy(false);
    if (checksFirst) {
      void startCase(account);
      return;
    }
    if (account === "") {
      setSignIn({ state: "idle", account: "", out: null });
      return;
    }
    void signInAs(account, false);
  };

  /** A case whose script has preconditions or a setup: the app checks them
   * first (and runs the setup), and signs the case in only when every one
   * is met. A case Blocked here keeps
   * the sentence as its reason, never signs in, and runs no step. */
  const startCase = async (account: string) => {
    const forLaunch = launches;
    const forCase = caseId;
    setBusy(true);
    setPre({ state: "checking", reason: "", notice: "" });
    let blocked: string | null;
    let notice = "";
    let stopped = false;
    let tooSoon: string | null = null;
    try {
      const r = await commands.autoRunCheckPreconditions(org, project, caseId, dbReadAccessOn(), setUpIn());
      if (r.status === "error") {
        blocked = `precondition could not be checked: ${r.error}`;
        if (r.error === STILL_PREPARING) tooSoon = r.error;
      } else {
        blocked = r.data.blocked;
        stopped = r.data.stopped === true;
        notice = r.data.notice ?? "";
        addBuilt(forCase, r.data.built);
        addNotListed(forCase, r.data.not_listed);
        addClosed(forCase, r.data.closed_errors);
      }
    } catch (e) {
      blocked = `precondition could not be checked: ${e instanceof Error ? e.message : String(e)}`;
    }
    // See signInAs: a result for a browser the pane has moved past is
    // dropped, and must not clear a newer launch's busy flag.
    if (launchRef.current !== forLaunch) return;
    // A stop is nobody's failure, and a start asked for too soon never
    // began: neither is Blocked, and neither signs in.
    if (stopped || tooSoon) {
      setPre({ state: "idle", reason: "", notice: "" });
      mustSignIn.current = true;
      setBusy(false);
      if (tooSoon) {
        toast.error(`Could not start the case: ${tooSoon}`);
        // Open browser starts it again.
        openedRef.current = false;
        setOpened(false);
        await commands.autoRunCloseBrowser().catch(() => {});
      }
      return;
    }
    if (blocked) {
      setPre({ state: "blocked", reason: blocked, notice: "" });
      setBusy(false);
      return;
    }
    setPre({ state: "idle", reason: "", notice });
    if (account === "") {
      setBusy(false);
      return;
    }
    await signInAs(account, false);
  };

  /** A replay to a step: going (with the step it is on, once the first
   * progress arrives), or ended with the sentence the app answered, said as
   * it is. */
  const [replay, setReplay] = useState<
    | { state: "going"; at: { step: number; of: number } | null }
    | { state: "ended"; kind: ReplayEnd["kind"]; sentence: string }
    | null
  >(null);
  /** The step a replay stopped before: every step below it ran in the
   * replay. 0 while nothing was replayed. */
  const [replayedTo, setReplayedTo] = useState(0);

  /** Replay this case's steps before `step` in the supervised browser, and
   * leave the pane on `step` with that browser as its own: the replay signed
   * the case in, so the pane does not sign in over it. */
  const startReplay = async (step: number) => {
    const wasOpen = opened;
    const forCase = caseId;
    replayGoing.current = true;
    setBusy(true);
    setReplay({ state: "going", at: null });
    // Listening before the replay starts, so its first step is never missed.
    // A listener that could not be set up costs the progress line, never the
    // replay.
    const unlisten = await events.autorunReplayProgress
      .listen((e) => {
        const p = e.payload;
        if (p.case_id !== forCase) return;
        setReplay((r) => (r?.state === "going" ? { state: "going", at: { step: p.step, of: p.of } } : r));
      })
      .catch(() => null);
    try {
      const r = await commands.autoRunReplayToStep(org, project, caseId, step, dbReadAccessOn(), setUpIn());
      if (r.status === "error") {
        setReplay(null);
        toast.error(`Could not open the browser: ${r.error}`);
        return;
      }
      const { end, sentence } = r.data;
      addBuilt(forCase, r.data.built);
      addNotListed(forCase, r.data.not_listed);
      addClosed(forCase, r.data.closed_errors);
      setReplay({ state: "ended", kind: end.kind, sentence });
      // A refusal never touched the browser this pane would close: whatever
      // is open belongs to someone else, and the pane leaves it alone.
      if (end.kind === "refused") return;
      // The browser closed under the replay and the app let it go: there is
      // no browser to call this pane's own, and the next step opens one.
      if (end.kind === "browser_gone") {
        // A failure before the browser closed keeps its rows.
        const { step: k, outcomes } = end.detail;
        if (outcomes.length > 0) setResults((prev) => ({ ...prev, [k]: outcomes }));
        openedRef.current = false;
        setOpened(false);
        return;
      }
      // The replay started the case afresh: the tabs its steps ran in,
      // outside main, are the ones the rows say, as a live step's are.
      setStepTabs(Object.fromEntries(r.data.tabs.map((t) => [t.step, t.tab])));
      openedRef.current = true;
      if (!wasOpen) {
        const launch = launchRef.current + 1;
        signedFor.current = launch;
        launchRef.current = launch;
        setLaunches(launch);
        setOpened(true);
      }
      if (end.kind === "ready") {
        setReplayedTo(end.detail.step);
        const notice = end.detail.notice;
        if (notice) setPre((p) => ({ ...p, notice }));
        addSide(r.data.side_notes);
      } else if (end.kind === "stopped_at") {
        const { phase, step: k, why, outcomes } = end.detail;
        if (phase === "sign_in") {
          // The sign-in's own record and its box, with Sign in again.
          setResults((prev) => ({ ...prev, [SIGN_IN_STEP]: outcomes }));
          setSignIn({
            state: "done",
            account: script.data?.account ?? "",
            out: { ok: false, detail: why, used_saved_session: false, steps: [] },
          });
          setReplayedTo(1);
        } else if (phase === "area") {
          setResults((prev) => ({ ...prev, [MODULE_STEP]: outcomes }));
          setReplayedTo(1);
        } else {
          setReplayedTo(k);
          if (outcomes.length > 0) setResults((prev) => ({ ...prev, [k]: outcomes }));
        }
      } else if (end.kind === "blocked") {
        // As a watched start blocks a case: never signed in, no step runs,
        // and a saved verdict carries Blocked with the sentence.
        setPre({ state: "blocked", reason: end.detail, notice: "" });
      } else {
        setReplayedTo(end.detail.step);
      }
      // A replay that stopped short still leaves the case on that side.
      if (end.kind !== "ready" && end.kind !== "blocked") addSide(r.data.side_notes);
    } catch (e) {
      setReplay(null);
      toast.error(`Could not open the browser: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      replayGoing.current = false;
      unlisten?.();
      setBusy(false);
    }
  };

  // A pane opened for a replay starts it once, at once - a tick after it
  // mounts, so a mount rehearsed and undone (React's StrictMode) never
  // starts one that its own unmount then stops.
  const replayStarted = useRef(false);
  useEffect(() => {
    if (replayTo === undefined || replayStarted.current) return;
    const t = setTimeout(() => {
      replayStarted.current = true;
      void startReplay(replayTo);
    }, 0);
    return () => clearTimeout(t);
    // Once per pane: startReplay is recreated every render.
  }, [replayTo]);

  // Another replay - the assistant's, say - may open the shared browser or
  // sign it in as another account. The pane shows that browser as its own
  // and never opens one over it; a change of account away from this case's
  // own is said, and this case signs in again before its next step. This
  // pane's own replay is not news: its answer says what it did.
  const ownAccount = useRef("");
  useEffect(() => {
    ownAccount.current = script.data?.account ?? "";
  }, [script.data?.account]);
  useEffect(() => {
    const un = events.autorunSessionChanged.listen((e) => {
      if (replayGoing.current) return;
      const { opened: isOpen, account } = e.payload;
      // The browser was let go (Release, or the app found it had closed):
      // this pane no longer calls it its own, and offers Open browser.
      if (!isOpen) {
        if (openedRef.current) {
          openedRef.current = false;
          setOpened(false);
        }
        return;
      }
      const own = ownAccount.current;
      const wasOpen = openedRef.current;
      if (isOpen && !openedRef.current) {
        const launch = launchRef.current + 1;
        signedFor.current = launch;
        launchRef.current = launch;
        openedRef.current = true;
        setLaunches(launch);
        setOpened(true);
        if (own !== "" && account !== own) mustSignIn.current = true;
      }
      if (account && own !== "" && account !== own) {
        mustSignIn.current = true;
        setResign(`the Auto Test browser was signed in as ${account} by a replay - sign in again before the next step`);
      }
      // Its sign-in was forgotten under this pane (the assistant's reset found
      // it gone): nobody is signed in now. A step's expire_session is never
      // said, so the steps after it still meet no session.
      if (!account && wasOpen && own !== "") {
        mustSignIn.current = true;
        setResign("the Auto Test browser is no longer signed in - sign in again before the next step");
      }
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, []);

  // Nothing is on disk until the run ends: what has run or been marked so
  // far, a pause between batches included, is lost if this pane closes.
  useHoldsUnsavedWork(
    records.length > 0 || Object.keys(results).length > 0 || replayedTo > 0 || verdict !== "" || note.trim() !== "",
  );

  /** The verdict in front of the person right now, as a record. */
  const pageErrorsSeen = Object.values(stepPageErrors).reduce((sum, n) => sum + n, 0);
  /** A step as the record keeps it: what it did, or that the replay ran it. */
  const stepRecord = (s: { step_number: number }) => ({
    step_number: s.step_number,
    // A step the replay ran has no outcomes of its own to keep: it is
    // saved as replayed, never as an empty step.
    outcomes:
      results[s.step_number] ??
      (s.step_number < replayedTo ? [{ ok: true, detail: REPLAYED_OUTCOME }] : []),
    ...(stepTabs[s.step_number] ? { tab: stepTabs[s.step_number] } : {}),
    ...(stepDialogs[s.step_number] ? { dialog: stepDialogs[s.step_number] } : {}),
  });
  // The clean-up is no step of the case: kept apart, as an unattended run
  // keeps it, and never sent as a step.
  const tidy = script.data?.steps.find((s) => s.cleanup === true);
  const currentRecord = (): CaseRecord => ({
    case_id: caseId,
    title,
    verdict,
    note,
    steps: [
      // A replay that stopped signing in or going to the area keeps those
      // outcomes where an unattended run keeps them, first.
      ...[SIGN_IN_STEP, MODULE_STEP].flatMap((n) =>
        results[n] ? [{ step_number: n, outcomes: results[n] }] : [],
      ),
      ...(script.data?.steps ?? []).filter((s) => s.cleanup !== true).map(stepRecord),
    ],
    ...(tidy ? { cleanup: stepRecord(tidy) } : {}),
    // A case its preconditions blocked says so the way an unattended run
    // does: proposed Blocked, with the sentence. The verdict stays theirs.
    ...(pre.state === "blocked" ? { proposed: "Blocked", reason: pre.reason } : {}),
    // Checks skipped while the Database Access module was off: said on the record
    // too, as an unattended run says it.
    ...(pre.notice ? { notice: pre.notice } : {}),
    ...(built.length ? { built } : {}),
    ...(notListed.length ? { not_listed: notListed } : {}),
    ...(hasClosedErrors ? { closed_errors: closedErrors } : {}),
    // Page errors a flagging script met, as an unattended run counts them.
    ...(pageErrorsSeen ? { page_errors_seen: pageErrorsSeen } : {}),
  });

  /** Every case starts from a clean browser. Keeping one profile across
   * the selection would let case 2 pass only because case 1 signed in -
   * a green that vanishes the moment the case is run on its own, which is
   * the one result a test runner must never produce. A relaunch that
   * fails drops back to the explicit button rather than leaving the
   * person driving a window that is no longer there. */
  const freshBrowser = async () => {
    leaveLaunch();
    await commands.autoRunCloseBrowser().catch(() => {});
    if (closedRef.current) return;
    try {
      const r = await commands.autoRunOpenBrowser(browserName, setUpIn());
      if (r.status === "error") throw new Error(r.error);
      // The pane closed while this one opened: nobody is left to close it.
      if (closedRef.current) {
        await commands.autoRunCloseBrowser().catch(() => {});
        return;
      }
      setLaunches((n) => n + 1);
    } catch (e) {
      setOpened(false);
      toast.error(
        `Could not open a fresh browser for the next case: ${
          e instanceof Error ? e.message : String(e)
        }`,
      );
    } finally {
      // An answer for the browser left behind was dropped without clearing
      // these: the new one (or none) starts clean.
      setBusy(false);
      setAsking(false);
      setSignIn({ state: "idle", account: "", out: null });
    }
  };

  const save = async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    try {
      const record = currentRecord();

      // More cases to go: bank this verdict and move on WITHOUT writing.
      // One selection is one run, so nothing reaches disk until the last
      // verdict is in (or the person walks away).
      if (!isLast) {
        setRecords((r) => [...r, record]);
        setResults({});
        setStepTabs({});
        setStepDialogs({});
        setStepPageErrors({});
        setVerdict("");
        setNote("");
        setSignIn({ state: "idle", account: "", out: null });
        setPre({ state: "idle", reason: "", notice: "" });
        const nextId = cases[idx + 1]?.id;
        const reset = plan?.pauses?.find((r) => r.before_case_id === nextId) ?? null;
        if (reset) {
          // A pause before the next batch: the case before has ended, its
          // browser closes, and the next case's opens only once the person
          // says Continue.
          leaveLaunch();
          await commands.autoRunCloseBrowser().catch(() => {});
          setPausedAt({ reset, since: Date.now(), next: idx + 1 });
          return;
        }
        setIdx((i) => i + 1);
        await freshBrowser();
        return;
      }

      if (!(await writeRun([...records, record]))) return;
      closedRef.current = true;
      // Only a browser this pane opened, or took as its own: a refused
      // replay leaves the shared one to whoever holds it.
      leaveLaunch();
      if (openedRef.current) await commands.autoRunCloseBrowser().catch(() => {});
      onClose();
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  };

  /** The record of the pause the pane is at, ended `outcome`. */
  const resetRecord = (at: { reset: Pause; since: number }, outcome: "continued" | "stopped"): ResetRecord_Serialize => ({
    before_case_id: at.reset.before_case_id,
    ...(at.reset.batch > 0 ? { batch: at.reset.batch } : {}),
    ...(at.reset.set.length > 0 ? { set: at.reset.set } : {}),
    names: at.reset.names,
    changed_by: at.reset.changed_by,
    waited_ms: Math.max(0, Date.now() - at.since),
    outcome,
  });

  /** Continue at a pause: the next case starts in a fresh browser. Before
   * Batch 1 nothing has opened yet, so the first case starts as usual. */
  const continueAfterReset = async () => {
    if (!pausedAt || inFlight.current) return;
    setResets((r) => [...r, resetRecord(pausedAt, "continued")]);
    setPausedAt(null);
    if (pausedAt.next === 0) return;
    setIdx(pausedAt.next);
    setReopening(true);
    try {
      await freshBrowser();
    } finally {
      setReopening(false);
    }
  };

  /** Stop at a reset point: the run ends there, as Close ends it, with every
   * case left recorded as not run and why. */
  const stopAtReset = async () => {
    if (!pausedAt || inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    try {
      const left: CaseRecord[] = cases.slice(pausedAt.next).map((c) => ({
        case_id: c.id,
        title: c.title,
        verdict: "",
        note: "",
        steps: [],
        reason: stoppedAtPause(pausedAt.reset.batch),
      }));
      if (!(await writeRun([...records, ...left], [...resets, resetRecord(pausedAt, "stopped")]))) return;
      closedRef.current = true;
      leaveLaunch();
      if (openedRef.current) await commands.autoRunCloseBrowser().catch(() => {});
      onClose();
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  };

  /** The one place a run reaches disk. Returns false when it did not, so
   * callers can leave the pane open rather than closing over a failure. */
  const writeRun = async (all: CaseRecord[], resetsToKeep: ResetRecord_Serialize[] = resets): Promise<boolean> => {
    if (all.length === 0) return true;
    const changed = changedCases.current.filter((n) => all.some((c) => c.case_id === n));
    let id: string;
    try {
      id = await commands.autoRunNewId();
    } catch (e) {
      toast.error(`Could not save the result: ${e instanceof Error ? e.message : String(e)}`);
      return false;
    }
    try {
      const r = await commands.autoRunSaveRun({
        id,
        pbi_id: pbiId,
        ...(suite ? { suite } : {}),
        started_at: startedAt,
        cases: all,
        ...(changed.length > 0 ? { changed_cases: changed } : {}),
        // Written only when the run paused at a reset point.
        ...(resetsToKeep.length > 0 ? { resets: resetsToKeep } : {}),
      }, setUpIn());
      if (r.status === "error") {
        toast.error(`Could not save the result: ${r.error}`);
        return false;
      }
    } catch (e) {
      // Same rethrow hazard as openBrowser/runStep: an Error out of the IPC
      // call would otherwise reject unhandled and leave the person staring
      // at a "Save result" click that appeared to do nothing.
      toast.error(`Could not save the result: ${e instanceof Error ? e.message : String(e)}`);
      return false;
    }
    toast.success(
      all.length === 1
        ? "Result saved on this machine."
        : `${all.length} results saved on this machine.`,
    );
    // What this run says about the project's quirks, counted once, here,
    // now that it is on disk - never from the review screen, whose saves
    // re-write a run already counted. Bookkeeping only: a failure to count
    // is logged on the Rust side and never stands in the way of the save.
    await commands.autoRunCountEvidence(org, project, id).catch(() => null);
    await invalidateRuns(queryClient);
    // Counting may have cleared a suspected-defect mark on a script; the
    // case rows read each script through their own query.
    await queryClient.invalidateQueries({ queryKey: ["autorun-script"] });
    return true;
  };

  const close = async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    try {
      // Verdicts already marked are not thrown away by walking off - and
      // that includes the one on the case in front of them, which the
      // buttons show as chosen even though Save was never pressed.
      const pending = verdict ? [...records, currentRecord()] : records;
      // A failed write keeps the pane open, the same as Save: closing over
      // it would drop every banked verdict with no way back.
      if (!(await writeRun(pending))) return;
      closedRef.current = true;
      // Only a browser this pane opened, or took as its own: a refused
      // replay leaves the shared one to whoever holds it.
      leaveLaunch();
      if (openedRef.current) await commands.autoRunCloseBrowser().catch(() => {});
      onClose();
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  };

  /** One action outcome per line, a failure in danger with its screenshot. */
  const outcomeLines = (list: ActionOutcome[]) => (
    <OutcomeGroups
      outcomes={list}
      line={(o, i) => (
        <p key={i} className={cn("mt-1 text-xs", o.ok ? "text-muted" : "text-danger")}>
          {o.detail}
          {o.screenshot && (
            <button
              type="button"
              aria-label={`Screenshot for action ${i + 1}`}
              className="ml-2 text-muted underline hover:text-accent"
              onClick={() => openShot(o.screenshot!)}
            >
              Screenshot
            </button>
          )}
        </p>
      )}
    />
  );

  return (
    // Walking away at a reset point ends the run there, as Stop does.
    <Modal onClose={pausedAt ? stopAtReset : close} className={`${MODAL_LARGE} space-y-4 overflow-y-auto p-4`}>
      <div className="flex items-baseline justify-between gap-3">
        <h2 className="min-w-0 text-sm font-semibold text-text">
          <span className="id-mono text-faint">#{pausedAt ? cases[pausedAt.next]?.id : caseId}</span>{" "}
          {pausedAt ? cases[pausedAt.next]?.title : title}
        </h2>
        {cases.length > 1 && (
          <span className="shrink-0 text-xs text-muted">
            Case {pausedAt ? pausedAt.next + 1 : idx + 1} of {cases.length}
          </span>
        )}
      </div>
      <BatchList plan={plan} currentId={pausedAt ? cases[pausedAt.next]?.id : caseId} />

      {pausedAt ? (
        <ResetNeededPanel
          reset={pausedAt.reset}
          remaining={cases.slice(pausedAt.next).map((c) => c.id)}
          titleOf={(id) => cases.find((c) => c.id === id)?.title}
          busy={saving}
          onContinue={() => void continueAfterReset()}
          onStop={() => void stopAtReset()}
        />
      ) : (
        <>
        {replay?.state === "going" && (
          <div className="flex items-center justify-between gap-2 rounded border border-border/60 px-2 py-1 text-xs">
            <span role="status" className="text-muted">
              {replay.at ? `replaying step ${replay.at.step} of ${replay.at.of}` : "Starting the replay"}
            </span>
            <Button
              size="sm"
              variant="outline"
              onClick={() => void commands.autoRunStopReplay().catch(() => {})}
            >
              Stop replay
            </Button>
          </div>
        )}
        {replay?.state === "ended" && (
          <p role="status" className={cn("rounded border border-border/60 px-2 py-1 text-xs", REPLAY_TONE[replay.kind])}>
            {replay.sentence}
          </p>
        )}
        {resign && (
          <p role="status" className="rounded border border-warning/40 px-2 py-1 text-xs text-warning">
            {resign}
          </p>
        )}

        {!opened ? (
          // A replay opens its own browser: nothing to pick while it goes.
          replay?.state === "going" ? null : (
          <div className="space-y-2 border-t border-border pt-4">
            <span className="block text-xs font-medium text-muted">
              Browser
            </span>
            <div className="flex flex-wrap items-center gap-2">
              <Select
                aria-label="Browser to run in"
                className="w-40"
                triggerClassName="h-8 py-0 text-xs"
                value={browserName}
                onChange={(e) => {
                  setBrowserName(e.target.value);
                  try {
                    localStorage.setItem("tcm-v2-autorun-browser", e.target.value);
                  } catch {
                    // storage unavailable - the choice lasts this session
                  }
                }}
              >
                {BROWSERS.map((b) => (
                  <option key={b.value} value={b.value}>
                    {b.label}
                  </option>
                ))}
              </Select>
              <Button
                size="sm"
                className="h-8 py-0"
                disabled={busy || Boolean(browserBlocked)}
                title={browserBlocked}
                onClick={openBrowser}
              >
                Open browser
              </Button>
            </div>
            <p className="text-xs text-muted">
              A real browser window opens with a fresh profile. Keep it beside this one and
              watch each step as it runs.
            </p>
          </div>
          )
        ) : (
          <div className="space-y-2">
            {pre.state === "checking" && (
              <p className="rounded border border-border/60 px-2 py-1 text-xs text-muted">
                Checking and preparing the data this case needs
              </p>
            )}
            {pre.notice && (
              <p role="status" className="rounded border border-warning/40 px-2 py-1 text-xs text-warning">
                {pre.notice}
              </p>
            )}
            {built.length > 0 && (
              <p role="status" className="rounded border border-border/60 px-2 py-1 text-xs text-muted">
                {builtLine(built)}
              </p>
            )}
            {notListed.length > 0 && (
              <p role="status" className="rounded border border-warning/40 px-2 py-1 text-xs text-warning">
                {notListedLine(notListed)}
              </p>
            )}
            {hasClosedErrors && (
              <p role="status" className="rounded border border-warning/40 px-2 py-1 text-xs text-warning">
                {closedErrorsLine(closedErrors)}
              </p>
            )}
            {pre.state === "blocked" && (
              <p role="status" className="rounded border border-border/60 px-2 py-1 text-xs text-danger">
                Blocked before step 1: {pre.reason}
              </p>
            )}
            {signIn.state !== "idle" && (
              <div className="rounded border border-border/60 px-2 py-1 text-xs">
                {signIn.state === "working" ? (
                  <span className="text-muted">Signing in as {signIn.account}</span>
                ) : (
                  <>
                    <div className="flex items-center justify-between gap-2">
                      <span className={signIn.out?.ok ? "text-success" : "text-danger"}>{signIn.out?.detail}</span>
                      <Button size="sm" variant="ghost" disabled={busy || reopening} onClick={() => signInAs(signIn.account, true)}>
                        Sign in again
                      </Button>
                    </div>
                    {!signIn.out?.ok && (signIn.out?.steps.length ?? 0) > 0 && (
                      <ul className="mt-1 space-y-0.5 text-faint">
                        {signIn.out?.steps.map((o, i) => (
                          <li key={i} className={o.ok ? "" : "text-danger"}>
                            {o.detail}
                          </li>
                        ))}
                      </ul>
                    )}
                  </>
                )}
              </div>
            )}
            <ul className="max-h-[55vh] space-y-2 overflow-y-auto">
              {results[MODULE_STEP] && (
                <li className="rounded-md border border-border p-2">
                  <span className="text-xs font-medium text-muted">Going to the area</span>
                  {outcomeLines(results[MODULE_STEP])}
                </li>
              )}
              {(script.data?.steps ?? []).map((s) => {
                // After a replay: the steps below where it stopped ran in it,
                // and the one it stopped before is the person's to run next.
                const replayed = s.step_number < replayedTo;
                const next = replayedTo > 0 && s.step_number === replayedTo;
                return (
                  <li
                    key={s.step_number}
                    aria-current={next ? "step" : undefined}
                    className={cn("rounded-md border p-2", next ? "border-accent" : "border-border")}
                  >
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-medium text-muted">
                        {s.cleanup === true ? "Clean-up" : `Step ${s.step_number}`}
                      </span>
                      <span className="text-[11px] text-faint">
                        {s.actions.length} action{s.actions.length === 1 ? "" : "s"}
                      </span>
                      {stepTabs[s.step_number] && (
                        <span className="text-[11px] text-muted">in tab {stepTabs[s.step_number]}</span>
                      )}
                      {replayed && <span className="text-[11px] text-success">replayed</span>}
                      {next && <span className="text-[11px] text-accent">next</span>}
                      <Button
                        className="ml-auto"
                        size="sm"
                        variant="outline"
                        disabled={busy || reopening || pre.state !== "idle"}
                        onClick={() => runStep(s.step_number)}
                      >
                        {s.cleanup === true ? "Run clean-up" : `Run step ${s.step_number}`}
                      </Button>
                    </div>
                    {outcomeLines(results[s.step_number] ?? [])}
                  </li>
                );
              })}
            </ul>
          </div>
        )}

        <div className="space-y-2 border-t border-border pt-4">
          <span id={verdictLabelId} className="block text-xs font-medium text-muted">
            Your verdict
          </span>
          <VerdictPicker value={verdict} onPick={setVerdict} labelledBy={verdictLabelId} />
          <Textarea
            aria-label="Result note"
            className="h-16 w-full text-xs"
            placeholder="What you saw (optional)"
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
        </div>

        <div className="flex flex-wrap justify-end gap-2">
          <Button variant="ghost" size="sm" disabled={saving} onClick={close}>
            <IconCancel aria-hidden />
            Close
          </Button>
          <Button
            size="sm"
            // Not the whole `busy` flag - Close must stay available while a
            // sign-in runs, the mutex makes that safe. Blocked here so a
            // verdict is never banked before its own case finished preparing and
            // signing in.
            disabled={
              !verdict || saving || asking || reopening || signIn.state === "working" || pre.state === "checking"
            }
            onClick={save}
          >
            <IconConfirm aria-hidden />
            {isLast ? "Save result" : "Save and next case"}
          </Button>
        </div>
        </>
      )}

      {shot && (
        // max-h-full, not a vh: the backdrop starts below the title bar, so
        // 90vh of the window no longer fits inside it.
        <Modal onClose={() => setShot(null)} className="max-h-full max-w-5xl overflow-auto p-3">
          <img src={shot} alt="Screenshot of the failed action" className="max-w-full" />
        </Modal>
      )}
    </Modal>
  );
}
