// Areas and accounts, opened from the old repo's Sync: where each area and case
// goes in the clone, which repo user each of TCM's accounts signs in as and
// which common component each Auto Test component stands for. Update reads
// these. Nothing is exported from here: Save keeps the map and Close closes.
//
// The listed cases, grouped by Module, are beside the mappings (./MappingsCard).
// A case goes to its area's folder unless it is given its own (./CaseFolder).
// Modules come from Azure DevOps, since the area of a script that names none is
// picked by its case's Module.

import { useEffect, useId, useState } from "react";
import type { PreviewCase } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { useCloseOnEnvironmentChange } from "../../hooks/useCloseOnEnvironmentChange";
import { IconBrowse, IconCancel, IconConfirm } from "../../lib/actionIcons";
import { MODAL_LARGE } from "../AutoRun/modalWidths";
import CaseFolder from "./CaseFolder";
import { caseFolders } from "./caseFolders";
import { readCaseModules } from "./caseModules";
import { AddUserCommand, byModule, CaseText, FolderHints } from "./caseRowParts";
import MappingsCard from "./MappingsCard";
import { Card, Hint, StatusBadge } from "./parts";
import { usePlacements } from "./usePlacements";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Stands for the Modules while they are being read. */
const NONE: [number, string][] = [];

/** A case's lines under its number and title line up with the title. */
const INDENT = "ml-[4.75rem]";

export default function AreasAndAccounts({
  org,
  project,
  clone,
  caseIds,
  moduleRef,
  onSaved,
  onClose,
}: {
  org: string;
  project: string;
  clone: string;
  /** The cases listed, as they were when the window opened. */
  caseIds: number[];
  /** The project's Module field, if it has one. */
  moduleRef: string | null;
  /** The map was written: what depends on it is read again. */
  onSaved: () => void;
  onClose: () => void;
}) {
  // What it holds is this environment's: it never outlives a switch.
  useCloseOnEnvironmentChange(onClose);
  const titleId = useId();
  const [ids] = useState(caseIds);
  /** Each case's Module; null while they are being read. */
  const [modules, setModules] = useState<[number, string][] | null>(null);
  const [modulesError, setModulesError] = useState("");
  /** The map was written but the rows could not be read again: they are from
   * before it, so nothing is saved over it from them. */
  const [outdated, setOutdated] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const placements = usePlacements({ org, project, caseIds: ids, modules: modules ?? NONE, clone });
  const { preview, areas, users, refresh, invalid, invalidOwn, unsaved } = placements;
  const folders = caseFolders(placements);

  /** Runs `work`, showing a refusal in the window instead of closing. */
  const attempt = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    let live = true;
    void (async () => {
      let read: [number, string][] = [];
      if (moduleRef) {
        const found = await readCaseModules(org, ids, moduleRef, () => live);
        read = found.modules;
        if (live && found.unread > 0) {
          const cases = found.unread === 1 ? "1 case" : `${found.unread} cases`;
          setModulesError(
            `The Module of ${cases} could not be read, so a case placed by its Module has no area here. ${found.why}`,
          );
        }
      }
      if (live) setModules(read);
    })();
    return () => {
      live = false;
    };
    // Mounted fresh on every open.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Not through `attempt`: nothing is being changed, so it can be closed.
  useEffect(() => {
    if (modules) void refresh().catch((e) => setError(message(e)));
    // `refresh` changes only with the Modules.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [modules]);

  const save = () =>
    attempt(async () => {
      const written = await placements.writeMap();
      if (!written) return;
      onSaved();
      try {
        await refresh();
      } catch (e) {
        placements.markSaved(written);
        setOutdated(true);
        setError(
          `Your settings were saved, but the list could not be read again: ${message(e)} Close this window and open it again to change them.`,
        );
      }
    });

  const listed = (preview?.cases ?? []).filter((c) => c.has_script);

  const caseRow = (c: PreviewCase) => (
    <div key={c.case_id} className="space-y-1.5 px-3 py-2">
      <div className="flex items-start gap-3">
        <CaseText c={c} />
        {(c.excluded || !c.exportable) && (
          <span className="shrink-0 pt-0.5">
            {c.excluded ? (
              <StatusBadge tone="muted" title={c.repo_note ?? "Excluded in the repo"}>
                Excluded
              </StatusBadge>
            ) : c.needs_folder ? (
              <StatusBadge tone="warning" title={c.reason ?? undefined}>
                Needs a folder
              </StatusBadge>
            ) : (
              <StatusBadge tone="danger" title={c.reason ?? undefined}>
                Cannot update
              </StatusBadge>
            )}
          </span>
        )}
      </div>
      <CaseFolder c={c} placements={placements} folders={folders} busy={busy} indent={INDENT} />
      <AddUserCommand c={c} indent={INDENT} />
    </div>
  );

  return (
    <Modal onClose={() => !busy && onClose()} labelledBy={titleId} className={`${MODAL_LARGE} flex flex-col overflow-hidden`}>
      <div className="space-y-2 border-b border-border px-5 pt-4 pb-3">
        <div>
          <h2 id={titleId} className="text-base font-semibold text-text">Areas and accounts</h2>
          <Hint>Where Update puts each case in your clone of the Playwright repo, and which repo user it runs as.</Hint>
        </div>
        <div className="flex min-w-0 items-center gap-2 rounded-md border border-border bg-bg px-2.5 py-1.5">
          <IconBrowse aria-hidden className="size-4 shrink-0 text-muted" />
          <span className="min-w-0 flex-1 truncate font-mono text-xs text-text" title={clone}>
            {clone}
          </span>
        </div>
        {preview && !preview.clone_ok && preview.clone_problem && <p className="text-xs text-danger">{preview.clone_problem}</p>}
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
        {error && <p className="whitespace-pre-wrap rounded-md border border-danger/40 bg-danger/10 p-2 text-xs text-danger">{error}</p>}
        {modulesError && <p className="text-xs text-warning">{modulesError}</p>}
        {!preview && !error && <Hint>Reading the cases…</Hint>}

        {preview && areas && users && (
          <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_24rem] lg:items-start">
            <Card
              title={
                <>
                  Cases <span className="text-xs font-normal text-faint">{listed.length}</span>
                </>
              }
              aria-label="Cases"
              // The folder lists open past the card's edge.
              className="overflow-visible"
            >
              <div className="space-y-0.5 border-b border-border px-3 py-2">
                <FolderHints cases={listed} placements={placements} folders={folders} busy={busy} />
              </div>
              {byModule(listed, modules ?? NONE).map(([name, rows]) => (
                <div key={name} role="group" aria-label={name}>
                  <div className="border-b border-border bg-surface-2 px-3 py-1 text-xs font-medium text-muted">
                    {name} <span className="text-faint">{rows.length}</span>
                  </div>
                  <div className="divide-y divide-border">{rows.map(caseRow)}</div>
                </div>
              ))}
            </Card>

            <MappingsCard clone={clone} placements={placements} folders={folders} busy={busy} />
          </div>
        )}
      </div>

      <div className="flex items-center justify-end gap-2 border-t border-border bg-surface px-5 py-3">
        {preview && unsaved && <Hint className="mr-auto text-warning">Not saved yet</Hint>}
        <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          <IconCancel aria-hidden />
          Close
        </Button>
        <Button size="sm" disabled={busy || !preview || outdated || invalid.size > 0 || invalidOwn.size > 0} onClick={() => void save()}>
          <IconConfirm aria-hidden />
          Save
        </Button>
      </div>
    </Modal>
  );
}
