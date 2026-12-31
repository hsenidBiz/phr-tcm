// The new repo's Sync: every case that has a script or was handed over, where
// its test stands (Rust works that out), and Prepare for the ticked ones.

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { Button } from "../../components/ui/button";
import { IconExport, IconRefresh } from "../../lib/actionIcons";
import NewCaseTable from "./NewCaseTable";
import { NEW_CASES_KEY } from "./newSyncRules";
import { Hint } from "./parts";
import PreparedCards from "./PreparedCards";
import { ExportClosed } from "./syncParts";
import { useNewSync } from "./useNewSync";
import { usePrepare } from "./usePrepare";

export default function NewSync({ clone, org, project }: { clone: string; org: string; project: string }) {
  const qc = useQueryClient();
  const sync = useNewSync({ clone, org, project, caseIds: null, tickedByDefault: false });
  const { states, rows, picked } = sync;
  const { prepare, busy, waiting, error, result } = usePrepare(clone, org, project);
  /** The cards show under the list: brought into view when they come. */
  const resultRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (result) resultRef.current?.scrollIntoView?.({ block: "nearest", behavior: "smooth" });
  }, [result]);

  const run = async () => {
    if (await prepare(picked)) sync.clearTicks();
  };
  const refresh = () => {
    void states.refetch();
    void qc.invalidateQueries({ queryKey: [NEW_CASES_KEY] });
  };

  return (
    <section className="space-y-3" aria-label="Sync">
      {sync.refusal ? (
        <ExportClosed why={sync.refusal} />
      ) : (
        <>
          {/* Stays in reach down a long list. */}
          <div className="sticky top-0 z-10 flex flex-wrap items-center gap-2 rounded-lg border border-border bg-surface p-2">
            <Button size="sm" disabled={busy || waiting || picked.length === 0} onClick={() => void run()}>
              <IconExport aria-hidden />
              {`Prepare (${picked.length})`}
            </Button>
            <span className="flex-1" />
            <span role="status" className="text-xs text-accent">
              {busy ? "Preparing…" : ""}
            </span>
            <Button size="sm" variant="ghost" disabled={busy || states.isFetching} onClick={refresh}>
              <IconRefresh aria-hidden />
              Refresh
            </Button>
          </div>
          <Hint>
            Prepare writes a hand-over file for each ticked case under .qa-runs in the new repo, and a prompt for Claude Code.
          </Hint>
          {error && <p className="whitespace-pre-wrap text-xs text-danger">{error}</p>}
          {states.isLoading && <Hint>Reading where each case stands…</Hint>}
          {states.isError && <p className="whitespace-pre-wrap text-xs text-danger">{states.error.message}</p>}
          {states.isSuccess && rows.length === 0 && <Hint>No scripts or hand-overs in this project yet.</Hint>}
          {rows.length > 0 && (
            <NewCaseTable
              rows={rows}
              changed={sync.changed}
              isTicked={sync.isTicked}
              tick={sync.tick}
              clearTicks={sync.clearTicks}
              disabled={busy}
              prompts
            />
          )}
          <div ref={resultRef}>{result && <PreparedCards clone={clone} result={result} />}</div>
        </>
      )}
    </section>
  );
}
