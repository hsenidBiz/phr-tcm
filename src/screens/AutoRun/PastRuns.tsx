// Everything this machine has run. Read straight off disk - a run only
// exists in Azure DevOps too once a person has reviewed it and pressed
// Send; until then, nothing here has reached Azure DevOps at all.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Fragment, useState } from "react";
import { commands, type AutoRunSuiteRef, type LocalRun_Serialize } from "../../bindings";
import { currentKey, runKey } from "../../lib/scope";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { cn } from "../../lib/cn";
import { activeEnvIdSnapshot } from "../../lib/activeEnv";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import { pagePalette } from "../../lib/reportTheme";
import {
  IconCancel,
  IconClearResults,
  IconExportReport,
  IconHideDetails,
  IconReview,
  IconShowDetails,
} from "../../lib/actionIcons";
import { plural } from "../../lib/plural";
import FiledBugs from "./FiledBugs";
import FlakyBadge from "./FlakyBadge";
import FlakyCases from "./FlakyCases";
import ResultFilterRow from "./ResultFilterRow";
import { invalidateRuns, useFlakyMarks } from "./flaky";
import RetriedBadge from "./RetriedBadge";
import RunDownloads from "./RunDownloads";
import CaseVideo, { VideoUnavailableNote } from "./CaseVideo";
import { caseTimeline } from "./videoTimeline";
import { CaseChangedBadge } from "./CaseChanged";
import NoticeBadge from "./NoticeBadge";
import BuiltBadge, { ClosedErrorsBadge, NotListedBadge } from "./BuiltBadge";
import ProductBugBadge from "./ProductBugBadge";
import { useAutoRunMode } from "./useAutoRunMode";
import PageErrorsBadge from "./PageErrorsBadge";
import { recordedBatches, resetLinesBefore, shownBatchHeading } from "./plan";
import {
  RESULT_BUCKETS,
  bucketTone,
  countBuckets,
  countFlaky,
  isFlakyFailure,
  matchesFilter,
  replayStep,
  type ResultBucket,
  type ResultFilter,
} from "./verdicts";
import { useOnEnvironmentSwitch } from "../../hooks/useOnEnvironmentSwitch";

/** A case's own verdict, text-only - a lighter touch than the pressed-button
 * tone in verdicts.ts, which this plain row was never meant to borrow. */
const rowTone: Record<string, string> = {
  Passed: "text-success",
  Failed: "text-danger",
  Blocked: "text-warning",
};

/** Epoch milliseconds as a string; the Rust side sends it that way because
 * specta will not carry a u64 across IPC. */
function when(startedAt: string): string {
  const n = Number(startedAt);
  if (!Number.isFinite(n) || n <= 0) return "unknown time";
  return new Date(n).toLocaleString();
}

/** What a Past runs filter button counts: runs, not cases - the review
 * dialog's row, which looks the same, counts cases. */
function runsTitle(f: ResultFilter): string {
  if (f === "All") return "Every run on this machine";
  if (f === "Not run") return "Runs with a case that was not run";
  if (f === "Flaky") return "Runs with a failed case marked as flaky";
  return `Runs with a ${f.toLowerCase()} case`;
}

export default function PastRuns({
  org,
  project,
  pbiId,
  suite = null,
  onReview,
  onReplay,
  replayBlocked,
  filter,
  onFilterChange,
}: {
  /** The project the screen is on: a report reads that project's
   * components. */
  org: string;
  project: string;
  /** The PBI currently selected on the Auto Test screen. A run reviewed
   * here is sent with THIS PBI's title and step ids (see `RunReview`), so
   * a run saved under a different PBI must never be offered for review
   * while some other PBI is selected - it would be sent under the wrong
   * name with every `step_ids` empty, silently. */
  pbiId: number | null;
  /** Set when the screen is on a test suite instead of a PBI (then `pbiId`
   * is null): the runs of other scopes are told apart by scope key. */
  suite?: AutoRunSuiteRef | null;
  onReview: (runId: string) => void;
  /** Replay case `caseId` in the supervised browser up to the page before
   * `step`, its first failed step. Offered only on a run of the PBI now
   * selected: the pane it opens saves under this PBI. */
  onReplay?: (caseId: number, title: string, step: number) => void;
  /** Why Replay to step waits, when it does: an unattended run is going,
   * or a discovery holds the Auto Test browser. */
  replayBlocked?: string;
  /** Which results the list shows. Held by the screen, not here: this panel
   * unmounts whenever another tab is shown, and a person who picked Failed
   * expects it to still be Failed when they come back. */
  filter: ResultFilter;
  onFilterChange: (f: ResultFilter) => void;
}) {
  const queryClient = useQueryClient();
  // Simple leaves out Replay to step; until the mode is known it is shown.
  const { mode, loading: modeLoading } = useAutoRunMode();
  const simple = !modeLoading && mode === "simple";
  /** One run at a time: Replay to step waits for an unattended run going. */
  // "Clear results" lives here, beside the runs it clears, so it reads the
  // count straight off this query. The screen's Past runs tab reads the
  // same query for its count. That second subscriber once shifted render
  // timing enough to paint a run's case title here and the matching case
  // row at the same instant - harmless now that this list and the case
  // rows are on different tabs, never shown together.
  const runs = useQuery({
    queryKey: ["autorun-runs"],
    queryFn: () => commands.autoRunListRuns(),
    retry: false,
  });
  const runCount = runs.data?.length ?? 0;
  /** Cases the person marked Flaky: their failures are counted apart, so a run does not read as failed for them. */
  const flakyIds = useFlakyMarks();
  const [clearOpen, setClearOpen] = useState(false);
  // The question was about the runs of the environment before.
  useOnEnvironmentSwitch(() => setClearOpen(false));
  // The batches whose setup lines are open, by run and the case they come before.
  const [openSetup, setOpenSetup] = useState<ReadonlySet<string>>(new Set());
  const toggleSetup = (key: string) =>
    setOpenSetup((s) => {
      const next = new Set(s);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  /** Which runs show: every one, or those with at least one case in a
   * bucket - and inside each of those, only its cases in that bucket, the
   * way the review dialog's list filters. A card's own counts always cover
   * the whole run. */
  const allRuns = runs.data ?? [];
  const runsWith: Record<ResultBucket, number> = { Passed: 0, Failed: 0, Blocked: 0, "Not run": 0 };
  let runsWithFlaky = 0;
  for (const run of allRuns) {
    const counts = countBuckets(run.cases, flakyIds);
    for (const b of RESULT_BUCKETS) if (counts[b] > 0) runsWith[b] += 1;
    if (countFlaky(run.cases, flakyIds) > 0) runsWithFlaky += 1;
  }
  const shownRuns = allRuns.filter((run) => run.cases.some((c) => matchesFilter(c, filter, flakyIds)));

  /** Housekeeping: wipe every saved run and screenshot on this machine,
   * including runs already sent to Azure DevOps - the confirm dialog says
   * so before this ever runs. Shown wherever Auto Test is (dev, or
   * unlocked); the tab is gated in one place, so no gating here. */
  const clearRuns = useMutation({
    mutationFn: () => unwrapStr(commands.autoRunClearRuns(activeEnvIdSnapshot())),
    onSuccess: async (removed) => {
      setClearOpen(false);
      await invalidateRuns(queryClient);
      toast.success(`${removed} run${removed === 1 ? "" : "s"} removed.`);
    },
    onError: (e) => toast.error(`Could not clear runs: ${e.message}`),
  });

  /** One run as a page opened in the person's browser: Rust writes it to
   * the Auto Test folder and opens it, so there is nothing to pick or save.
   * The run's time goes as this screen shows it, so the report reads in the
   * person's own locale. */
  const openReport = useMutation({
    mutationFn: (run: LocalRun_Serialize) => unwrapStr(commands.autoRunOpenReport(org, project, run.id, when(run.started_at), pagePalette())),
    onSuccess: () => toast.success("Report opened in your browser"),
    onError: (e) => toast.error(`Could not open the report: ${e.message}`),
  });

  return (
    <section className="space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-sm font-semibold text-text">Past runs</h2>
        {/* Disabled rather than hidden: a button that vanishes the moment
            it would do nothing invites "where did it go". */}
        <Button
          size="sm"
          variant="outline"
          className="hover:border-danger hover:bg-danger/10 hover:text-danger"
          disabled={runCount === 0}
          onClick={() => setClearOpen(true)}
        >
          <IconClearResults aria-hidden />
          Clear results
        </Button>
      </div>
      <p className="text-xs text-faint">
        Results are saved on this machine. Nothing goes to Azure DevOps unless you press Send to
        Azure DevOps on a run you have reviewed.
      </p>
      {runCount === 0 && <p className="text-xs text-muted">No runs on this machine yet.</p>}
      <FlakyCases />
      {runCount > 0 && (
        <ResultFilterRow
          value={filter}
          onChange={onFilterChange}
          total={runCount}
          counts={runsWith}
          flaky={runsWithFlaky}
          titleFor={runsTitle}
        />
      )}
      {runCount > 0 && shownRuns.length === 0 && (
        <p className="text-xs text-muted">No run on this machine has a case with that result.</p>
      )}
      <div className="space-y-2">
        {shownRuns.map((run) => {
          const unattended = run.mode === "unattended";
          const unconfirmed = run.cases.filter((c) => !c.verdict).length;
          const here = currentKey(pbiId, suite);
          const otherScope = here != null && runKey(run) !== here;
          const counts = countBuckets(run.cases, flakyIds);
          const flakyCount = countFlaky(run.cases, flakyIds);
          return (
            <div key={run.id} className="space-y-1 rounded-md border border-border bg-surface p-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
                  <span>{when(run.started_at)}</span>
                  <Badge>{unattended ? "unattended" : "supervised"}</Badge>
                  {/* Absent on a run saved before environments existed. */}
                  {run.environment && (
                    <Badge title="The environment this run was made in">{run.environment}</Badge>
                  )}
                </div>
                <div className="flex items-center gap-2">
                  {/* Reviewing only makes sense for an unattended run - a
                      supervised one was decided by the person watching it in
                      real time, so there is nothing here to propose again. */}
                  {run.published ? (
                    <span className="text-xs font-medium text-faint">Sent</span>
                  ) : unattended && otherScope ? (
                    <span className="text-xs font-medium text-faint">
                      {run.suite ? `for suite ${run.suite.title || `#${run.suite.suite_id}`}` : `for PBI #${run.pbi_id}`}
                    </span>
                  ) : unattended ? (
                    <div className="flex items-center gap-2">
                      {unconfirmed > 0 && (
                        <span className="text-xs text-muted">{unconfirmed} to review</span>
                      )}
                      <Button size="sm" variant="outline" onClick={() => onReview(run.id)}>
                        <IconReview aria-hidden />
                        {unconfirmed > 0 ? "Review" : "Open review"}
                      </Button>
                    </div>
                  ) : null}
                  {/* Any run, sent or not, supervised or not: a report is a
                      page to read, and changes nothing. */}
                  <Button
                    size="sm"
                    variant="outline"
                    aria-label={`Open a report of the run from ${when(run.started_at)}`}
                    title="Open this run's report in your browser"
                    disabled={openReport.isPending}
                    onClick={() => openReport.mutate(run)}
                  >
                    <IconExportReport aria-hidden />
                    Report
                  </Button>
                </div>
              </div>
              {/* The whole run at a glance, whatever the filter shows. */}
              <div role="group" aria-label="Results" className="flex flex-wrap gap-x-3 text-xs font-medium">
                {RESULT_BUCKETS.filter((b) => counts[b] > 0).map((b) => (
                  <span key={b} className={bucketTone[b]}>
                    {counts[b]} {b.toLowerCase()}
                  </span>
                ))}
                {flakyCount > 0 && (
                  <span className="text-warning" title="Failed cases marked as flaky">
                    {flakyCount} flaky
                  </span>
                )}
              </div>
              {(run.network_pauses ?? []).length > 0 && (
                <p className="text-xs text-warning">
                  {(run.network_pauses ?? []).length} network pause{(run.network_pauses ?? []).length === 1 ? "" : "s"}
                </p>
              )}
              <VideoUnavailableNote run={run} />
              <ul className="space-y-1">
                {run.cases.filter((c) => matchesFilter(c, filter, flakyIds)).map((c, i, shown) => {
                  const replayTo = onReplay && !otherScope ? replayStep(c) : null;
                  const heading = shownBatchHeading(recordedBatches(run), shown, i);
                  const setupLines = resetLinesBefore(run.resets, c.case_id);
                  const setupKey = `${run.id}-${c.case_id}`;
                  const setupOpen = openSetup.has(setupKey);
                  return (
                    <Fragment key={`${run.id}-${c.case_id}`}>
                      {/* The batch that starts here (or its first case this
                          filter shows), where the run paused before it and
                          how it went on. */}
                      {heading && (
                        <li className="pt-1">
                          <h3 className="text-xs font-semibold text-text">{heading}</h3>
                        </li>
                      )}
                      {/* The pause lines the run recorded before this case,
                          folded into one line; their words are the report's
                          and are shown unchanged once it is opened. */}
                      {setupLines.length > 0 && (
                        <li className="flex">
                          <button
                            type="button"
                            aria-expanded={setupOpen}
                            onClick={() => toggleSetup(setupKey)}
                            className="inline-flex items-center gap-1 rounded-full bg-warning/15 px-2 py-0.5 text-[11px] font-medium text-warning transition-colors hover:bg-warning/25 focus-visible:outline-2 focus-visible:outline-accent [&_svg]:size-3 [&_svg]:shrink-0"
                          >
                            {setupOpen ? <IconHideDetails aria-hidden /> : <IconShowDetails aria-hidden />}
                            <span className="label-trim">
                              {`${plural(setupLines.length, "setup task")} done before this batch`}
                            </span>
                          </button>
                        </li>
                      )}
                      {setupOpen &&
                        setupLines.map((line) => (
                          <li key={line} className="border-l-2 border-l-warning pl-2 text-xs text-warning">
                            {line}
                          </li>
                        ))}
                      <li
                        aria-label={`Run of ${c.title}`}
                        className="rounded-md border border-border/60 bg-surface px-3 py-2 text-sm"
                      >
                        {/* One line: id, title, result, then the buttons. It wraps
                            only when the window is narrow, the title giving way first. */}
                        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                          <span className="id-mono text-faint">#{c.case_id}</span>
                          <span className="min-w-0 flex-1 basis-40 truncate text-text" title={c.title}>
                            {c.title}
                          </span>
                          <RetriedBadge first={c.retried} />
                          {run.changed_cases?.includes(c.case_id) && <CaseChangedBadge ran />}
                          <NoticeBadge notice={c.notice} />
                          <BuiltBadge built={c.built} />
                          <NotListedBadge names={c.not_listed} />
                          <ClosedErrorsBadge closed={c.closed_errors} />
                          <ProductBugBadge bugs={c.product_bugs} />
                          <PageErrorsBadge seen={c.page_errors_seen} />
                          {c.verdict ? (
                            <span className={cn("text-xs font-medium", rowTone[c.verdict] ?? "text-faint")}>
                              {c.verdict}
                            </span>
                          ) : c.proposed ? (
                            <span className="text-xs font-medium text-faint">proposed {c.proposed}</span>
                          ) : (
                            <span className="text-xs font-medium text-faint">unset</span>
                          )}
                          {isFlakyFailure(c, flakyIds) && <FlakyBadge />}
                          <FiledBugs bugs={c.bugs} />
                          <CaseVideo compact name={c.video} timeline={caseTimeline(c)} />
                          {replayTo !== null && !simple && (
                            <Button
                              size="sm"
                              variant="outline"
                              aria-label={`Replay to step ${replayTo} for case ${c.case_id}`}
                              className="disabled:pointer-events-auto"
                              disabled={Boolean(replayBlocked)}
                              title={replayBlocked}
                              onClick={() => onReplay?.(c.case_id, c.title, replayTo)}
                            >
                              Replay to step {replayTo}
                            </Button>
                          )}
                        </div>
                        {c.note && <p className="mt-0.5 text-xs text-muted">{c.note}</p>}
                        {/* The files its steps saved; nothing for a case that saved none. */}
                        <RunDownloads runId={run.id} steps={c.steps} className="mt-1" />
                      </li>
                    </Fragment>
                  );
                })}
              </ul>
            </div>
          );
        })}
      </div>

      {clearOpen && (
        <Modal onClose={() => setClearOpen(false)} className="flex w-full max-w-md flex-col gap-4 p-5">
          <h2 className="text-sm font-semibold text-text">Clear results?</h2>
          <p className="text-xs text-muted">
            This removes every Auto Test result and picture on this machine, including runs already
            sent to Azure DevOps (those stay there). Nothing in Azure DevOps changes.
          </p>
          <div className="flex justify-end gap-2">
            <Button
              variant="ghost"
              size="sm"
              disabled={clearRuns.isPending}
              onClick={() => setClearOpen(false)}
            >
              <IconCancel aria-hidden />
              Cancel
            </Button>
            <Button
              size="sm"
              variant="danger"
              disabled={clearRuns.isPending}
              onClick={() => clearRuns.mutate()}
            >
              <IconClearResults aria-hidden />
              {clearRuns.isPending ? "Clearing" : `Clear ${runCount} run${runCount === 1 ? "" : "s"}`}
            </Button>
          </div>
        </Modal>
      )}
    </section>
  );
}
