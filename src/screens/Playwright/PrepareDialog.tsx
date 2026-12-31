// Export to Playwright: this PBI's cases, where each stands in the new repo,
// and Prepare, which writes a hand-over file and a prompt per ticked case
// (./PreparedCards). It asks for the new repo's folder first when there is
// none, and never needs the old repo.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { useId, useState } from "react";
import { commands } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { useCloseOnEnvironmentChange } from "../../hooks/useCloseOnEnvironmentChange";
import { IconBrowse, IconCancel, IconExport } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { MODAL_LARGE } from "../AutoRun/modalWidths";
import ExportEnvironment from "./ExportEnvironment";
import NewCaseTable from "./NewCaseTable";
import { Hint } from "./parts";
import PreparedCards from "./PreparedCards";
import { ExportClosed } from "./syncParts";
import { useNewSync } from "./useNewSync";
import { usePrepare } from "./usePrepare";

export default function PrepareDialog({
  org,
  project,
  pbiId,
  caseIds,
  onClose,
}: {
  org: string;
  project: string;
  /** 0 for a test suite's cases. */
  pbiId: number;
  caseIds: number[];
  onClose: () => void;
}) {
  // What it holds is this environment's: it never outlives a switch.
  useCloseOnEnvironmentChange(onClose);
  const qc = useQueryClient();
  const titleId = useId();
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: () => commands.getAppSettings() });
  const clone = settings.data?.playwright_new_clone ?? "";
  const sync = useNewSync({ clone, org, project, caseIds, tickedByDefault: true });
  const { states, picked } = sync;
  const { prepare, busy, waiting, error, result } = usePrepare(clone, org, project);
  const [choosing, setChoosing] = useState(false);
  const [chooseNote, setChooseNote] = useState("");

  const choose = async () => {
    setChoosing(true);
    setChooseNote("");
    try {
      const path = await open({ directory: true });
      if (typeof path !== "string" || !path) return;
      const saved = await unwrapStr(commands.choosePlaywrightFolder(path));
      qc.setQueryData(["app-settings"], saved);
      if (!saved.playwright_new_clone) {
        setChooseNote("That folder was saved as the old repo. Choose your clone of PHR-QADEV-AUTOMATION.");
      }
    } catch (e) {
      setChooseNote(e instanceof Error ? e.message : String(e));
    } finally {
      setChoosing(false);
    }
  };

  // A case with no script and no hand-over has nothing to say: only counted.
  const rows = sync.rows.filter((r) => r.has_script || r.prepared_at !== null || r.state.kind !== "NoScript");
  const hidden = sync.rows.length - rows.length;
  const offered = clone !== "" && !sync.refusal && !result;

  return (
    <Modal onClose={() => !busy && onClose()} labelledBy={titleId} className={`${MODAL_LARGE} flex flex-col overflow-hidden`}>
      <div className="space-y-2 border-b border-border px-5 pt-4 pb-3">
        <h2 id={titleId} className="text-base font-semibold text-text">
          Export to Playwright
        </h2>
        <Hint>
          Writes a hand-over file for each ticked case of {pbiId ? `PBI ${pbiId}` : "this suite"} into the new Playwright repo.
          Nothing is run, committed or pushed.
        </Hint>
        {clone && <ExportEnvironment newRepo />}
      </div>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-5 py-4">
        {settings.isLoading && <Hint>Loading…</Hint>}
        {settings.isSuccess && !clone && (
          <div className="space-y-2 rounded-lg border border-dashed border-border px-4 py-6 text-center">
            <p className="text-sm text-text">
              No folder for the new Playwright repo yet. Choose your clone of PHR-QADEV-AUTOMATION.
            </p>
            <Button size="sm" disabled={choosing} onClick={() => void choose()}>
              <IconBrowse aria-hidden />
              Choose folder
            </Button>
            {chooseNote && (
              <p role="alert" className="text-xs text-warning">
                {chooseNote}
              </p>
            )}
          </div>
        )}
        {sync.refusal && <ExportClosed why={sync.refusal} />}
        {error && <p className="whitespace-pre-wrap text-xs text-danger">{error}</p>}
        {result && <PreparedCards clone={clone} result={result} />}
        {offered && (
          <>
            {states.isLoading && <Hint>Reading where each case stands…</Hint>}
            {states.isError && <p className="whitespace-pre-wrap text-xs text-danger">{states.error.message}</p>}
            {states.isSuccess && rows.length === 0 && <Hint>None of these cases has an Auto Test script yet.</Hint>}
            {rows.length > 0 && (
              <NewCaseTable
                rows={rows}
                changed={sync.changed}
                isTicked={sync.isTicked}
                tick={sync.tick}
                clearTicks={sync.clearTicks}
                disabled={busy}
              />
            )}
            {hidden > 0 && (
              <Hint>{`${hidden} ${hidden === 1 ? "case without a script is" : "cases without a script are"} not shown.`}</Hint>
            )}
          </>
        )}
      </div>

      <div className="flex items-center justify-end gap-2 border-t border-border bg-surface px-5 py-3">
        <span role="status" className="mr-auto text-xs text-accent">
          {busy ? "Preparing…" : ""}
        </span>
        <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          <IconCancel aria-hidden />
          {result ? "Close" : "Cancel"}
        </Button>
        {offered && (
          <Button size="sm" disabled={busy || waiting || states.isFetching || picked.length === 0} onClick={() => void prepare(picked)}>
            <IconExport aria-hidden />
            {`Prepare (${picked.length})`}
          </Button>
        )}
      </div>
    </Modal>
  );
}
