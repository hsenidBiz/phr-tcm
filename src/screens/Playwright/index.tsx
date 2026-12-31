// The Playwright tab: the team's Playwright repos. The current one
// (PHR-PLAYWRIGHT-AUTOMATION) has its clone folder; the new one
// (PHR-QADEV-AUTOMATION) has its own folder, the one Export to Playwright
// writes hand-over files into, and its own screens (./NewRepo). A switch
// picks between them. Offered exactly where Auto Test
// is (lib/extras); Rust refuses its commands everywhere else.
//
// A header (the clone folder and its health badges), then, for the current
// repo, four tabs:
// Overview (what the clone holds), the Runner (./Runner), the test accounts
// (./Accounts) and Sync (./Sync). Export to Playwright opens here, from Auto
// Test's menu item (lib/playwrightExport), and writes for the new repo
// (./PrepareDialog) whichever repo is shown.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { commands, events, type AppSettings, type HealthIssue, type RepoKind, type RepoStructure } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconBrowse, IconRefresh } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import {
  clearPlaywrightExportRequest,
  useClearExportRequestOnUnmount,
  usePlaywrightExportRequest,
} from "../../lib/playwrightExport";
import Accounts, { ACCOUNTS_KEY } from "./Accounts";
import ExportEnvironment from "./ExportEnvironment";
import FeatureTree from "./FeatureTree";
import HealthLine, { HEALTH_TEXT, WARNING_ONLY } from "./HealthLine";
import LockWhy from "./LockWhy";
import NewEnvironment, { ENVS_KEY, useNewEnvironments } from "./NewEnvironment";
import { OVERVIEW_KEY, useNewOverview } from "./NewOverview";
import NewRepo from "./NewRepo";
import { NEW_CASES_KEY, NEW_SYNC_KEY } from "./newSyncRules";
import { Hint, STRUCTURE_KEY, Stat, SubTabs, type TabSpec } from "./parts";
import PrepareDialog from "./PrepareDialog";
import RepoSwitch from "./RepoSwitch";
import Runner, { REPORTS_KEY, TESTS_KEY } from "./Runner";
import Sync, { SYNC_KEY } from "./Sync";
import { COVERAGE_KEY } from "./useCoverage";
import { useSpecsWatch } from "./useSpecsWatch";

const FOLDER_LOCKED = "A run of the new repo is going. The folder can be changed when it ends.";
const CHOICE_LOCKED = "The repo and environment can be changed when what is going here has finished.";
const BOTH_LOCKED = "The folder, repo and environment can be changed when what is going here has finished.";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export { STRUCTURE_KEY };

type Tab = "overview" | "runner" | "accounts" | "sync";
/** The tab last chosen, kept for the session: coming back to Playwright
 * opens where the person left it. */
let lastTab: Tab = "overview";

/** The queries that read the clone's spec files: if one of these fails to
 * read again, the specs pill says the specs could not be read. */
const READS_SPECS: ReadonlySet<string> = new Set([STRUCTURE_KEY, TESTS_KEY, SYNC_KEY]);

/** What the clone holds: the counts (counting up each time the tab is
 * `shown`), and the folder tree under suites. New folders are made from the
 * tree's own right-click menu. */
function Overview({ s, clone, shown, onCreated }: { s: RepoStructure; clone: string; shown: boolean; onCreated: () => void }) {
  const specs = s.features.reduce((n, f) => n + f.spec_count, 0);
  const cases = s.features.reduce((n, f) => n + f.case_count, 0);
  return (
    <section className="space-y-4" aria-label="Repo structure">
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6">
        <Stat play={shown} value={s.features.length} label={s.features.length === 1 ? "feature" : "features"} />
        <Stat play={shown} value={specs} label={specs === 1 ? "spec" : "specs"} />
        <Stat play={shown} value={cases} label={cases === 1 ? "test case" : "test cases"} />
        <Stat play={shown} value={s.generated_ids.length} label={s.generated_ids.length === 1 ? "raw spec" : "raw specs"} />
        <Stat play={shown} value={s.user_keys.length} label={s.user_keys.length === 1 ? "account" : "accounts"} />
        <Stat
          play={shown}
          value={s.navigation_keys.length}
          label={s.navigation_keys.length === 1 ? "navigation entry" : "navigation entries"}
        />
      </div>
      <FeatureTree features={s.features} clone={s.health.includes("NotTheRepo") ? "" : clone} onChanged={onCreated} />
    </section>
  );
}

/** In place of an area the clone cannot serve yet: why, and what to do. */
function Blocked({ area, issues }: { area: string; issues: HealthIssue[] }) {
  const blocking = issues.filter((i) => !WARNING_ONLY.has(i));
  return (
    <div className="rounded-lg border border-dashed border-border bg-surface px-4 py-6 text-center">
      <p className="text-sm font-medium text-text">{`The ${area} needs a working clone.`}</p>
      {blocking.map((i) => (
        <p key={i} className="mt-1 text-xs text-danger">
          {HEALTH_TEXT[i]}
        </p>
      ))}
    </div>
  );
}

export default function Playwright({ org, project }: { org: string; project: string }) {
  const qc = useQueryClient();
  const exportRequest = usePlaywrightExportRequest();
  useClearExportRequestOnUnmount();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  /** A Runner or Accounts command (or an account change) is going: Refresh
   * waits for it rather than read the clone in the middle of it. */
  const [runnerBusy, setRunnerBusy] = useState(false);
  const [accountsBusy, setAccountsBusy] = useState(false);
  const onRunnerBusy = useCallback((b: boolean) => setRunnerBusy(b), []);
  const onAccountsBusy = useCallback((b: boolean) => setAccountsBusy(b), []);
  const [tab, setTabState] = useState<Tab>(lastTab);
  const setTab = (t: Tab) => {
    lastTab = t;
    setTabState(t);
  };

  const settings = useQuery({ queryKey: ["app-settings"], queryFn: () => commands.getAppSettings() });
  const currentClone = settings.data?.playwright_clone ?? "";
  const newClone = settings.data?.playwright_new_clone ?? "";
  const remembered = settings.data?.playwright_new_env ?? "";
  /** The switch is offered with a folder of each; with one, that one shows. */
  const both = currentClone !== "" && newClone !== "";
  const isNew = both ? settings.data?.playwright_shown === "New" : newClone !== "";
  /** The current repo's folder while it is the one shown; empty otherwise, so
   * nothing below reads or watches it from the new repo's screens. */
  const clone = isNew ? "" : currentClone;
  const shownClone = isNew ? newClone : currentClone;
  const envs = useNewEnvironments(isNew ? newClone : "");
  // A remembered environment the repo no longer has counts as none chosen.
  const env = envs.data && !envs.data.some((e) => e.name === remembered) ? "" : remembered;
  // What stops the new repo working; a missing environment has its own badge.
  const newHealth = useNewOverview(isNew ? newClone : "", env).data?.health;
  const newIssues = newHealth?.filter((i) => i !== "NoEnvironment");
  /** The new repo's Sync is preparing: its folder stays. */
  const [preparing, setPreparing] = useState(false);
  /** A run of the new repo is going: its folder stays. */
  const [newRun, setNewRun] = useState(false);
  const onNewRun = useCallback((going: boolean) => setNewRun(going), []);
  /** A run, or a listing that lasts, is going here. */
  const [lasting, setLasting] = useState(false);
  const onLasting = useCallback((going: boolean) => setLasting(going), []);
  /** The run Change was refused for, when no Runner here has seen it. */
  const [refused, setRefused] = useState<number | null>(null);
  useEffect(() => {
    if (refused === null) return;
    let gone = false;
    const done = events.pwDone.listen((e) => {
      if (e.payload.run === refused) setRefused(null);
    });
    // It may have ended before anything was listening.
    void done
      .then(() => unwrapStr(commands.pwRepoRunning()))
      .then((now) => {
        if (!gone && now?.run !== refused) setRefused(null);
      })
      .catch(() => {});
    return () => {
      gone = true;
      done.then((un) => un()).catch(() => {});
    };
  }, [refused]);
  const folderWhy = useId();
  const choiceWhy = useId();
  /** The repo or environment choice is being saved. */
  const [saving, setSaving] = useState(false);
  // The environments are read again each time the new repo becomes the one
  // shown: its folders may have changed meanwhile.
  const wasNew = useRef<boolean | null>(null);
  const loaded = settings.isSuccess;
  useEffect(() => {
    if (!loaded) return;
    if (wasNew.current === false && isNew) void qc.invalidateQueries({ queryKey: [ENVS_KEY] }, { cancelRefetch: false });
    wasNew.current = isNew;
  }, [isNew, loaded, qc]);
  const choiceLocked = (both || isNew) && (runnerBusy || accountsBusy);
  const folderLocked = newRun || refused !== null || preparing;
  /** The new repo says both locks in one line, so both controls name it. */
  const folderWhyId = isNew && choiceLocked ? choiceWhy : folderWhy;
  const structure = useQuery({
    queryKey: [STRUCTURE_KEY, clone],
    queryFn: () => unwrapStr(commands.pwRepoStructure(clone)),
    enabled: settings.isSuccess && clone !== "",
    // Kept until something says it changed: Refresh or a change made here
    // (`changed`).
    staleTime: Infinity,
  });

  const choose = async () => {
    setBusy(true);
    setError("");
    setRefused(null);
    try {
      // Another folder's Runner would take on the run.
      const going = await unwrapStr(commands.pwRepoRunning());
      if (going && going.kind === "New" && !going.brief) {
        setRefused(going.run);
        return;
      }
      const picked = await open({ directory: true });
      if (typeof picked !== "string" || !picked) return;
      const s = await unwrapStr(commands.choosePlaywrightFolder(picked));
      qc.setQueryData(["app-settings"], s);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  /** Saves the repo or environment choice; a refusal changes nothing. */
  const save = async (command: () => Parameters<typeof unwrapStr<AppSettings>>[0]) => {
    setSaving(true);
    setError("");
    try {
      qc.setQueryData(["app-settings"], await unwrapStr(command()));
    } catch (e) {
      setError(message(e));
    } finally {
      setSaving(false);
    }
  };
  const show = (kind: RepoKind) => void save(() => commands.setPlaywrightShown(kind));
  const chooseEnv = (name: string) => void save(() => commands.setPlaywrightNewEnv(name));

  // A disabled query still hands out what it holds, so ask for the shown repo.
  const s = clone ? structure.data : undefined;
  const usable = s && !s.health.includes("NotTheRepo");
  // Nothing can run without the clone's node_modules and Node: the health
  // badges say so, and the Runner and Accounts show why instead.
  const runnable = usable && !s.health.includes("NoNodeModules") && !s.health.includes("NoNode");
  /** The clone was written here (an account change, a Sync write, a new folder): what it
   * holds, and its tests, are read again. */
  const changed = () => {
    void qc.invalidateQueries({ queryKey: [STRUCTURE_KEY, clone] });
    void qc.invalidateQueries({ queryKey: [TESTS_KEY, clone] });
  };
  /** Refresh: every Playwright query is read again, the shown ones now.
   * Rejects when one that reads the spec files (the structure, the test
   * listing, Sync) failed; the specs pill (`useSpecsWatch`) says so. The pill
   * runs this too when the spec files change, and only then. */
  const rereadAll = async () => {
    const keys = [STRUCTURE_KEY, TESTS_KEY, REPORTS_KEY, ACCOUNTS_KEY, SYNC_KEY, ENVS_KEY, OVERVIEW_KEY, COVERAGE_KEY, NEW_SYNC_KEY, NEW_CASES_KEY];
    const done = await Promise.allSettled(keys.map((k) => qc.invalidateQueries({ queryKey: [k] }, { throwOnError: true })));
    const bad = done.find((r, i) => r.status === "rejected" && READS_SPECS.has(keys[i]));
    if (bad && bad.status === "rejected") throw bad.reason;
  };
  const specs = useSpecsWatch({
    clone,
    ready: settings.isSuccess,
    busy: runnerBusy || accountsBusy || structure.isFetching,
    slotBusy: runnerBusy || accountsBusy,
    process: rereadAll,
  });
  // The new repo has no specs watch: each read says its own failure.
  const refreshAll = () => void (isNew ? rereadAll().catch(() => {}) : specs.reprocess());

  /** About to open the Runner: its listing starts now. Only when there is
   * none yet: a listing already there, or one that failed (a repo command
   * that failed, which the Runner's Refresh retries), is not asked for here. */
  const intent = (t: Tab) => {
    if (t !== "runner" || !runnable) return;
    const now = qc.getQueryState([TESTS_KEY, clone]);
    if (now && (now.data !== undefined || now.error !== null || now.fetchStatus === "fetching")) return;
    void qc.prefetchQuery({
      queryKey: [TESTS_KEY, clone],
      queryFn: () => unwrapStr(commands.pwList(clone, null, false, null)),
      retry: false,
      staleTime: Infinity,
    });
  };

  const tabs: TabSpec<Tab>[] = [
    { id: "overview", label: "Overview" },
    { id: "runner", label: "Runner" },
    { id: "accounts", label: "Accounts" },
    { id: "sync", label: "Sync" },
  ];
  const panels: Record<Tab, ReactNode> = {
    overview: s && <Overview s={s} clone={clone} shown={tab === "overview"} onCreated={changed} />,
    runner: runnable ? <Runner key={clone} clone={clone} onBusy={onRunnerBusy} onNewRun={onNewRun} onLasting={onLasting} /> : s && <Blocked area="Runner" issues={s.health} />,
    accounts: runnable ? (
      <Accounts key={clone} clone={clone} onChanged={changed} onBusy={onAccountsBusy} />
    ) : (
      s && <Blocked area="Accounts tab" issues={s.health} />
    ),
    sync: <Sync key={clone} clone={clone} org={org} project={project} onUpdated={changed} />,
  };

  return (
    // Fills the main area (App lays this tab out like the board): the
    // section tabs take what the header leaves, and scroll inside.
    <div className="flex min-h-0 flex-1 flex-col gap-5">
      <header className="shrink-0 space-y-2">
        {/* The page's own title already says Playwright, so the row carries
            no second heading; the group name is what a screen reader gets. */}
        <div role="group" aria-label="Playwright repository" className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <div className="flex min-w-0 flex-1 basis-64 items-center gap-2 rounded-md border border-border bg-surface px-2.5 py-1.5">
            <IconBrowse aria-hidden className="size-4 shrink-0 text-muted" />
            <span className="min-w-0 flex-1 truncate font-mono text-xs text-text" title={shownClone || undefined}>
              {settings.isSuccess ? shownClone || "No folder chosen yet." : "Loading…"}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <Button size="sm" variant="outline" disabled={busy || !shownClone || structure.isFetching || runnerBusy || accountsBusy}
              aria-label="Refresh everything" title="Read everything in the clone again" onClick={refreshAll}>
              <IconRefresh aria-hidden />
              Refresh
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={busy || newRun || preparing}
              aria-describedby={newRun || preparing ? folderWhyId : undefined}
              onClick={() => void choose()}
            >
              <IconBrowse aria-hidden />
              {shownClone ? "Change" : "Choose"}
            </Button>
          </div>
        </div>
        {(both || isNew) && (
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
            {both && (
              <RepoSwitch
                shown={isNew ? "New" : "Current"}
                disabled={busy || saving || runnerBusy || accountsBusy}
                describedBy={choiceLocked ? choiceWhy : undefined}
                onShow={show}
              />
            )}
            {isNew && (
              <NewEnvironment
                key={newClone}
                envs={envs}
                chosen={env}
                disabled={busy || saving || runnerBusy}
                describedBy={runnerBusy ? choiceWhy : undefined}
                onChoose={chooseEnv}
              />
            )}
            {/* Beside the environment, chosen or not, so nothing below moves. */}
            {isNew && newIssues && (newIssues.length > 0 || newHealth?.length === 0) && <HealthLine issues={newIssues} />}
            {isNew && (folderLocked || choiceLocked) && (
              <LockWhy id={choiceLocked ? choiceWhy : folderWhy} visible={lasting || refused !== null}>
                {folderLocked && choiceLocked ? BOTH_LOCKED : folderLocked ? FOLDER_LOCKED : CHOICE_LOCKED}
              </LockWhy>
            )}
          </div>
        )}
        {!isNew && folderLocked && (
          <LockWhy id={folderWhy} visible={lasting || refused !== null}>
            {FOLDER_LOCKED}
          </LockWhy>
        )}
        {!isNew && choiceLocked && (
          <LockWhy id={choiceWhy} visible={lasting}>
            {CHOICE_LOCKED}
          </LockWhy>
        )}
        {!isNew && <ExportEnvironment />}
        <div className="flex flex-wrap items-center gap-2">
          {s && <HealthLine issues={s.health} />}
          {structure.isLoading && <Hint>Reading the clone…</Hint>}
          {settings.isSuccess && !shownClone && <Hint>Choose your clone of the team's PHR-PLAYWRIGHT-AUTOMATION or PHR-QADEV-AUTOMATION repo.</Hint>}
        </div>
        {error && <p className="text-xs text-danger">{error}</p>}
        {clone && structure.isError && <p className="text-xs text-danger">{structure.error.message}</p>}
      </header>

      {isNew && <NewRepo clone={newClone} env={env} org={org} project={project} locked={saving || busy} onBusy={onRunnerBusy} onPreparing={setPreparing} onNewRun={onNewRun} onLasting={onLasting} />}

      {s && !usable && (
        <div className="rounded-lg border border-dashed border-border bg-surface px-4 py-8 text-center">
          <p className="text-sm font-medium text-text">{HEALTH_TEXT.NotTheRepo}</p>
          <Hint className="mt-1">Press Change and pick your clone of the PHR-PLAYWRIGHT-AUTOMATION repo.</Hint>
        </div>
      )}

      {usable && <SubTabs label="Playwright sections" tabs={tabs} shown={tab} onShow={setTab} panels={panels} onIntent={intent} />}

      {exportRequest && (
        <PrepareDialog
          // Its ticks and cards are one project's and one request's.
          key={JSON.stringify([org, project, exportRequest.caseIds])}
          org={org}
          project={project}
          pbiId={exportRequest.pbiId}
          caseIds={exportRequest.caseIds}
          onClose={clearPlaywrightExportRequest}
        />
      )}
    </div>
  );
}
