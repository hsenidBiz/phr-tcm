// The Playwright tab's Runner: the repo's tests as a tree, run the way
// `npm run qa` runs them. Rust writes the run list, dry-counts it and refuses
// a run whose count disagrees (pw_repo::runner); this screen picks, shows the
// output as it streams, stops, and lists the reports.
//
// A toolbar of run actions and the browser mode; then the tree and, beside
// it on a wide window, the output console (its own Stop, following new lines
// while it is scrolled to the bottom) and the reports.
//
// The ticks are remembered per clone (lib/cache, `cacheKeys.pwTicks`).

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { commands, type BrowserMode, type RunAction, type RunPreview } from "../../bindings";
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
import { Card, Hint } from "./parts";
import OutputPanel, { useRunOutput } from "./OutputPanel";
import Reports from "./Reports";
import RunnerTree, { buildBranches } from "./RunnerTree";
import { useRunWatch } from "./useRunWatch";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The query keys of the clone's tests and reports; the folder is part of each. */
export const TESTS_KEY = "pw-tests";
export const REPORTS_KEY = "pw-reports";
/** The debug question: the run it is about, in the mode it was asked in. */
type Ask = { action: RunAction; count: number; mode: BrowserMode };

function readTicks(clone: string): Set<string> {
  return new Set(cacheRead<string[]>(cacheKeys.pwTicks(clone), CACHE.picks.ttlMs) ?? []);
}

export default function Runner({ clone, onBusy }: { clone: string; onBusy?: (busy: boolean) => void }) {
  const qc = useQueryClient();
  const tests = useQuery({
    queryKey: [TESTS_KEY, clone],
    queryFn: () => unwrapStr(commands.pwList(clone, null, false)),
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
  });
  const fetchReports = () => qc.fetchQuery({ queryKey: [REPORTS_KEY, clone], queryFn: () => unwrapStr(commands.pwReports(clone)), retry: false });

  const [ticked, setTicked] = useState<Set<string>>(() => readTicks(clone));
  const [mode, setMode] = useState<BrowserMode>("Hidden");
  /** A list, preview or start in flight. */
  const [busy, setBusy] = useState(false);
  const { output, setOutput, addLine, clearOutput } = useRunOutput();
  const [error, setError] = useState("");
  const [note, setNote] = useState("");
  const [warnings, setWarnings] = useState<string[]>([]);
  const [preview, setPreview] = useState<RunPreview | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  /** The run ended: say how, show the results, and open its report. */
  const finish = (code: number | null, before: Set<string>) => {
    setNote(code === null ? "The run was stopped." : code === 0 ? "The run passed." : `The run ended with failures (exit ${code}).`);
    void (async () => {
      void qc.invalidateQueries({ queryKey: [TESTS_KEY, clone] });
      try {
        const now = await fetchReports();
        // Only a report this run made: one that was not listed before it.
        const fresh = now.find((r) => !before.has(r.run_id));
        if (fresh) await unwrapStr(commands.pwOpenReport(clone, fresh.run_id));
      } catch (err) {
        setError(message(err));
      }
    })();
  };
  const { running, waitingOn, started, setReportsBefore } = useRunWatch({ busy, addLine, fetchReports, onEnd: finish });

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
        cacheWrite(cacheKeys.pwTicks(clone), [...next]);
        return next;
      });
    },
    [clone],
  );

  const list = useMemo(() => tests.data?.tests ?? [], [tests.data]);
  const loadErrors = tests.data?.load_errors ?? [];
  const branches = useMemo(() => buildBranches(list), [list]);
  const known = useMemo(() => new Set(list.map((t) => t.id)), [list]);
  const picked = [...ticked].filter((id) => known.has(id));
  const active = busy || running !== null || waitingOn !== null;
  // The screen around says so while a command of this Runner is going.
  useEffect(() => {
    onBusy?.(active);
  }, [onBusy, active]);
  useEffect(() => () => onBusy?.(false), [onBusy]);

  const begin = () => {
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
      qc.setQueryData([TESTS_KEY, clone], await unwrapStr(commands.pwList(clone, null, true)));
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const run = async (action: RunAction, confirm = false, as: BrowserMode = mode) => {
    begin();
    clearOutput();
    try {
      // What was listed before the run, so its end opens only its own report.
      const before = reports.data ?? (await fetchReports());
      setReportsBefore(new Set(before.map((r) => r.run_id)));
      const r = await unwrapStr(commands.pwRun(clone, null, picked, action, as, confirm));
      if (r.kind === "ConfirmDebug") {
        setAsk({ action, count: r.count, mode: as });
        return;
      }
      // The new repo's own question; this screen runs the current repo only.
      if (r.kind === "ConfirmRun") return;
      setWarnings(r.warnings);
      setOutput((o) => [`$ ${r.command}`, r.summary, ...o]);
      started(r.run);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const showPreview = async (action: RunAction) => {
    begin();
    try {
      const p = await unwrapStr(commands.pwPreview(clone, null, picked, action, mode));
      setPreview(p);
      setWarnings(p.warnings);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  const stop = async () => {
    try {
      const now = running ?? waitingOn ?? (await unwrapStr(commands.pwRepoRunning()))?.run ?? null;
      if (now !== null) await unwrapStr(commands.pwRepoStop(now));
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

  const working = running !== null || waitingOn !== null || busy;
  const status = running !== null ? "Running…" : working ? "Working…" : note;
  const statusTone = working
    ? "text-accent"
    : running === null && note === "The run passed."
      ? "text-success"
      : note.startsWith("The run ended with failures")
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
        <Button size="sm" variant="outline" disabled={active || list.length === 0} onClick={() => void run("All")}>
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

      {ask && (
        <div className="flex flex-wrap items-center gap-2 rounded-lg border border-warning/40 bg-warning/10 p-2" role="alert">
          <span className="min-w-0 flex-1 text-sm text-text">
            {`Debug pauses at the start of every test, and this runs ${ask.count}. Run them all in debug mode?`}
          </span>
          <Button size="sm" onClick={() => void run(ask.action, true, ask.mode)}>
            <IconConfirm aria-hidden />
            Run in debug
          </Button>
          <Button size="sm" variant="outline" onClick={() => setAsk(null)}>
            <IconCancel aria-hidden />
            Cancel
          </Button>
        </div>
      )}
      {error && <p className="whitespace-pre-wrap text-xs text-danger">{error}</p>}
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
              <Button size="sm" variant="ghost" disabled={list.length === 0} onClick={() => tick(list.map((t) => t.id), true)}>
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
          {tests.isError && <p className="whitespace-pre-wrap p-2 text-xs text-danger">{tests.error.message}</p>}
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
            <Hint className="p-2">No tests under suites yet.</Hint>
          )}
          {branches.length > 0 && <RunnerTree branches={branches} ticked={ticked} onTick={tick} />}
        </Card>

        <div className="flex min-w-0 flex-col gap-3 min-[1400px]:min-h-0">
          {preview && (
            <Card title="Preview" aria-label="Preview" className="shrink-0" bodyClassName="space-y-1 p-3">
              <Hint>{`Would run ${preview.expected}:`}</Hint>
              <pre className="overflow-x-auto rounded-md bg-surface-2 p-2 font-mono text-xs text-text">
                {`${preview.run_list ?? ""}${preview.run_list ? "\n" : ""}${preview.command}`}
              </pre>
            </Card>
          )}

          <OutputPanel output={output} status={status} statusTone={statusTone} active={active} onStop={() => void stop()} />

          <Reports error={reports.isError ? reports.error.message : ""} reports={reports.data} onOpen={(id) => void open(id)} />
        </div>
      </div>
    </section>
  );
}
