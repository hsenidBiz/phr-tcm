// Which test cases of the new repo have an automated test: the repo's record,
// and beside it what the chosen environment would run. The record shows at
// once; the environment's answers arrive with its test list, whose output and
// Stop are here too.

import { useEffect } from "react";
import { commands, events } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconRefresh } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { countCases } from "../../lib/pwCoverage";
import type { Where } from "./CoverageCaseRow";
import CoverageList from "./CoverageList";
import OutputPanel, { useRunOutput } from "./OutputPanel";
import { Hint, Stat } from "./parts";
import { useCoverage } from "./useCoverage";
import { useOwnListing } from "./useOwnListing";

export default function Coverage({ clone, env, shown, org, project }: { clone: string; env: string; shown: boolean } & Where) {
  const { coverage, error, checking, reading, refresh } = useCoverage({ clone, env, shown });
  const { output, addLine, clearOutput } = useRunOutput();
  const offer = useOwnListing({ env, listing: checking, onLine: addLine });
  useEffect(() => {
    const lines = events.pwOutput.listen((e) => offer(e.payload.run, e.payload.line));
    return () => void lines.then((un) => un()).catch(() => {});
  }, [offer]);
  // The panel holds one listing: the newest, of the environment shown.
  useEffect(() => {
    if (checking) clearOutput();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [checking, env]);

  /** Ends this environment's listing; nothing asks for it again. */
  const stop = async () => {
    const now = await unwrapStr(commands.pwRepoRunning()).catch(() => null);
    if (now?.brief && now.kind === "New" && now.env === env) await unwrapStr(commands.pwRepoStop(now.run)).catch(() => {});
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
                ? `Checked against the tests of ${env}.`
                : coverage
                  ? "This is the repo's record only."
                  : ""}
        </p>
        <Button size="sm" variant="outline" disabled={checking || reading} onClick={refresh}>
          <IconRefresh aria-hidden />
          {error ? "Try again" : "Refresh"}
        </Button>
      </div>
      {error && (
        <p role="alert" className="whitespace-pre-wrap text-xs text-danger">
          {error}
        </p>
      )}
      {env && (checking || (error && output.length > 0)) && (
        <OutputPanel output={output} status={checking ? "Listing the tests…" : ""} statusTone="text-accent" active={checking} onStop={() => void stop()} />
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
