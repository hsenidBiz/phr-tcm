// Supervised and unattended auto-run: the app drives a real Edge window
// through a case's steps, either with a person watching and deciding the
// verdict, or unattended with the machine proposing one.
//
// Nothing a script or a run does reaches Azure DevOps by itself. A
// person reviewing a finished run and pressing Send (`RunReview`) is the
// one door out - see `autorun::publish` on the Rust side.

import { GROUP_HEADER_ROW } from "../../components/ui/group-header";
import { ChevronDown, ChevronRight } from "lucide-react";
import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useMemo, useRef, useState, useSyncExternalStore, type ComponentProps, type KeyboardEvent } from "react";
import { ListSkeleton } from "../../components/ui/list-skeleton";
import { createPortal } from "react-dom";
import { sidebarCollapsedSnapshot, stickyLeftPx, subscribeSidebar } from "../../lib/sidebarState";
import { commands, events, type AutorunResetNeeded, type Divergence, type PlanView } from "../../bindings";
import { loadScript } from "../../lib/scriptBatch";
import { Checkbox } from "../../components/ui/checkbox";
import { ListToolbar, ToolbarSwitch } from "../../components/ui/list-toolbar";
import MoreActionsMenu from "../../components/MoreActionsMenu";
import { Collapse, useSettled } from "../../components/ui/collapse";
import { groupIndices } from "../../lib/grouping";
import { usePersistedStringSet } from "../../lib/collapsedGroups";
import { Button } from "../../components/ui/button";
import ActionDock from "../../components/ActionDock";
import { useFieldRefs } from "../../hooks/useFieldRefs";
import { loadFieldPrefs } from "../../lib/fieldPrefs";
import { caseNow, useCaseChanges } from "./CaseChanged";
import { cn } from "../../lib/cn";
import { useDiscoveryActive } from "../../lib/discoveryActive";
import { unwrap, unwrapStr } from "../../lib/ipc";
import { scopeKey, scopeTitle, suiteRefOf, toRunScope, type Scope } from "../../lib/scope";
import {
  IconCancel,
  IconClearScripts,
  IconCollapseAll,
  IconExpandAll,
  IconExport,
  IconImport,
  IconRun,
  IconSetOrder,
  IconUnattended,
} from "../../lib/actionIcons";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "../../lib/toast";
import { useAutoRunMode } from "./useAutoRunMode";
import { logUi } from "../../lib/uiLog";
import {
  cancelRunSetup,
  clearReviewRequest,
  onRunEnded,
  openRunSetup,
  runBlockedReason,
  runIsGoing,
  unattendedRunGoing,
  useBackgroundRun,
} from "../../lib/backgroundRun";
import { Modal } from "../../components/ui/modal";
import CaseCard from "./CaseCard";
import CaseSearch, { matchesSearch } from "./CaseSearch";
import ExecutionOrderDialog from "./ExecutionOrderDialog";
import { requestPlaywrightExport } from "../../lib/playwrightExport";
import { useModule } from "../../lib/modules";
import ResetNeededPanel from "./ResetNeededPanel";
import NetworkWaitPanel from "./NetworkWaitPanel";
import AssistantsCard from "./AssistantsCard";
import RecordingsCard from "./RecordingsCard";
import WaitingForYou from "./WaitingForYou";
// Recent activity (./RecentActivity) is built and tested but not shown: the
// owner is still deciding where on Auto Test it belongs (2026-11-13).
import { clearAutoRunFocus, useAutoRunFocus } from "../../lib/autoRunFocus";
import { fetchPlan, pauseHeading } from "./plan";
import PastRuns from "./PastRuns";
import RunPane from "./RunPane";
import RunReview from "./RunReview";
import ScriptEditor from "./ScriptEditor";
import SetupPanel, { useAutoRunSetup } from "./SetupPanel";
import SetupColumn from "./SetupColumn";
import PlaywrightNeededDialog, { usePlaywrightNotice } from "./PlaywrightNeededDialog";
import { CaseChangedToggle, HasScriptToggle, ResultToggleRow, SuspectedDefectToggle } from "./ResultFilterRow";
import {
  RESULT_BUCKETS,
  lastRecords,
  lastResultFor,
  lastResults,
  lastResultWithFlaky,
  type LastResult,
  type ResultFilter,
} from "./verdicts";
import { useFlakyMarks } from "./flaky";
import type { AutoRunTab } from "./useAutoRunReadiness";
import { activeEnvIdSnapshot } from "../../lib/activeEnv";
import { pickInSameEnvironment, useOnEnvironmentSwitch } from "../../hooks/useOnEnvironmentSwitch";

/** The screen's tabs, in order. The arrow keys walk this list. Setup is
 * not one: it is a panel beside the Test cases list. */
/** The content on the left, the Setup panel on the right; stacked (panel
 * first) until the area's own width has room for both: 69rem is the list's
 * 44rem minimum, a 1rem gap and the panel's 24rem minimum. */
const TWO_COLUMNS =
  "grid gap-4 @min-[69rem]:grid-cols-[minmax(0,1fr)_clamp(24rem,28%,30rem)] @min-[69rem]:items-start";

const TABS: { id: AutoRunTab; label: string }[] = [
  { id: "cases", label: "Test cases" },
  { id: "runs", label: "Past runs" },
];

// How many imported case ids the success toast spells out before it falls
// back to a count - the same shape as the assigned-work notification
// summary. A 60-case import naming every one of them is unreadable.
const MAX_IDS_IN_TOAST = 10;

/** The filter that lets every case through. */
const NO_FILTER: ReadonlySet<LastResult> = new Set();
/** No card open. */
const NONE_OPEN: ReadonlySet<number> = new Set();
/** One shared empty list, so a card with no divergence is not redrawn. */
const EMPTY: Divergence[] = [];

export default function AutoRun({
  org,
  project,
  adoProject = project,
  scope,
  onOpenPlaywright,
  onOpenModules,
  onOpenFixtures,
}: {
  org: string;
  /** The project Auto Test's files belong to (the application under test):
   * the home project while the projects show together. */
  project: string;
  /** The project the PBI belongs to: where results are sent in Azure
   * DevOps. The same as `project` unless the projects show together. */
  adoProject?: string;
  /** What Auto Test is on: a PBI's cases, a test suite's, or nothing yet. */
  scope: Scope | null;
  /** The Playwright tab, for the "Playwright is needed" dialog. */
  onOpenPlaywright?: () => void;
  /** Modules in Settings, for the same dialog when the module is off. */
  onOpenModules?: () => void;
  /** The API Templates screen on its Fixtures tab, for the Setup panel's
   * Fixtures row. */
  onOpenFixtures?: () => void;
}) {
  const { prefs } = useFieldRefs(org, project);

  // The scope in the three shapes the screen needs: the PBI (null for a
  // suite), the suite a saved run would carry, and the key that tells one
  // scope from another everywhere a "which PBI" check used to be.
  const pbi = scope?.kind === "pbi" ? scope.pbi : null;
  const suiteScope = scope?.kind === "suite" ? scope.suite : null;
  const suiteRef = suiteScope ? suiteRefOf(suiteScope) : null;
  const sKey = scope ? scopeKey(scope) : null;
  const runScope = scope ? toRunScope(scope) : null;

  const cases = useQuery({
    queryKey: ["autorun-cases", org, sKey, prefs.moduleRef, prefs.preconditionsRef],
    queryFn: () =>
      unwrap(
        suiteScope
          ? commands.suiteTestCasesFull(
              org,
              suiteScope.project || adoProject,
              suiteScope.planId,
              suiteScope.suiteId,
              prefs.moduleRef,
              prefs.preconditionsRef,
            )
          : commands.pbiTestCasesFull(org, pbi!.id, prefs.moduleRef, prefs.preconditionsRef),
      ),
    enabled: Boolean(org && scope),
    retry: false,
  });

  // One script lookup per case, so the list can say which are drivable.
  // `combine` hands back just each script, and TanStack keeps the array the
  // same object while no script has changed - the readiness check reads
  // it, and would otherwise redo its work on every render.
  const scriptQueries = (cases.data ?? []).map((c) => ({
    queryKey: ["autorun-script", c.id],
    queryFn: () => loadScript(c.id),
    retry: false,
  }));
  const scripts = useQueries({
    queries: scriptQueries,
    combine: (results) => results.map((q) => q.data),
  });
  /** Whether every listed case's script lookup has answered (or failed).
   * The same queries, so nothing is read twice; a boolean, so it only
   * changes once. Until then a case without a script may just not be read
   * yet. */
  const scriptsRead = useQueries({
    queries: scriptQueries,
    combine: (results) => results.every((q) => !q.isPending),
  });

  // Which scripted cases were edited in Azure DevOps since their script was
  // written. Asked only once the field preferences are known: until then
  // there is no telling whether the project has a prerequisites field.
  const fieldsKnown = loadFieldPrefs(org, project) !== null;
  const { changes: caseChanges, compared } = useCaseChanges({
    org,
    project,
    scope: sKey,
    cases: (cases.data ?? []).filter((_, i) => scripts[i]),
    casesUpdatedAt: cases.dataUpdatedAt,
    preconditionsRef: prefs.preconditionsRef,
    // Never against cases about to be replaced, or a reading that failed.
    ready: scriptsRead && fieldsKnown && !cases.isFetching && !cases.isError,
  });

  // Reported divergences: local data that changes under the app (an
  // assistant reports, a save closes), so a plain query.
  const divergenceList = useQuery({
    queryKey: ["autorun-divergences", org, project],
    queryFn: () => unwrapStr(commands.autoRunLoadDivergences(org, project)),
    enabled: Boolean(org && project),
    retry: false,
  });
  const divergencesByCase = useMemo(() => {
    const out: Record<number, Divergence[]> = {};
    for (const d of divergenceList.data ?? []) (out[d.case_id] ??= []).push(d);
    return out;
  }, [divergenceList.data]);

  const [editing, setEditing] = useState<number | null>(null);
  // The case whose suspected-defect Clear is waiting on Keep / Clear.
  const [confirmingClear, setConfirmingClear] = useState<number | null>(null);
  const [clearScriptsOpen, setClearScriptsOpen] = useState(false);
  // Both questions are about the scripts of the environment before.
  useOnEnvironmentSwitch(() => {
    setConfirmingClear(null);
    setClearScriptsOpen(false);
  });
  const queryClient = useQueryClient();
  /** Whether the assistant's discovery holds the Auto Test browser. */
  const discovering = useDiscoveryActive();

  /** What the Setup panel reports, and whether a run has what it needs. */
  const setup = useAutoRunSetup({ org, project, scripts });
  const { readiness, essentialsSettled } = setup;

  /** Which tab shows. The screen always opens on Test cases; after that
   * only the person's clicks, and a review closing, move it. */
  const [tab, setTab] = useState<AutoRunTab>("cases");
  const sidebarCollapsed = useSyncExternalStore(subscribeSidebar, sidebarCollapsedSnapshot);
  const shown = tab;
  /** Past runs' result filter. Here rather than in the panel, which is not
   * mounted while another tab shows - the choice outlives it. */
  const [runsFilter, setRunsFilter] = useState<ResultFilter>("All");

  /** Whether the Setup panel shows its full rows. `null` until the screen
   * has decided, once: open when something a run cannot go without is
   * missing, shut otherwise. After that only the person's toggle moves
   * it, so setup that changes later never springs it open under anyone. */
  const [panelChoice, setPanelChoice] = useState<boolean | null>(null);
  useEffect(() => {
    if (panelChoice === null && essentialsSettled) setPanelChoice(readiness.essentialMissing);
  }, [panelChoice, essentialsSettled, readiness.essentialMissing]);
  // The render that first knows the answer shows it, rather than one frame
  // of the other state before the effect stores it.
  const panelOpen = panelChoice ?? (essentialsSettled ? readiness.essentialMissing : false);

  // The update that gave each environment its own folder leaves one notice,
  // which is read and removed here, so it is said once. A one-shot read: it
  // is not data the screen shows, so it is not cached.
  // The toast is not tied to this mount: a development double-run of the
  // effect would otherwise read the note and drop it.
  useEffect(() => {
    commands
      .autoRunMigrationNote()
      .then((note) => {
        if (note) toast.info(note);
      })
      .catch(() => {});
  }, []);

  const tabIds = useId();
  const tabRefs = useRef<Partial<Record<AutoRunTab, HTMLButtonElement | null>>>({});
  /** Set when a closing review sends the person to Past runs: the button
   * they pressed to open it is gone by then (the run that opened it was
   * on Test cases), so focus would fall to the page. */
  const [focusRunsTab, setFocusRunsTab] = useState(false);
  useEffect(() => {
    if (!focusRunsTab) return;
    tabRefs.current.runs?.focus();
    setFocusRunsTab(false);
  }, [focusRunsTab]);
  /** Arrow keys move between the tabs (wrapping), Home and End go to the
   * ends - and the chosen tab takes the focus, as a tab list's should. */
  const onTabKey = (e: KeyboardEvent<HTMLButtonElement>, i: number) => {
    // Alt+Left is the browser's "back" (and Ctrl/Meta+Arrow are other
    // shortcuts' too): a tab list only answers the bare keys.
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const last = TABS.length - 1;
    const next =
      e.key === "ArrowRight"
        ? i === last
          ? 0
          : i + 1
        : e.key === "ArrowLeft"
          ? i === 0
            ? last
            : i - 1
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? last
              : null;
    if (next === null) return;
    e.preventDefault();
    const id = TABS[next].id;
    pickTab(id);
    tabRefs.current[id]?.focus();
  };

  /** The run count on the Past runs tab. The same query PastRuns reads, so
   * a saved or cleared run moves the count without that tab being open. */
  const runs = useQuery({
    queryKey: ["autorun-runs"],
    queryFn: () => commands.autoRunListRuns(),
    retry: false,
  });
  const runCount = runs.data ? runs.data.length : null;
  // "Export to Playwright" belongs to the Playwright module: no item while it is off.
  const playwrightOn = useModule("playwright");
  // Once per app start, when no Playwright repo is set (also refreshes the
  // assistant's agent files, which is why it is asked on every mount).
  const playwrightNotice = usePlaywrightNotice();
  const playwrightNeeded = playwrightNotice.open && (
    <PlaywrightNeededDialog
      playwrightOn={playwrightOn}
      gone={playwrightNotice.gone}
      onOpenPlaywright={() => onOpenPlaywright?.()}
      onOpenModules={() => onOpenModules?.()}
      onClose={playwrightNotice.close}
    />
  );

  /** One file, many cases - the shape `save_autorun_script` writes, so an
   * assistant's whole-PBI output imports in one go. Every script
   * query is invalidated afterwards, or the rows would keep offering "Add
   * script" and no Run for the cases that just gained one.
   *
   * The path goes to Rust rather than reading the file here and sending
   * its contents: `readFileB64` + `atob` decodes to a latin-1 binary
   * string, so any non-ASCII byte (an accent, a curly quote) came out
   * mojibake, and a UTF-8 BOM made the JSON look corrupt before it ever
   * reached the parser. Rust reads the bytes itself now, the same way
   * the test-case JSON importer does. */
  const importScripts = useMutation({
    mutationFn: async () => {
      const askedIn = activeEnvIdSnapshot();
      const path = await pickInSameEnvironment(() =>
        open({
          multiple: false,
          filters: [{ name: "Action scripts", extensions: ["json"] }],
        }),
      );
      if (typeof path !== "string") return null;
      const r = await commands.autoRunImportScripts(org, project, path, askedIn);
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
    onSuccess: async (ids) => {
      if (!ids) return;
      await queryClient.invalidateQueries({ queryKey: ["autorun-script"] });
      const shown = ids.slice(0, MAX_IDS_IN_TOAST);
      const rest = ids.length - shown.length;
      const caseList = `${shown.join(", ")}${rest > 0 ? `, and ${rest} more` : ""}`;
      toast.success(
        `Imported ${ids.length} script${ids.length === 1 ? "" : "s"} (case${
          ids.length === 1 ? "" : "s"
        } ${caseList}).`,
      );
    },
    // The generated `typedError` wrapper rethrows when the IPC call itself
    // rejects with an Error (rather than resolving to {status: "error"}) -
    // react-query's mutation still routes that here, same as an explicit
    // throw above, so this is the one place that needs to handle it.
    onError: (e) => toast.error(`Could not import that file: ${e.message}`),
  });
  /** The case ids queued for a run. `null` means no run is open. */
  const [running, setRunning] = useState<number[] | null>(null);
  /** The unattended run lives in lib/backgroundRun, not here: it outlives
   * this screen. Its window is mounted at App level. */
  const background = useBackgroundRun();
  /** One run at a time: while the store holds a run going (or paused at a
   * reset point), every Run button here waits for it. */
  const runGoing = unattendedRunGoing(background);
  /** Why every way of starting a run here waits, when it does: a run going,
   * or the assistant's discovery holding the browser. Said in the title. */
  const runBlocked = runBlockedReason(background, discovering);
  const { mode, loading: modeLoading } = useAutoRunMode();
  /** Simple leaves out the authoring actions; until the mode is known the screen is Advanced. */
  const simple = !modeLoading && mode === "simple";
  /** The plan the supervised pane pauses by at each reset point. */
  const [runPlan, setRunPlan] = useState<PlanView | null>(null);
  /** An unattended run paused at a reset point that the store does not
   * know: one this app did not start in this session (the window was
   * reloaded while it ran). A run the store holds has its pause shown by
   * its own window, reopened from the title-bar pill, so this stands
   * aside for it and the two never show at once. The run waits with no
   * time limit, so it is found again here. */
  const [waitingReset, setWaitingReset] = useState<AutorunResetNeeded | null>(null);
  const [answeringReset, setAnsweringReset] = useState(false);
  useEffect(() => {
    if (runGoing) {
      setWaitingReset(null);
      return;
    }
    let live = true;
    commands
      .autoRunWaitingReset()
      .then((r) => {
        if (live && r) setWaitingReset(r);
      })
      .catch(() => {});
    const un = events.autorunResetNeeded.listen((e) => {
      if (live) setWaitingReset(e.payload);
    });
    return () => {
      live = false;
      un.then((f) => f()).catch(() => {});
    };
  }, [runGoing]);
  /** An unattended run waiting for the company network that the store does
   * not hold (see above): its panel is shown here, from the event alone. */
  const [orphanNetworkWait, setOrphanNetworkWait] = useState<{ runId: string; giveUpAfterS: number; since: number } | null>(
    null,
  );
  useEffect(() => {
    if (runGoing) {
      setOrphanNetworkWait(null);
      return;
    }
    let live = true;
    let told = false;
    // A wait that began while this screen was away: read it back once.
    commands
      .autoRunWaitingNetwork()
      .then((w) => {
        if (live && !told && w) {
          setOrphanNetworkWait({
            runId: w.run_id,
            giveUpAfterS: w.waited_s + w.give_up_in_s,
            since: Date.now() - w.waited_s * 1000,
          });
        }
      })
      .catch(() => {});
    const un = events.autorunNetworkWait.listen((e) => {
      if (!live) return;
      told = true;
      const w = e.payload;
      setOrphanNetworkWait(
        w.waiting ? { runId: w.run_id, giveUpAfterS: w.give_up_after_s, since: Date.now() } : null,
      );
    });
    return () => {
      live = false;
      un.then((f) => f()).catch(() => {});
    };
  }, [runGoing]);
  const answerWaitingReset = async (continueRun: boolean) => {
    if (!waitingReset) return;
    setAnsweringReset(true);
    try {
      const r = await commands.autoRunAnswerReset(waitingReset.run_id, continueRun);
      if (r.status === "error") logUi(`auto-run: the reset answer was refused: ${r.error}`);
    } catch (e) {
      logUi(`auto-run: the reset answer failed: ${e instanceof Error ? e.message : String(e)}`);
    }
    setWaitingReset(null);
    setAnsweringReset(false);
  };
  /** The Execution order dialog, with the cases it orders. */
  const [orderingOpen, setOrderingOpen] = useState(false);
  /** The run id under review, or null while no review dialog is open. An
   * unattended run opens straight into this once it finishes - see the
   * review request below. */
  const [reviewing, setReviewing] = useState<string | null>(null);
  /** Replay to step N, pressed in Past runs or the review: the supervised
   * pane opens on the case (`running`) and replays it up to `step`. The
   * title is the run's, for a case no longer listed under this PBI. */
  const [replayTo, setReplayTo] = useState<{ caseId: number; title: string; step: number } | null>(null);
  const replayCase = (caseId: number, title: string, step: number) => {
    // One run at a time: the buttons say so, and this is the backstop.
    if (runIsGoing()) return;
    // The review is a dialog of its own: closing it leaves the pane in front.
    setReviewing(null);
    setReplayTo({ caseId, title, step });
    setRunning([caseId]);
  };
  /** Ticked cases, by id. A bulk run is these, in list order. */
  const [selected, setSelected] = useState<Set<number>>(new Set());
  // A finished unattended run has run the selection, whether its window was
  // open or not: leaving it ticked invites a second run of cases that were
  // just decided.
  useEffect(
    () =>
      onRunEnded((e) => {
        if (e.ok) setSelected(new Set());
      }),
    [],
  );
  /** A finished run's review, handed over by the store: straight into it
   * when its window was open at the finish, and on Past runs when the
   * person pressed Review on the pill or the toast. App has already brought
   * the screen to the run's PBI. */
  const reviewRequest = background.review;
  useEffect(() => {
    if (!reviewRequest || !scope || scopeKey(reviewRequest.scope) !== scopeKey(scope) || reviewRequest.org !== org) return;
    clearReviewRequest();
    if (reviewRequest.toPastRuns) setTab("runs");
    setReviewing(reviewRequest.runId);
  }, [reviewRequest, scope, org]);
  // A run window still on its setup belongs to the PBI it was opened for:
  // another PBI, or leaving the screen, cancels it. A run that started
  // carries on.
  useEffect(() => () => cancelRunSetup(), [sKey]);
  const [grouped, setGrouped] = useState(
    () => localStorage.getItem("tcm-v2-autorun-group") === "on",
  );
  const [collapsed, toggleCollapsed] = usePersistedStringSet("tcm-v2-autorun-collapsed");
  /** The last results the Test cases tab shows. Empty is every case. Lives
   * here, not in the tab, so it outlasts a trip to another tab and is gone
   * once the screen is left. */
  const [lastFilter, setLastFilter] = useState<ReadonlySet<LastResult>>(new Set());
  /** Only the cases marked as a suspected defect. Kept like the filter above. */
  const [defectsOnly, setDefectsOnly] = useState(false);
  /** Only the cases whose test case changed. */
  const [changedOnly, setChangedOnly] = useState(false);
  /** Only the cases that already have a script. A view choice remembered
   * per project (a project with no scripts yet has nothing to show under
   * it), as the set of "org/project" keys it is on for. */
  const [scriptedOnlyIn, toggleScriptedOnlyIn] = usePersistedStringSet("tcm-v2-autorun-scripted-only");
  const projectKey = `${org}/${project}`;
  const scriptedOnly = scriptedOnlyIn.has(projectKey);
  /** What the search box holds. Lives here for the same reason as the
   * filter, and is not saved. The box is in the Test cases tab's toolbar,
   * so it only exists while that tab is shown. */
  const [search, setSearch] = useState("");
  /** A tab the person picks. Going to Past runs empties the search, which
   * only ever narrows the case list: left there it would read as filtering
   * runs it does not touch. */
  const pickTab = (id: AutoRunTab) => {
    if (id === "runs") setSearch("");
    setTab(id);
  };
  /** The open cards, per PBI, while the screen is mounted. Not saved: a
   * list that comes back half open on the next visit reads as clutter. */
  const [openCards, setOpenCards] = useState<Record<string, ReadonlySet<number>>>({});
  const openHere = (sKey && openCards[sKey]) || NONE_OPEN;
  const setOpenHere = (change: (prev: ReadonlySet<number>) => ReadonlySet<number>) => {
    if (!sKey) return;
    const key = sKey;
    setOpenCards((all) => ({ ...all, [key]: change(all[key] ?? NONE_OPEN) }));
  };
  const toggleCard = (id: number) =>
    setOpenHere((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const expandAll = (ids: number[]) => setOpenHere((prev) => new Set([...prev, ...ids]));
  const collapseAll = () => setOpenHere(() => NONE_OPEN);

  const rows = cases.data ?? [];

  // A case a bell notice or a link asked to see: the Test
  // cases tab, the card open and ringed for a moment, scrolled into view.
  // It waits for the PBI it belongs to and for that PBI's cases to load.
  const focus = useAutoRunFocus();
  const [highlightId, setHighlightId] = useState<number | null>(null);
  useEffect(() => {
    if (!focus || focus.kind !== "case") return;
    if (!scope) {
      clearAutoRunFocus();
      return;
    }
    if (cases.isError) {
      clearAutoRunFocus();
      return;
    }
    if (!cases.data) return;
    clearAutoRunFocus();
    if (!cases.data.some((c) => c.id === focus.caseId)) return;
    setTab("cases");
    setSearch("");
    setOpenHere((prev) => new Set([...prev, focus.caseId]));
    setHighlightId(focus.caseId);
  }, [focus, scope, cases.data, cases.isError]);
  useEffect(() => {
    if (highlightId === null) return;
    document.querySelector(`[data-case-id="${highlightId}"]`)?.scrollIntoView?.({ block: "center" });
    const t = setTimeout(() => setHighlightId(null), 3000);
    return () => clearTimeout(t);
  }, [highlightId]);

  const settled = useSettled(rows.length > 0);
  /** Each case's result in the newest run that holds it - the runs Past
   * runs lists, so the two tabs never disagree. */
  const last = useMemo(() => lastResults(runs.data ?? []), [runs.data]);
  /** The same newest run for each case, with its record: an open card's
   * last-run downloads come from the run its result came from. */
  const lastRec = useMemo(() => lastRecords(runs.data ?? []), [runs.data]);
  /** Until the runs are read there is nothing to filter by, and if they
   * cannot be read there never will be: either way every case shows. */
  const runsReady = runs.data !== undefined;
  const runsFailed = runs.isError && !runsReady;
  const activeFilter: ReadonlySet<LastResult> = runsReady ? lastFilter : NO_FILTER;
  /** Cases the person marked Flaky: a last result of Failed on one reads
   * Flaky, and is counted so rather than as failed (as Past runs counts it). */
  const flakyIds = useFlakyMarks();
  const lastOf = (i: number): LastResult => lastResultWithFlaky(lastResultFor(last, rows[i].id), rows[i].id, flakyIds);
  /** How many of ALL the rows each result holds, whatever is pressed. */
  const lastCounts = [...RESULT_BUCKETS, "Flaky" as const].reduce(
    (acc, b) => ({ ...acc, [b]: rows.filter((_, i) => lastOf(i) === b).length }),
    {} as Record<LastResult, number>,
  );
  /** The rows the filters and the search let through, by index in `rows`.
   * Everything that acts on "what is shown" (Select all shown, a group's
   * Select all, the selection itself) reads this one list. */
  const hasDefect = (i: number) => Boolean(scripts[i]?.suspected_defect);
  const defectCount = rows.filter((_, i) => hasDefect(i)).length;
  const changedCount = rows.filter((c) => caseChanges.has(c.id)).length;
  const hasScript = (i: number) => Boolean(scripts[i]);
  const scriptedCount = rows.filter((_, i) => hasScript(i)).length;
  const shownIdx = rows.flatMap((c, i) =>
    (activeFilter.size === 0 || activeFilter.has(lastOf(i))) &&
    (!defectsOnly || hasDefect(i)) &&
    (!changedOnly || caseChanges.has(c.id)) &&
    (!scriptedOnly || hasScript(i)) &&
    matchesSearch(c, search, [scripts[i]?.area])
      ? [i]
      : [],
  );
  const shownIds = new Set(shownIdx.map((i) => rows[i].id));
  /** Same title-prefix grouping View Test Cases uses, so a person reading
   * both screens is reading one idea. */
  const allGroups = useMemo(
    () => (grouped ? groupIndices(rows.map((c) => c.title)) : []),
    [grouped, rows],
  );
  /** A group keeps only its shown rows, and one with none is gone. */
  const groups = allGroups
    .map((g) => ({ ...g, indices: g.indices.filter((i) => shownIds.has(rows[i].id)) }))
    .filter((g) => g.indices.length > 0);
  /** The Module values of the loaded cases, for the Areas dialog's
   * picker. A person can still type one that is not here. */
  const caseModules = useMemo(
    () =>
      Array.from(new Set(rows.map((c) => c.module_value.trim()).filter(Boolean))).sort((a, b) =>
        a.localeCompare(b),
      ),
    [rows],
  );

  /** The one Setup panel, drawn on whichever tab shows; its open state is
   * the one above, so it carries across a tab switch. */
  const setupPanel = (
    <SetupPanel
      setup={setup}
      org={org}
      project={project}
      caseModules={caseModules}
      onOpenFixtures={onOpenFixtures}
      open={panelOpen}
      onToggle={() => setPanelChoice(!panelOpen)}
    />
  );
  /** Only scripted cases can be run, so only they can be ticked. */
  const runnableIn = (indices: number[]) =>
    indices.filter(hasScript).map((i) => rows[i].id);

  /** Development-only housekeeping: wipe the saved scripts for every case
   * currently listed for this PBI. A missing script for one of them is not
   * an error - `store::clear_scripts` skips it - so this always hands over
   * the full list rather than just the ones the rows show as scripted. */
  const clearScripts = useMutation({
    mutationFn: () => unwrapStr(commands.autoRunClearScripts(rows.map((c) => c.id), activeEnvIdSnapshot())),
    onSuccess: async (removed) => {
      setClearScriptsOpen(false);
      await queryClient.invalidateQueries({ queryKey: ["autorun-script"] });
      toast.success(`${removed} script${removed === 1 ? "" : "s"} removed.`);
    },
    onError: (e) => toast.error(`Could not clear scripts: ${e.message}`),
  });

  const toggleOne = (id: number) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  /** A group heading ticks or clears every scripted case under it. The
   * "are they all on already" question is asked of `prev` inside the
   * updater, not of the `selected` this render closed over. */
  const toggleGroup = (indices: number[]) => {
    const ids = runnableIn(indices);
    setSelected((prev) => {
      const allOn = ids.length > 0 && ids.every((id) => prev.has(id));
      const next = new Set(prev);
      for (const id of ids) {
        if (allOn) next.delete(id);
        else next.add(id);
      }
      return next;
    });
  };

  const toggleLast = (b: LastResult) =>
    setLastFilter((prev) => {
      const next = new Set(prev);
      if (next.has(b)) next.delete(b);
      else next.add(b);
      return next;
    });

  /** Whether a ticked case may stay ticked: it is shown, and - once every
   * script has been read - it still has a script. A case whose script was
   * erased (one by one, or Clear scripts) cannot run, so it is unticked as a
   * case with no script never can be ticked; until the scripts are read, a
   * missing one may only not be read yet. */
  const scriptedIds = new Set(rows.filter((_, i) => hasScript(i)).map((c) => c.id));
  const stays = (id: number) => shownIds.has(id) && (!scriptsRead || scriptedIds.has(id));

  /** A case the filters or the search hide leaves the selection, so a run
   * only ever holds what the person can see. Checked after every render
   * rather than in the filter's click, because the runs refreshing (one just finished) can hide
   * a ticked case without anyone pressing anything. Not while the case list
   * itself is empty (loading): that is not the person's filter hiding them.
   *
   * Only an actual removal sets the selection. Setting it on every render,
   * even to the same set, queued one more update per draw; with hundreds of
   * scripts answering one after another, React took that chain for an
   * endless loop (error #185) and the screen crashed. */
  useEffect(() => {
    if (rows.length === 0) return;
    if ([...selected].every(stays)) return;
    setSelected((prev) => {
      const kept = [...prev].filter(stays);
      return kept.length === prev.size ? prev : new Set(kept);
    });
  });

  /** The scripted cases shown now - what Select all shown covers. */
  const shownRunnable = runnableIn(shownIdx);
  const shownTicked = shownRunnable.filter((id) => selected.has(id)).length;

  /** List order, not click order - the run reads top to bottom the way
   * the screen does. */
  const selectedRows = rows.filter((c) => selected.has(c.id) && (!scriptsRead || scriptedIds.has(c.id)));
  const selectedInOrder = selectedRows.map((c) => c.id);

  /** Both run buttons start from the plan, not from list order: the saved
   * order for this PBI, else the suggested one. A plan that cannot be had
   * leaves list order, as before. */
  const [planning, setPlanning] = useState(false);
  const planningRef = useRef(false);
  const scopeKeyNow = useRef<string | null>(null);
  scopeKeyNow.current = sKey;
  const startPlanned = async (kind: "supervised" | "unattended", ids: number[] = selectedInOrder) => {
    // One at a time: a second click while the plan is on its way would
    // start a second run.
    if (!scope || !runScope || !sKey || planningRef.current || ids.length === 0) return;
    planningRef.current = true;
    setPlanning(true);
    const asked = sKey;
    const askedEnv = activeEnvIdSnapshot();
    try {
      const plan = await fetchPlan(org, project, runScope, ids);
      // The person moved to another PBI while the plan was on its way.
      if (scopeKeyNow.current !== asked) return;
      // The environment changed meanwhile: the run was not asked for there.
      if (askedEnv && activeEnvIdSnapshot() !== askedEnv) {
        toast.info("The environment changed, so the run was not started.");
        return;
      }
      const order = plan?.order ?? ids;
      if (kind === "supervised") {
        setRunPlan(plan);
        setRunning(order);
      } else {
        const picked = order
          .map((id) => rows.find((x) => x.id === id))
          .filter((c): c is (typeof rows)[number] => Boolean(c))
          .map((c) => ({ id: c.id, title: c.title, module: c.module_value, steps: c.steps }));
        if (picked.length > 0) openRunSetup({ org, project, scope, cases: picked, plan, preconditionsRef: prefs.preconditionsRef });
      }
    } catch (e) {
      // The raw error goes to the app log; the person gets a sentence.
      logUi(`auto-run: the plan for ${asked} could not be worked out: ${e instanceof Error ? e.message : String(e)}`);
      if (scopeKeyNow.current === asked) toast.error("Could not work out the order. Try again, or see Settings → Logs.");
    } finally {
      planningRef.current = false;
      setPlanning(false);
    }
  };


  /** What a card's buttons do, by case id. The functions are made once and
   * always reach this render's state through `cardLatest`, so the cards
   * (memo) are not drawn again for new handlers and never act on an old
   * render's state. */
  const cardLatest = useRef({ toggleOne, toggleCard, runIsGoing });
  cardLatest.current = { toggleOne, toggleCard, runIsGoing };
  const cardActions = useMemo(
    () => ({
      onSelect: (id: number) => cardLatest.current.toggleOne(id),
      onToggleOpen: (id: number) => cardLatest.current.toggleCard(id),
      onEdit: (id: number) => setEditing(id),
      onRun: (id: number) => {
        if (!cardLatest.current.runIsGoing()) setRunning([id]);
      },
      onAskClear: (id: number) => setConfirmingClear(id),
      onClearDone: () => setConfirmingClear(null),
    }),
    [],
  );
  /** Each case's last run, one object per run record, so a card's prop is
   * the same object until the runs change. */
  const lastRunOf = useMemo(() => {
    const out = new Map<number, NonNullable<ComponentProps<typeof CaseCard>["lastRun"]>>();
    for (const [id, rec] of lastRec) out.set(id, { runId: rec.run.id, steps: rec.record.steps });
    return out;
  }, [lastRec]);

  /** One case card, by its index in `rows` - grouped and flat both render
   * the same thing, and `scripts[i]` is indexed the same way. */
  const card = (i: number) => {
    const c = rows[i];
    return (
      <CaseCard
        key={c.id}
        c={c}
        org={org}
        project={project}
        script={scripts[i]}
        result={lastOf(i)}
        selected={selected.has(c.id)}
        open={openHere.has(c.id)}
        highlighted={highlightId === c.id}
        runBlocked={runBlocked}
        hideRun={simple}
        confirmingClear={confirmingClear === c.id}
        divergences={divergencesByCase[c.id] ?? EMPTY}
        change={caseChanges.get(c.id)}
        preconditionsRef={prefs.preconditionsRef}
        lastRun={lastRunOf.get(c.id)}
        {...cardActions}
      />
    );
  };

  if (!org || !scope) {
    return (
      <div className="space-y-4">
        {/* What the assistants left for a person to decide. */}
        <WaitingForYou org={org} project={project} />
        {/* Assistants work whatever PBI is open, or none. */}
        <AssistantsCard />
        <RecordingsCard />
        <p className="max-w-prose text-sm text-muted">Pick a PBI or a suite in the bar above to run its cases automatically.</p>
        {playwrightNeeded}
      </div>
    );
  }

  /** The Test cases tab's count: every case, or "12 of 60" while the
   * filters or the search hide some. With Has a script on, the plain total
   * until every script is read, like the pill's own number, so it never
   * counts up under the person. */
  const caseCount = !cases.data
    ? null
    : shownIdx.length === rows.length || (scriptedOnly && !scriptsRead)
      ? String(rows.length)
      : `${shownIdx.length} of ${rows.length}`;
  const searched = search.trim();
  // Every open card counts, shown or not: a card a search or a filter hides
  // is still open, and Collapse all is how it gets shut.
  const anyOpen = rows.some((c) => openHere.has(c.id));

  return (
    <>
      {/* Two tabs, one panel at a time: the cases to run, with the setup a
          run needs beside them, and what came of past runs. Normal page
          flow, so the page's own bottom padding keeps the floating dock
          clear of the last card. Test cases may grow wider, for the Setup
          panel's column, when its own width has room for one. */}
      <div className="space-y-4">
        {/* Who is connected and what each assistant is doing, above the tabs
            (and before a PBI is picked); nothing at all while none is. */}
        <WaitingForYou org={org} project={project} />
        <AssistantsCard />
        {/* The Templates/Flows tab pattern from API Templates, with the
            keyboard a tab list owes: only the chosen tab is in the Tab
            order, and the arrow keys move along. */}
        <div role="tablist" aria-label="Auto Test sections" className="flex gap-1 border-b border-border">
          {TABS.map(({ id, label }) => {
            const isOn = shown === id;
            const count = id === "cases" ? caseCount : runCount;
            return (
              <button
                key={id}
                ref={(el) => {
                  tabRefs.current[id] = el;
                }}
                id={`${tabIds}-${id}-tab`}
                role="tab"
                aria-selected={isOn}
                aria-controls={isOn ? `${tabIds}-${id}-panel` : undefined}
                tabIndex={isOn ? 0 : -1}
                className={cn(
                  "-mb-px border-b-2 px-3 py-1.5 text-sm font-medium transition-colors",
                  isOn ? "border-accent text-text" : "border-transparent text-muted hover:text-accent",
                )}
                onClick={() => pickTab(id)}
                onKeyDown={(e) => onTabKey(e, TABS.findIndex((t) => t.id === id))}
              >
                <span className="label-trim">
                  {label}
                  {count != null && (
                    <>
                      {" "}
                      <span className="text-xs text-faint">{count}</span>
                    </>
                  )}
                </span>
              </button>
            );
          })}
        </div>

        <div
          role="tabpanel"
          id={`${tabIds}-${shown}-panel`}
          aria-labelledby={`${tabIds}-${shown}-tab`}
          className="@container min-w-0"
        >
          {/* The tab's content on the left and the Setup panel on the
              right, at a fixed readable width. Measured on this panel's own
              width, not the window's, so an open sidebar never squeezes the
              list: the panel goes beside the list only where the list keeps
              its full reading width (48rem, a 1rem gap, then 20rem).
              Narrower, the panel goes above the list at the list's width: it
              comes first in the page, and moves last only where there is
              room. One panel for both tabs, so a switch keeps it as it is. */}
          <div className={TWO_COLUMNS}>
            <SetupColumn>{setupPanel}</SetupColumn>

            {shown === "cases" && (
              <section className="min-w-0 space-y-2">
                {/* Narrowing the list: the last-result filters, the marked
                    cases, and the cases with a script. The search is in the
                    toolbar below, which stays at the top while the list
                    scrolls. The tab's own label carries the count. */}
                <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                  {rows.length > 0 &&
                    (runsFailed ? (
                      <span className="text-xs text-muted">Past results could not be read</span>
                    ) : (
                      // Without numbers, and out of reach, until the runs are read.
                      <ResultToggleRow
                        label="Filter by last result"
                        pressed={activeFilter}
                        onToggle={toggleLast}
                        counts={runsReady ? lastCounts : undefined}
                        disabled={!runsReady}
                      />
                    ))}
                  {/* Shown while any case is marked, and while pressed so it
                      can always be let go of. */}
                  {(defectCount > 0 || defectsOnly) && (
                    <SuspectedDefectToggle on={defectsOnly} count={defectCount} onToggle={() => setDefectsOnly((v) => !v)} />
                  )}
                  {(changedCount > 0 || changedOnly) && (
                    <CaseChangedToggle on={changedOnly} count={changedCount} onToggle={() => setChangedOnly((v) => !v)} />
                  )}
                  {/* Its number once every script has been read, so it never
                      counts up under the person. */}
                  {rows.length > 0 && (
                    <HasScriptToggle
                      on={scriptedOnly}
                      count={scriptsRead ? scriptedCount : undefined}
                      onToggle={() => toggleScriptedOnlyIn(projectKey)}
                    />
                  )}
                </div>

                <ListToolbar search={<CaseSearch value={search} onChange={setSearch} wide />} fullWidth={false}>
                  <ToolbarSwitch
                    label="Group by title"
                    checked={grouped}
                    onCheckedChange={(on) => {
                      setGrouped(on);
                      try {
                        localStorage.setItem("tcm-v2-autorun-group", on ? "on" : "off");
                      } catch {
                        // storage unavailable -> the choice lasts this session
                      }
                    }}
                  />
                  {/* Ticks what the search and the filters show (scripted
                      cases only), so "run everything that failed" is two
                      clicks. Off while nothing shown could be run. */}
                  <label
                    className={cn(
                      "flex h-10 items-center gap-2 text-sm",
                      shownRunnable.length === 0 ? "text-faint" : "cursor-pointer text-muted",
                    )}
                  >
                    <Checkbox
                      checked={shownRunnable.length > 0 && shownTicked === shownRunnable.length}
                      indeterminate={shownTicked > 0 && shownTicked < shownRunnable.length}
                      disabled={shownRunnable.length === 0}
                      ariaLabel="Select all shown"
                      onCheckedChange={() => toggleGroup(shownIdx)}
                    />
                    Select all shown
                  </label>
                  {/* The rare actions. Clear scripts is housekeeping shown
                      wherever Auto Test is - the whole tab is gated in one
                      place (the Auto Test module, lib/modules.ts), so no
                      further gating belongs here, except Export to
                      Playwright, which needs the Playwright module.
                      Disabled rather than hidden: an item that vanishes the
                      moment it would do nothing invites "where did it go".
                      Danger only on hover, and it still asks first. */}
                  {/* Every item is an authoring action: Simple has none left, so no
                      More button there. Advanced, and the mode loading, show it. */}
                  {!simple && (
                  <span className="ml-auto">
                    <MoreActionsMenu
                      label="More"
                      toolbar
                      actions={[
                        {
                          label: "Import scripts",
                          icon: IconImport,
                          description: "One JSON file can carry every case in this PBI.",
                          disabled: importScripts.isPending,
                          onSelect: () => importScripts.mutate(),
                        },
                        {
                          label: "Execution order",
                          icon: IconSetOrder,
                          description: "The order Auto Test uses for this PBI, and where the shared state is put back.",
                          disabled: !rows.some((_, i) => hasScript(i)),
                          onSelect: () => setOrderingOpen(true),
                        },
                        ...(playwrightOn
                          ? [
                              {
                                label: "Export to Playwright",
                                icon: IconExport,
                                divider: true,
                                description: "Copy the passing scripts into your clone of the Playwright repo.",
                                disabled: !rows.some((_, i) => hasScript(i)),
                                // A shortcut: the dialog lives in the Playwright tab.
                                onSelect: () =>
                                  requestPlaywrightExport({
                                    pbiId: pbi?.id ?? 0,
                                    caseIds: rows.map((c) => c.id),
                                    modules: rows.map((c): [number, string] => [c.id, c.module_value]),
                                  }),
                              },
                            ]
                          : []),
                        {
                          label: "Clear scripts",
                          icon: IconClearScripts,
                          danger: true,
                          disabled: !rows.some((_, i) => hasScript(i)),
                          onSelect: () => setClearScriptsOpen(true),
                        },
                      ]}
                    />
                  </span>
                  )}
                </ListToolbar>

                {cases.isLoading && <ListSkeleton label="Loading test cases…" rows={5} />}
                {cases.isError && <p className="text-sm text-danger">{cases.error.message}</p>}

                {suiteScope && cases.isSuccess && rows.length === 0 && (
                  <p className="text-sm text-muted">This suite has no test cases of its own. Open one of its child suites.</p>
                )}
                {rows.length > 0 && shownIdx.length === 0 && (
                  <p className="text-xs text-muted">
                    {searched
                      ? `No test cases match "${searched}".`
                      : scriptedOnly && !scriptsRead
                        ? "Reading scripts…"
                        : "No cases match this filter."}
                  </p>
                )}
                {grouped ? (
                  groups.map(({ name, indices }) => {
                    const label = name || "Ungrouped";
                    const shut = collapsed.has(label);
                    return (
                      <div key={label} className="space-y-1">
                        <div className={GROUP_HEADER_ROW}>
                          {/* Left-anchored with a trailing rule - see ViewCases for why. */}
                          <button
                            aria-label={`${shut ? "Expand" : "Collapse"} group ${label}`}
                            title={shut ? "Expand group" : "Collapse group"}
                            className="text-muted transition-colors hover:text-accent"
                            onClick={() => toggleCollapsed(label)}
                          >
                            {shut ? <ChevronRight size={15} /> : <ChevronDown size={15} />}
                          </button>
                          {/* Same contract as the other grouped screens: selection
                              is the checkbox's job (scripted cases only), the TITLE
                              toggles the fold like the chevron. */}
                          {(() => {
                            const runnable = runnableIn(indices);
                            const on = runnable.filter((id) => selected.has(id)).length;
                            return (
                              <Checkbox
                                ariaLabel={`Select all in ${label}`}
                                checked={runnable.length > 0 && on === runnable.length}
                                indeterminate={on > 0 && on < runnable.length}
                                onCheckedChange={() => toggleGroup(indices)}
                              />
                            );
                          })()}
                          <button
                            className="group flex items-center gap-2"
                            title={shut ? "Expand group" : "Collapse group"}
                            onClick={() => toggleCollapsed(label)}
                          >
                            <span className="text-sm font-semibold text-muted transition-colors group-hover:text-accent">
                              {label} ({indices.length})
                            </span>
                          </button>
                          <span aria-hidden className="h-px flex-1 bg-linear-to-r from-border to-transparent" />
                        </div>
                        <Collapse open={!shut} animateIn={settled}>
                          <ul className="space-y-1">{indices.map(card)}</ul>
                        </Collapse>
                      </div>
                    );
                  })
                ) : (
                  <ul className="space-y-1">{shownIdx.map(card)}</ul>
                )}

                {/* Actions on the selection live bottom-right, in the one shared
                    dock (see ActionDock): in place under the list, and floating
                    bottom-right once that row has scrolled away. It only exists
                    while something is ticked, so the screen never carries a
                    permanently disabled button nobody can use. */}
                {selectedInOrder.length > 0 && (
                  <ActionDock label="Run selection" surface className="pt-1">
                    {(floating) => (
                      <>
                        {/* No "N cases selected" text - the count is already in the
                            button's own label, same as Run Tests' floating pill. */}
                        {/* One run at a time, said in words beside the
                            buttons it holds back, not only in a title. */}
                        {runGoing && <span className="text-xs text-muted">A run is already going</span>}
                        {/* Simple runs unattended only: no step-by-step run. */}
                        {!simple && (
                          <Button
                            size="sm"
                            tabIndex={floating ? -1 : undefined}
                            className="disabled:pointer-events-auto"
                            disabled={planning || Boolean(runBlocked)}
                            title={runBlocked}
                            onClick={() => void startPlanned("supervised")}
                          >
                            <IconRun aria-hidden />
                            Run {selectedInOrder.length} selected
                          </Button>
                        )}
                        <Button
                          size="sm"
                          variant="outline"
                          tabIndex={floating ? -1 : undefined}
                          className="disabled:pointer-events-auto"
                          disabled={planning || Boolean(runBlocked)}
                          title={runBlocked}
                          onClick={() => void startPlanned("unattended")}
                        >
                          <IconUnattended aria-hidden />
                          Run {selectedInOrder.length} unattended
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          aria-label="Clear selection"
                          title="Clear selection"
                          tabIndex={floating ? -1 : undefined}
                          className="rounded-full px-2 hover:text-danger"
                          onClick={() => setSelected(new Set())}
                        >
                          <IconCancel aria-hidden />
                        </Button>
                      </>
                    )}
                  </ActionDock>
                )}
              </section>
            )}

            {shown === "runs" && (
              <div className="min-w-0 space-y-4">
                <PastRuns
                  org={org}
                  project={project}
                  pbiId={pbi?.id ?? null}
                  suite={suiteRef}
                  onReview={setReviewing}
                  onReplay={replayCase}
                  replayBlocked={runBlocked}
                  filter={runsFilter}
                  onFilterChange={setRunsFilter}
                />
                {/* Below the runs: the runs are what this tab is for, and the
                    card draws nothing until an assistant has recorded something. */}
                <RecordingsCard />
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Expand all / Collapse all, stuck bottom left like the other screens'
          own (view controls live bottom-left, actions bottom-right). One
          button: Collapse all while any card is open, Expand all when none
          is. Portalled so it pins to the window, not the screen fade. */}
      {shown === "cases" &&
        shownIdx.length > 0 &&
        createPortal(
          <div
            className="fixed bottom-6 z-40 rounded-full border border-accent bg-bg shadow-2xl transition-[left] duration-200"
            style={{ left: stickyLeftPx(sidebarCollapsed) }}
          >
            <Button
              size="sm"
              variant="ghost"
              className="rounded-full text-text hover:bg-surface-2 hover:text-text"
              onClick={anyOpen ? collapseAll : () => expandAll(shownIdx.map((i) => rows[i].id))}
            >
              {anyOpen ? <IconCollapseAll aria-hidden /> : <IconExpandAll aria-hidden />}
              {anyOpen ? "Collapse all" : "Expand all"}
            </Button>
          </div>,
          document.body,
        )}

      {playwrightNeeded}

      {orderingOpen && (
        <ExecutionOrderDialog
          org={org}
          project={project}
          pbiId={pbi?.id ?? 0}
          suite={suiteRef}
          cases={(selectedInOrder.length > 0
            ? selectedRows
            : rows.filter((_, i) => hasScript(i))
          ).map((c) => ({ id: c.id, title: c.title }))}
          onClose={() => setOrderingOpen(false)}
        />
      )}

      {clearScriptsOpen && (
        <Modal
          onClose={() => setClearScriptsOpen(false)}
          className="flex w-full max-w-md flex-col gap-4 p-5"
        >
          <h2 className="text-sm font-semibold text-text">Clear scripts?</h2>
          <p className="text-xs text-muted">
            This removes the scripts of the {rows.length} case{rows.length === 1 ? "" : "s"} listed
            for this PBI from this machine. Nothing in Azure DevOps changes.
          </p>
          <div className="flex justify-end gap-2">
            <Button
              variant="ghost"
              size="sm"
              disabled={clearScripts.isPending}
              onClick={() => setClearScriptsOpen(false)}
            >
              <IconCancel aria-hidden />
              Cancel
            </Button>
            <Button
              size="sm"
              variant="danger"
              disabled={clearScripts.isPending}
              onClick={() => clearScripts.mutate()}
            >
              <IconClearScripts aria-hidden />
              {clearScripts.isPending
                ? "Clearing"
                : `Clear ${rows.length} script${rows.length === 1 ? "" : "s"}`}
            </Button>
          </div>
        </Modal>
      )}

      {editing != null &&
        (() => {
          const c = (cases.data ?? []).find((x) => x.id === editing);
          if (!c) return null;
          return (
            <ScriptEditor
              caseId={c.id}
              title={c.title}
              steps={c.steps}
              change={caseChanges.get(c.id)}
              testCase={fieldsKnown ? caseNow(c, prefs.preconditionsRef) : undefined}
              compared={compared(c.id)}
              preconditionsRef={prefs.preconditionsRef}
              org={org}
              project={project}
              readOnly={simple}
              onClose={() => setEditing(null)}
            />
          );
        })()}

      {running != null &&
        (() => {
          const picked = running.flatMap((id) => {
            const c = rows.find((x) => x.id === id);
            if (c) return [{ id: c.id, title: c.title }];
            return replayTo?.caseId === id ? [{ id, title: replayTo.title }] : [];
          });
          if (picked.length === 0) return null;
          return (
            <RunPane
              org={org}
              project={project}
              pbiId={pbi?.id ?? 0}
              suite={suiteRef}
              cases={picked}
              preconditionsRef={prefs.preconditionsRef}
              replayTo={replayTo?.step}
              // A replay to a step runs one case and never pauses.
              plan={replayTo ? null : runPlan}
              browserBlocked={runBlocked}
              onClose={() => {
                setRunning(null);
                setRunPlan(null);
                setReplayTo(null);
                // The selection has been run - leaving it ticked invites a
                // second run of cases that were just decided. A replay ran
                // no selection.
                if (!replayTo) setSelected(new Set());
              }}
            />
          );
        })()}

      {waitingReset && !runGoing && (
        // Only Continue or Stop ends the pause: the run waits for one.
        <Modal onClose={() => {}} label={pauseHeading(waitingReset.batch)} className="w-full max-w-2xl p-4">
          <ResetNeededPanel
            reset={waitingReset}
            remaining={waitingReset.remaining}
            titleOf={(id) => rows.find((c) => c.id === id)?.title}
            busy={answeringReset}
            onContinue={() => void answerWaitingReset(true)}
            onStop={() => void answerWaitingReset(false)}
          />
        </Modal>
      )}

      {orphanNetworkWait && !runGoing && (
        // Only the network coming back, Stop or the time limit ends the wait.
        <Modal
          onClose={() => {}}
          label="Paused - the company network is unreachable"
          className="w-full max-w-2xl p-4"
        >
          <NetworkWaitPanel
            giveUpAfterS={orphanNetworkWait.giveUpAfterS}
            since={orphanNetworkWait.since}
            onStop={async () => {
              await commands.autoRunStopNetworkWait(orphanNetworkWait.runId).catch(() => false);
            }}
          />
        </Modal>
      )}

      {reviewing != null && (
        <RunReview
          // A different run id must mount a fresh instance - without this,
          // switching from reviewing one run straight to another (Past
          // Runs lets you) would carry the previous run's local edit state
          // (and its `baseline`) into a screen that has not loaded the
          // new run yet.
          key={reviewing}
          org={org}
          project={adoProject}
          pbiTitle={scopeTitle(scope)}
          pbiId={pbi?.id ?? 0}
          suite={suiteRef}
          runId={reviewing}
          stepIds={Object.fromEntries(rows.map((c) => [c.id, c.step_ids]))}
          sharedSteps={Object.fromEntries(
            rows.map((c) => [c.id, c.steps.flatMap((s, i) => (s.shared != null ? [i + 1] : []))]),
          )}
          onReplay={replayCase}
          replayBlocked={runBlocked}
          onClose={() => {
            setReviewing(null);
            // Opened from Past runs, the card's Review button is still there
            // and the dialog hands focus back to it. Only a review opened
            // from elsewhere (a finished unattended run over Test cases) has
            // lost its opener.
            if (shown !== "runs") setFocusRunsTab(true);
            // Wherever the review opened from - Past runs, or a finished
            // unattended run over Test cases - the run now lives in Past runs.
            setTab("runs");
          }}
        />
      )}
    </>
  );
}
