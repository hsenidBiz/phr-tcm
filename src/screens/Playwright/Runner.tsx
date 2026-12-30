// The Playwright tab's Runner: the repo's tests as a tree, run the way
// `npm run qa` runs them. Rust writes the run list, dry-counts it and refuses
// a run whose count disagrees (pw_repo::runner); this screen picks, shows the
// output as it streams, stops, and lists the reports.
//
// The same screen runs either repo (`kind`). The new repo's runs, ticks,
// results and reports belong to one environment (`env`), and its caller keys
// this screen by folder and environment, so nothing crosses from one to
// another.
//
// A toolbar of run actions and the browser mode; then the tree and, beside
// it on a wide window, the output console (its own Stop, following new lines
// while it is scrolled to the bottom) and the reports.
//
// The ticks are remembered per clone, and for the new repo per environment
// (lib/cache, `cacheKeys.pwTicks`).

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { commands, type BrowserMode, type RepoKind, type RepoRun, type RunAction, type RunPreview, type Widened } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Select } from "../../components/ui/select";
import {
  IconCancel,
  IconClear,
  IconConfirm,
  IconRefresh,
  IconReview,
  IconRun,
  IconSetDefault,
} from "../../lib/actionIcons";
import { CACHE, cacheKeys, cacheRead, cacheWrite } from "../../lib/cache";
import { unwrapStr } from "../../lib/ipc";
import { isRunSlotBusy } from "../../lib/pwSpecs";
import { addStartedRun, addStoppedRun, dismissStoppedRun, removeStoppedRun, useStoppedRuns } from "../../lib/stoppedRuns";
import { asked, stopOwn } from "./asks";
import { Card, Hint } from "./parts";
import OutputPanel, { useRunOutput } from "./OutputPanel";
import Reports, { SETUP_FAILED } from "./Reports";
import RunConfirm from "./RunConfirm";
import RunnerTree, { buildBranches } from "./RunnerTree";
import StoppedNote from "./StoppedNote";
import { useLasting } from "./useLasting";
import { useRunWatch } from "./useRunWatch";
import { widenedText } from "./widened";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The query keys of the clone's tests and reports; the folder is part of each. */
export const TESTS_KEY = "pw-tests";
export const REPORTS_KEY = "pw-reports";
/** How long a listing or a start goes before the header says what it locks. */
const LASTING_MS = 1000;
/** A question before a run: the run it is about, in the mode and with the
 * tests it was asked with. `confirm` is the new repo's own question. */
type Ask = {
  action: RunAction;
  count: number;
  mode: BrowserMode;
  picked: string[];
  confirm?: { shared: boolean; debug: boolean; widened: Widened | null };
};

export default function Runner({
  clone,
  kind = "Current",
  env = "",
  locked = false,
  onBusy,
  onNewRun,
  onLasting,
}: {
  clone: string;
  kind?: RepoKind;
  /** The new repo's environment; empty until one is chosen. */
  env?: string;
  /** The repo or environment is being changed: nothing starts meanwhile. */
  locked?: boolean;
  onBusy?: (busy: boolean) => void;
  /** A run of the new repo is going, this Runner's or not. */
  onNewRun?: (going: boolean) => void;
  /** A run, or a listing that lasts, is going: not a preview. */
  onLasting?: (going: boolean) => void;
}) {
  const qc = useQueryClient();
  const isNew = kind === "New";
  /** What the commands take: `null` for the current repo. */
  const envArg = isNew ? env : null;
  const ready = !isNew || env !== "";
  const testsKey = isNew ? [TESTS_KEY, clone, env] : [TESTS_KEY, clone];
  const ticksKey = cacheKeys.pwTicks(clone, isNew ? env : undefined);
  /** Whose the new repo's asks made here are; the current repo makes none. */
  const asksKey = JSON.stringify(["runner", clone, env]);
  const ofThis = <T,>(command: (ask: string | null, stopped: () => boolean) => Promise<T>) =>
    isNew ? asked(asksKey, command) : command(null, () => false);
  const tests = useQuery({
    queryKey: testsKey,
    queryFn: () => ofThis((id) => unwrapStr(commands.pwList(clone, envArg, false, id))),
    enabled: ready,
    // Rust keeps the new repo's list and makes it again when its files
    // change, so asking each time the screen opens is cheap. The current
    // repo's changes are seen by the specs watch.
    refetchOnMount: isNew ? "always" : true,
    // A failed listing is a repo command that failed: running it again
    // unasked would only take the run slot again. The list's Refresh is the retry.
    retry: false,
    // Kept until something says it changed: a run's end, the list's
    // Refresh, the header's Refresh, an export or a Sync write.
    staleTime: Infinity,
  });
  const reports = useQuery({
    queryKey: [REPORTS_KEY, clone],
    queryFn: () => unwrapStr(commands.pwReports(clone)),
    retry: false,
    // A run's end reads them again (`fetchReports`); Refresh does too.
    staleTime: Infinity,
    // A new-repo run can end while another environment or tab is shown.
    refetchOnMount: isNew ? "always" : true,
  });
  const fetchReports = () => qc.fetchQuery({ queryKey: [REPORTS_KEY, clone], queryFn: () => unwrapStr(commands.pwReports(clone)), retry: false });

  const [ticked, setTicked] = useState<Set<string>>(() => new Set(cacheRead<string[]>(ticksKey, CACHE.picks.ttlMs) ?? []));
  const [mode, setMode] = useState<BrowserMode>("Hidden");
  /** A list, preview or start in flight. */
  const [busy, setBusy] = useState(false);
  const { output, setOutput, addLine, clearOutput } = useRunOutput();
  const [error, setError] = useState("");
  const [note, setNote] = useState("");
  const [warnings, setWarnings] = useState<string[]>([]);
  const [preview, setPreview] = useState<RunPreview | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  /** A run is being started (not a list or a preview). */
  const [starting, setStarting] = useState(false);
  const [previewing, setPreviewing] = useState(false);
  /** The new repo's runs here whose clean-up may still be to do, the one
   * going now among them. */
  const stopped = useStoppedRuns(clone, env);
  // A run cut off leaves no report: one listed means it ended by itself.
  useEffect(() => {
    for (const id of stopped) if (reports.data?.some((r) => r.run_id === id)) removeStoppedRun(clone, env, id);
  }, [stopped, reports.data, clone, env]);
  /** The button that opened the new repo's question, for focus to go back to. */
  const opener = useRef<HTMLElement | null>(null);
  const refocus = useRef(false);
  useEffect(() => {
    if (ask || !refocus.current) return;
    refocus.current = false;
    opener.current?.focus();
  }, [ask]);
  /** Counts actions, so a slow end does not speak over a newer one. */
  const action_ = useRef(0);
  /** This environment's reports; all of them for the current repo. */
  const mine = <T extends { env: string | null }>(all: T[]) => (isNew ? all.filter((r) => r.env === env) : all);
  /** The run ended: say how, show the results, and open its report. */
  const finish = (code: number | null, before: Set<string>, repoRun: RepoRun | null) => {
    const at = action_.current;
    // With a code the repo's own clean-up ran; without one it did not.
    if (repoRun) (code === null ? addStoppedRun : removeStoppedRun)(clone, repoRun.env, repoRun.run_id);
    setNote(code === null ? "The run was stopped." : code === 0 ? "The run passed." : `The run ended with failures (exit ${code}).`);
    void (async () => {
      void qc.invalidateQueries({ queryKey: [TESTS_KEY, clone] });
      try {
        const now = await fetchReports();
        // Only a report this run made: the one of its id, or one that was
        // not listed before it.
        const fresh = repoRun ? now.find((r) => r.run_id === repoRun.run_id) : mine(now).find((r) => !before.has(r.run_id));
        if (fresh?.stats?.setup_failed && action_.current === at) setNote(SETUP_FAILED);
        if (fresh) await unwrapStr(commands.pwOpenReport(clone, fresh.run_id));
      } catch (err) {
        setError(message(err));
      }
    })();
  };
  const { running, waiting, foreign, over, repoRun, started, setReportsBefore } = useRunWatch({
    clone,
    stopped,
    kind,
    env,
    asksKey,
    busy,
    addLine,
    fetchReports,
    onEnd: finish,
    onOtherEnd: (code, theirs) => {
      if (theirs && code !== null) removeStoppedRun(clone, theirs.env, theirs.run_id);
      // A list refused while that run held the slot is asked for again.
      if (tests.isError) void tests.refetch();
      // Its row appears under its environment without being asked for.
      if (isNew) void reports.refetch();
    },
  });

  // Stable, so the tree (memo) renders again only when the ticks or the
  // tests change, never for a line of output.
  const tick = useCallback(
    (ids: string[], on: boolean) => {
      setTicked((t) => {
        const next = new Set(t);
        for (const id of ids) {
          if (on) next.add(id);
          else next.delete(id);
        }
        cacheWrite(ticksKey, [...next]);
        return next;
      });
    },
    [ticksKey],
  );

  const list = useMemo(() => tests.data?.tests ?? [], [tests.data]);
  const loadErrors = tests.data?.load_errors ?? [];
  const branches = useMemo(() => buildBranches(list), [list]);
  const runnable = useMemo(() => list.filter((t) => !t.not_runnable).map((t) => t.id), [list]);
  const known = useMemo(() => new Set(runnable), [runnable]);
  const picked = [...ticked].filter((id) => known.has(id));
  const going = busy || running !== null || waiting !== null;
  const active = going || foreign !== null || locked || !ready;
  /** What Stop may end: this Runner's. */
  const stoppable = busy || running !== null || waiting?.mine === "yes" || (isNew && tests.isFetching);
  // The screen around says so while a command of this Runner is going. Not
  // for another's: the person has to be able to switch to it.
  const own = busy || running !== null || waiting?.mine === "yes";
  useEffect(() => {
    onBusy?.(own);
  }, [onBusy, own]);
  useEffect(() => () => onBusy?.(false), [onBusy]);
  const newRun = foreign?.kind === "New" || (isNew && (running !== null || starting));
  useEffect(() => {
    onNewRun?.(newRun);
  }, [onNewRun, newRun]);
  useEffect(() => () => onNewRun?.(false), [onNewRun]);
  const slow = useLasting(!previewing && (busy || waiting?.mine === "yes"), LASTING_MS);
  const lasting = running !== null || foreign !== null || slow;
  useEffect(() => {
    onLasting?.(lasting);
  }, [onLasting, lasting]);
  useEffect(() => () => onLasting?.(false), [onLasting]);

  const begin = () => {
    action_.current += 1;
    setBusy(true);
    setError("");
    setNote("");
    setWarnings([]);
    setPreview(null);
    setAsk(null);
  };

  const refresh = async () => {
    begin();
    clearOutput();
    try {
      qc.setQueryData(testsKey, await ofThis((id) => unwrapStr(commands.pwList(clone, envArg, true, id))));
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const run = async (action: RunAction, confirm = false, as: BrowserMode = mode, ids: string[] = picked) => {
    // Before anything disables it: a disabled button loses focus.
    if (!confirm) opener.current = document.activeElement as HTMLElement | null;
    begin();
    setStarting(true);
    clearOutput();
    try {
      // The ask is made at the press, so that Stop finds it while the
      // reports are still being read.
      const r = await ofThis(async (id, stopped) => {
        // What was listed before the run, so its end opens only its own report.
        const before = reports.data ?? (await fetchReports());
        if (stopped()) return null;
        setReportsBefore(new Set(mine(before).map((r) => r.run_id)));
        const answer = await unwrapStr(commands.pwRun(clone, envArg, ids, action, as, confirm, id));
        // First of all: from here on, closing the app loses the run's end.
        // This runs even when the screen has been left.
        if (answer.kind === "Started" && answer.repo_run) addStartedRun(clone, answer.repo_run.env, answer.repo_run.run_id);
        return answer;
      });
      if (!r) {
        setNote("The run was stopped.");
        return;
      }
      if (r.kind === "ConfirmDebug") {
        setAsk({ action, count: r.count, mode: as, picked: ids });
        return;
      }
      if (r.kind === "ConfirmRun") {
        if (r.env === env) setAsk({ action, count: r.count, mode: as, picked: ids, confirm: { shared: r.shared, debug: r.debug, widened: r.widened } });
        return;
      }
      setWarnings(r.warnings);
      setOutput((o) => [...(isNew ? [`Environment: ${env}`] : []), `$ ${r.command}`, r.summary, ...o]);
      started(r.run, r.repo_run);
    } catch (e) {
      setError(message(e));
    } finally {
      setStarting(false);
      setBusy(false);
    }
  };

  const showPreview = async (action: RunAction) => {
    begin();
    setPreviewing(true);
    try {
      const p = await ofThis((id) => unwrapStr(commands.pwPreview(clone, envArg, picked, action, mode, id)));
      setPreview(p);
      setWarnings(p.warnings);
    } catch (e) {
      setError(message(e));
    } finally {
      setPreviewing(false);
      setBusy(false);
    }
  };

  const stop = async () => {
    try {
      // Before its run is known, the new repo stops its own asks only.
      if (isNew && running === null) return await stopOwn(asksKey);
      let now = running ?? waiting?.run ?? null;
      let named = running !== null ? repoRun() : null;
      if (running === null) {
        // Its start may not have answered yet: the slot names it.
        const slot = await unwrapStr(commands.pwRepoRunning());
        now ??= slot?.run ?? null;
        if (slot && slot.run === now) named = slot.repo_run;
      }
      if (now === null) return;
      await unwrapStr(commands.pwRepoStop(now));
      // Already kept since it started, unless this window never heard that.
      if (isNew && named && named.env === env) addStoppedRun(clone, env, named.run_id);
    } catch (e) {
      setError(message(e));
    }
  };

  const open = async (runId: string) => {
    setError("");
    try {
      await unwrapStr(commands.pwOpenReport(clone, runId));
    } catch (e) {
      setError(message(e));
    }
  };

  const working = going;
  /** A listing that is not this screen's, named rather than "Working…". */
  const elsewhere =
    busy || !waiting || waiting.mine === "yes"
      ? ""
      : waiting.mine === "no"
        ? "The other repo's tests are being listed."
        : "Tests are being listed elsewhere.";
  const status = running !== null ? "Running…" : working ? elsewhere || "Working…" : note;
  const statusTone = working
    ? "text-accent"
    : running === null && note === "The run passed."
      ? "text-success"
      : note === SETUP_FAILED || note.startsWith("The run ended with failures")
        ? "text-danger"
        : "text-muted";

  return (
    // Side by side (wide windows) the two columns fill the tab's height and
    // end on one line, the tests and the output scrolling inside; stacked,
    // each keeps its own height and the tab scrolls.
    <section className="flex flex-col gap-3 min-[1400px]:h-full" aria-label="Runner">
      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-surface p-2">
        <Button size="sm" disabled={active || picked.length === 0} onClick={() => void run("Picked")}>
          <IconRun aria-hidden />
          {`Run picked (${picked.length})`}
        </Button>
        <Button size="sm" variant="outline" disabled={active || runnable.length === 0} onClick={() => void run("All")}>
          <IconRun aria-hidden />
          Run all
        </Button>
        <Button size="sm" variant="outline" disabled={active} onClick={() => void run("Failed")}>
          <IconRefresh aria-hidden />
          Re-run failures
        </Button>
        <Button size="sm" variant="outline" disabled={active || picked.length === 0} onClick={() => void showPreview("Picked")}>
          <IconReview aria-hidden />
          Preview
        </Button>
        <span className="mx-1 h-6 w-px bg-border" aria-hidden />
        <Select
          aria-label="Browser"
          className="w-40"
          triggerClassName="py-1.5 text-xs"
          value={mode}
          disabled={active || ask !== null}
          onChange={(e) => setMode(e.target.value as BrowserMode)}
        >
          <option value="Hidden">Browser hidden</option>
          <option value="Shown">Browser shown</option>
          <option value="Debug">Debug</option>
        </Select>
      </div>

      {ask?.confirm && (
        <RunConfirm
          env={env}
          count={ask.count}
          shared={ask.confirm.shared}
          debug={ask.confirm.debug}
          widened={ask.confirm.widened}
          failed={ask.action === "Failed"}
          onRun={() => void run(ask.action, true, ask.mode, ask.picked)}
          onCancel={() => {
            refocus.current = true;
            setAsk(null);
          }}
        />
      )}
      {ask && !ask.confirm && (
        <div className="flex flex-wrap items-center gap-2 rounded-lg border border-warning/40 bg-warning/10 p-2" role="alert">
          <span className="min-w-0 flex-1 text-sm text-text">
            {`Debug pauses at the start of every test, and this runs ${ask.count}. Run them all in debug mode?`}
          </span>
          <Button size="sm" onClick={() => void run(ask.action, true, ask.mode, ask.picked)}>
            <IconConfirm aria-hidden />
            Run in debug
          </Button>
          <Button size="sm" variant="outline" onClick={() => setAsk(null)}>
            <IconCancel aria-hidden />
            Cancel
          </Button>
        </div>
      )}
      {foreign && (
        <p role="status" className="text-xs text-warning">
          {foreign.why}
        </p>
      )}
      {/* Not before the reports are read afresh: one may have ended by itself
          while this screen was away. */}
      {isNew && over.length > 0 && reports.isFetchedAfterMount && (
        <StoppedNote runs={over} env={env} onDone={(id) => dismissStoppedRun(clone, env, id)} />
      )}
      {error && (
        <p role="alert" className="whitespace-pre-wrap text-xs text-danger">
          {error}
        </p>
      )}
      {warnings.map((w) => (
        <p key={w} className="text-xs text-warning">
          {w}
        </p>
      ))}

      <div className="grid gap-3 min-[1400px]:min-h-0 min-[1400px]:flex-1 min-[1400px]:grid-cols-2">
        <Card
          className="min-[1400px]:flex min-[1400px]:min-h-0 min-[1400px]:flex-col"
          title={
            <>
              Tests <span className="text-xs font-normal text-faint">{list.length}</span>
            </>
          }
          actions={
            <div className="flex items-center gap-1">
              <Button size="sm" variant="ghost" disabled={runnable.length === 0} onClick={() => tick(runnable, true)}>
                <IconSetDefault aria-hidden />
                Tick all
              </Button>
              <Button size="sm" variant="ghost" disabled={picked.length === 0} onClick={() => tick([...ticked], false)}>
                <IconClear aria-hidden />
                Clear
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={active || tests.isFetching}
                aria-label="Refresh the test list"
                title="List the tests in the clone again"
                onClick={() => void refresh()}
              >
                <IconRefresh aria-hidden />
                Refresh
              </Button>
            </div>
          }
          bodyClassName="max-h-[34rem] overflow-auto p-2 min-[1400px]:max-h-none min-[1400px]:min-h-0 min-[1400px]:flex-1"
        >
          {tests.isLoading && <Hint className="p-2">Listing the tests…</Hint>}
          {!ready && <Hint className="p-2">Choose an environment above to list its tests.</Hint>}
          {/* A list asked for while a run holds the slot keeps the one shown. */}
          {tests.isError && !(isNew && tests.data && isRunSlotBusy(tests.error.message)) && (
            <p className="whitespace-pre-wrap p-2 text-xs text-danger">{tests.error.message}</p>
          )}
          {tests.isSuccess && loadErrors.length > 0 && (
            // Playwright lists no test at all when one file cannot load, so
            // "no tests" would send the person looking in the wrong place.
            <div role="alert" className="space-y-1 p-2 text-xs text-danger">
              <p>Playwright could not load the tests, so none are listed:</p>
              <ul className="list-disc space-y-0.5 pl-4">
                {loadErrors.map((e) => (
                  <li key={e} className="whitespace-pre-wrap break-words">
                    {e}
                  </li>
                ))}
              </ul>
            </div>
          )}
          {tests.isSuccess && list.length === 0 && loadErrors.length === 0 && (
            <Hint className="p-2">{isNew ? "No tests listed for this environment." : "No tests under suites yet."}</Hint>
          )}
          {branches.length > 0 && <RunnerTree branches={branches} ticked={ticked} onTick={tick} />}
        </Card>

        <div className="flex min-w-0 flex-col gap-3 min-[1400px]:min-h-0">
          {preview && (
            <Card title="Preview" aria-label="Preview" className="shrink-0" bodyClassName="space-y-1 p-3">
              <Hint>
                {isNew
                  ? `Would run ${preview.expected} in ${env}. For information: the run list it names is made when the run starts.`
                  : `Would run ${preview.expected}:`}
              </Hint>
              {preview.widened && (
                <p className="text-xs text-warning">{widenedText(preview.widened, preview.expected, false)}</p>
              )}
              <pre className="overflow-x-auto rounded-md bg-surface-2 p-2 font-mono text-xs text-text">
                {`${preview.run_list ?? ""}${preview.run_list ? "\n" : ""}${preview.command}`}
              </pre>
            </Card>
          )}

          <OutputPanel output={output} status={status} statusTone={statusTone} active={stoppable} onStop={() => void stop()} />

          <Reports error={reports.isError ? reports.error.message : ""} reports={ready && reports.data ? mine(reports.data) : undefined} onOpen={(id) => void open(id)} />
        </div>
      </div>
    </section>
  );
}
