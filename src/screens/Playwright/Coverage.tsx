// Which test cases of the new repo have an automated test: the repo's record,
// and beside it what the chosen environment would run. The record shows at
// once; the environment's answers arrive with its test list, whose output and
// Stop are here too.

import { useState } from "react";
import { Button } from "../../components/ui/button";
import { IconRefresh, IconStop } from "../../lib/actionIcons";
import { countCases } from "../../lib/pwCoverage";
import { stopOwn } from "./asks";
import type { Where } from "./CoverageCaseRow";
import CoverageList from "./CoverageList";
import OutputPanel from "./OutputPanel";
import { Hint, Stat } from "./parts";
import { useAskOutput } from "./useAskOutput";
import { coverageAsks, useCoverage } from "./useCoverage";

export default function Coverage({ clone, env, shown, org, project }: { clone: string; env: string; shown: boolean } & Where) {
  const { coverage, error, stale, checking, reading, refresh } = useCoverage({ clone, env, shown });
  const output = useAskOutput(env, (e) => coverageAsks(clone, e));

  /** Why the last Stop could not be made. */
  const [stopFailed, setStopFailed] = useState("");
  /** Ends this view's own listing of this environment; nothing asks again. */
  const stop = () => {
    setStopFailed("");
    void stopOwn(coverageAsks(clone, env)).catch((e: unknown) => setStopFailed(e instanceof Error ? e.message : String(e)));
  };

  const totals = coverage && countCases(coverage.cases);
  return (
    <section className="space-y-3" aria-label="Coverage">
      <div className="flex flex-wrap items-center gap-2">
        <p role="status" className="min-w-0 flex-1 text-xs text-muted">
          {checking
            ? `Checking which tests run in ${env}`
            : !env
              ? "This is the repo's record only. Choose an environment above to see which tests run."
              : coverage?.listed
                ? // Not said of an answer from before: the line below says that.
                  stale
                  ? ""
                  : `Checked against the tests of ${env}.`
                : coverage
                  ? "This is the repo's record only."
                  : ""}
        </p>
        {checking && (
          <Button size="sm" variant="outline" onClick={stop}>
            <IconStop aria-hidden />
            Stop
          </Button>
        )}
        <Button size="sm" variant="outline" disabled={checking || reading} onClick={refresh}>
          <IconRefresh aria-hidden />
          Refresh
        </Button>
      </div>
      {error && (
        <p role="alert" className="whitespace-pre-wrap text-xs text-danger">
          {error}
        </p>
      )}
      {checking && stopFailed && (
        <p role="alert" className="whitespace-pre-wrap text-xs text-danger">
          {stopFailed}
        </p>
      )}
      {stale && <p className="text-xs text-warning">{`What is below is from before: ${env} could not be checked now.`}</p>}
      {/* Only after a failure: while listing, the line above says so. */}
      {env && !checking && error && output.length > 0 && (
        <OutputPanel output={output} status="" statusTone="" active={false} onStop={stop} />
      )}
      {!coverage && !error && <Hint>Reading the coverage record…</Hint>}
      {coverage && totals && (
        <>
          {coverage.skipped > 0 && (
            <p className="text-xs text-warning">
              {`TCM could not read ${coverage.skipped} ${coverage.skipped === 1 ? "entry" : "entries"} of the coverage record.`}
            </p>
          )}
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4" role="group" aria-label="Totals of the record">
            <Stat value={totals.cases} label={totals.cases === 1 ? "case in the record" : "cases in the record"} />
            <Stat value={totals.automated} label="automated" />
            <Stat value={totals.notAutomated} label="not automated" />
            <Stat value={totals.changed} label="case changed since" />
          </div>
          <CoverageList coverage={coverage} env={env} org={org} project={project} />
        </>
      )}
    </section>
  );
}
