// Export to Playwright: copies this PBI's passing Auto Test scripts into a
// local clone of the team's PHR-PLAYWRIGHT-AUTOMATION repo, as raw specs plus
// a section in the area's test-case file. TCM only writes files; running,
// refactoring and committing them is the person's (or Claude Code's) job in
// the clone, which the summary says in order; Finish in the repo gives the
// prompt that has Claude Code there run the repo's own last steps.
//
// The clone folder at the top; then a summary strip, the cases grouped by
// Module and, beside them, the mappings (./MappingsCard). Cancel and Export
// stay in a footer while the body scrolls. A case with no Auto Test script is
// not listed at all: there is nothing of it to export. The preview (what each
// case needs, and why one cannot go) is read again after a mapping is saved or
// the clone changes, so the reasons stay current.
//
// Each case says whether the repo already has it (pw_repo::presence): a new
// case is ticked, one in the repo is not and is skipped. Ticking one sends it
// as chosen to replace; the write refuses a case the repo has otherwise.

import { useCloseOnEnvironmentChange } from "../../hooks/useCloseOnEnvironmentChange";
import { useEffect, useId, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { commands, type ExportResult, type PreviewCase } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Checkbox } from "../../components/ui/checkbox";
import { Modal } from "../../components/ui/modal";
import { MODAL_LARGE } from "../AutoRun/modalWidths";
import { IconBrowse, IconCancel, IconConfirm, IconExport } from "../../lib/actionIcons";
import { useFieldRefs } from "../../hooks/useFieldRefs";
import { unwrapStr } from "../../lib/ipc";
import CaseFolder from "./CaseFolder";
import { caseFolders } from "./caseFolders";
import { AddUserCommand, byModule, CaseText, FolderHints } from "./caseRowParts";
import FinishInRepo from "./FinishInRepo";
import MappingsCard from "./MappingsCard";
import { Card, Hint, Stat, StatusBadge } from "./parts";
import { usePlacements } from "./usePlacements";

/** Lines a case's lines up with its title, past the tick box. */
const INDENT = "ml-[6.75rem]";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

const NEXT_STEPS = [
  "Capture navigation for any area listed above as missing.",
  "Paste the Finish in the repo prompt below into Claude Code in your clone: it runs the raw specs, the repo's test-refactorer, npm run lint:tests -- --require-specs and the live check.",
  "Review the changes and commit them.",
];

/** What the dialog says about cases the repo already has. */
export const SKIP_NOTE = "Cases already in the repo are skipped. Tick one to replace it.";

/** "New", or "In the repo" with where, and whether this app put it there. */
export function repoStatus(c: Pick<PreviewCase, "in_repo" | "repo_note" | "from_app"> & { excluded?: boolean }): string {
  if (c.excluded) return c.repo_note ?? "Excluded in the repo";
  if (!c.in_repo) return "New";
  const where = c.repo_note ? `: ${c.repo_note}` : "";
  return `In the repo${where}${c.from_app ? " (exported by this app)" : ""}`;
}

export default function PlaywrightExportDialog({
  org,
  project,
  pbiId,
  caseIds,
  modules,
  onClose,
}: {
  org: string;
  project: string;
  pbiId: number;
  caseIds: number[];
  /** Each case's Module: Auto Test picks the area of a script that names none by it. */
  modules: [number, string][];
  onClose: () => void;
}) {
  // What it holds is this environment's: it never outlives a switch.
  useCloseOnEnvironmentChange(onClose);
  const titleId = useId();
  const { prefs } = useFieldRefs(org, project);
  const [clone, setClone] = useState("");
  /** New exportable cases the person unticked; every other new one is ticked. */
  const [unticked, setUnticked] = useState<Set<number>>(new Set());
  /** Exportable cases the repo has that the person ticked to replace. */
  const [replacing, setReplacing] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [result, setResult] = useState<ExportResult | null>(null);
  /** A preview that failed after a successful write: secondary to the summary. */
  const [refreshError, setRefreshError] = useState("");
  const placements = usePlacements({ org, project, caseIds, modules, clone });
  const { preview, areas, users, refresh, invalid, invalidOwn, unsaved } = placements;
  const folders = caseFolders(placements);

  useEffect(() => {
    let live = true;
    void (async () => {
      try {
        const s = await commands.getAppSettings();
        if (live) setClone(s.playwright_clone ?? "");
        await refresh();
      } catch (e) {
        if (live) setError(message(e));
      }
    })();
    return () => {
      live = false;
    };
    // Mounted fresh on every open.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Runs `work`, showing a refusal under the buttons instead of closing. */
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

  const choose = () =>
    attempt(async () => {
      const picked = await open({ directory: true });
      if (typeof picked !== "string" || !picked) return;
      const s = await unwrapStr(commands.setPlaywrightClone(picked));
      setClone(s.playwright_clone ?? picked);
      await refresh();
    });

  const saveMappings = () =>
    attempt(async () => {
      if (await placements.writeMap()) await refresh();
    });

  const cases = preview?.cases ?? [];
  const isTicked = (c: PreviewCase) => (c.in_repo ? replacing.has(c.case_id) : !unticked.has(c.case_id));
  const ticked = cases.filter((c) => c.exportable && isTicked(c)).map((c) => c.case_id);
  const replace = cases.filter((c) => c.exportable && c.in_repo && replacing.has(c.case_id)).map((c) => c.case_id);
  const setTick = (c: PreviewCase, on: boolean) => {
    const flip = (cur: Set<number>, add: boolean) => {
      const next = new Set(cur);
      if (add) next.add(c.case_id);
      else next.delete(c.case_id);
      return next;
    };
    if (c.in_repo) setReplacing((cur) => flip(cur, on));
    else setUnticked((cur) => flip(cur, !on));
  };
  const canExport = Boolean(preview?.clone_ok) && ticked.length > 0 && !busy && !unsaved;

  const doExport = () =>
    attempt(async () => {
      setRefreshError("");
      const written = await unwrapStr(
        commands.pwExportWrite(
          org,
          project,
          ticked,
          modules,
          replace,
          prefs.moduleRef ?? null,
          prefs.preconditionsRef ?? null,
          // 0 is a test suite's cases: no PBI to record them under.
          pbiId || null,
        ),
      );
      setResult(written);
      // What was just written is in the repo now: skipped by default again.
      setReplacing(new Set());
      try {
        await refresh(false);
      } catch (e) {
        setRefreshError(`The export was written, but the list could not be refreshed: ${message(e)}`);
      }
    });


  // A case with no Auto Test script has nothing to export: it is not listed.
  const listed = cases.filter((c) => c.has_script);
  const noScript = cases.length - listed.length;
  const inRepoCount = listed.filter((c) => c.in_repo && !c.excluded).length;
  const excludedCount = listed.filter((c) => c.excluded).length;
  const blockedCount = listed.filter((c) => !c.exportable && !c.excluded).length;
  const groups = byModule(listed, modules);

  const caseRow = (c: PreviewCase) => {
    const folderLine = <CaseFolder c={c} placements={placements} folders={folders} busy={busy} indent={INDENT} />;
    const head = (
      <>
        <CaseText c={c} />
        <span className="shrink-0 pt-0.5">
          {c.excluded ? (
            <StatusBadge tone="muted" title={repoStatus(c)}>
              Excluded
            </StatusBadge>
          ) : !c.exportable && c.needs_folder ? (
            <StatusBadge tone="warning" title={c.reason ?? undefined}>
              Needs a folder
            </StatusBadge>
          ) : !c.exportable ? (
            <StatusBadge tone="danger" title={c.reason ?? undefined}>
              Cannot export
            </StatusBadge>
          ) : c.in_repo ? (
            <StatusBadge tone="warning" title={repoStatus(c)}>
              In the repo
            </StatusBadge>
          ) : (
            <StatusBadge tone="success">New</StatusBadge>
          )}
        </span>
      </>
    );
    if (c.exportable) {
      return (
        <div key={c.case_id} className="space-y-1 px-3 py-2 hover:bg-surface-2/60">
          <label className="flex cursor-pointer items-start gap-3">
            <span className="pt-0.5">
              <Checkbox checked={isTicked(c)} ariaLabel={`#${c.case_id} ${c.title}`} onCheckedChange={(on) => setTick(c, on)} />
            </span>
            {head}
          </label>
          {folderLine}
        </div>
      );
    }
    return (
      <div key={c.case_id} className="space-y-1.5 px-3 py-2">
        <div className="flex items-start gap-3">
          <span className="pt-0.5">
            {/* The team left it out of the repo on purpose: never exported. */}
            {c.excluded ? (
              <Checkbox checked={false} disabled ariaLabel={`#${c.case_id} ${c.title}`} onCheckedChange={() => {}} />
            ) : (
              <span className="block size-4" aria-hidden />
            )}
          </span>
          {head}
        </div>
        {folderLine}
        <AddUserCommand c={c} indent={INDENT} />
      </div>
    );
  };

  return (
    <Modal onClose={() => !busy && onClose()} labelledBy={titleId} className={`${MODAL_LARGE} flex flex-col overflow-hidden`}>
      <div className="space-y-3 border-b border-border px-5 pt-4 pb-3">
        <div>
          <h2 id={titleId} className="text-base font-semibold text-text">Export to Playwright</h2>
          <Hint>
            Copies the passing scripts of {pbiId ? `PBI ${pbiId}` : "this suite"} into your clone of the Playwright repo. Nothing is run,
            committed or pushed.
          </Hint>
        </div>
        <div className="flex items-center gap-2">
          <div className="flex min-w-0 flex-1 items-center gap-2 rounded-md border border-border bg-bg px-2.5 py-1.5">
            <IconBrowse aria-hidden className="size-4 shrink-0 text-muted" />
            <span className="min-w-0 flex-1 truncate font-mono text-xs text-text" title={clone || undefined}>
              {clone || "No folder chosen yet."}
            </span>
          </div>
          <Button size="sm" variant="outline" disabled={busy} onClick={() => void choose()}>
            <IconBrowse aria-hidden />
            Choose
          </Button>
        </div>
        {preview && !preview.clone_ok && preview.clone_problem && <p className="text-xs text-danger">{preview.clone_problem}</p>}
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
        {error && <p className="whitespace-pre-wrap rounded-md border border-danger/40 bg-danger/10 p-2 text-xs text-danger">{error}</p>}

        {result && (
          <section className="space-y-2 rounded-lg border border-success/40 bg-success/5 p-3" aria-label="Export summary">
            <h3 className="text-sm font-semibold text-success">Exported</h3>
            <ul className="space-y-0.5 font-mono text-xs text-text">
              {result.files.map((f) => (
                <li key={f}>{f}</li>
              ))}
            </ul>
            <ul className="space-y-0.5 text-xs text-muted">
              {result.cases.map(([id, file]) => {
                const user = result.user_keys.find(([u]) => u === id)?.[1];
                return <li key={id}>{user ? `#${id} → ${file} - run as ${user}` : `#${id} → ${file}`}</li>;
              })}
            </ul>
            {result.missing_navigation.length > 0 && (
              <div className="space-y-0.5 text-xs text-warning">
                <p>The clone's navigation.json has no entry for:</p>
                <ul>
                  {result.missing_navigation.map((m) => (
                    <li key={m}>{m}</li>
                  ))}
                </ul>
              </div>
            )}
            <p className="text-xs font-medium text-text">Next:</p>
            <ol className="list-decimal space-y-0.5 pl-5 text-xs text-muted">
              {NEXT_STEPS.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ol>
            <Hint>
              Exporting a case again rewrites its section from Azure DevOps; the repo's Added by engineer, Also and Assertion floor blocks and every other section and file stay as they are.
            </Hint>
            {result.record_error && <p className="text-xs text-warning">{result.record_error}</p>}
            {refreshError && <p className="text-xs text-faint">{refreshError}</p>}
            <FinishInRepo clone={clone} org={org} project={project} result={result} />
          </section>
        )}

        {preview && areas && users && (
          <>
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-4" aria-label="Summary">
              <Stat value={ticked.length} label="to export" />
              <Stat value={inRepoCount} label="already in the repo" />
              <Stat value={excludedCount} label="excluded in the repo" />
              <Stat value={blockedCount} label="cannot export yet" />
            </div>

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
                  <Hint>{SKIP_NOTE}</Hint>
                  <FolderHints cases={listed} placements={placements} folders={folders} busy={busy} />
                  {noScript > 0 && (
                    <Hint className="text-faint">{`${noScript} ${noScript === 1 ? "case without a script is" : "cases without a script are"} not shown.`}</Hint>
                  )}
                </div>
                {listed.length === 0 && <Hint className="px-3 py-4">None of these cases has an Auto Test script yet.</Hint>}
                {groups.map(([name, rows]) => (
                  <div key={name} role="group" aria-label={name}>
                    <div className="border-b border-border bg-surface-2 px-3 py-1 text-xs font-medium text-muted">
                      {name} <span className="text-faint">{rows.length}</span>
                    </div>
                    <div className="divide-y divide-border">{rows.map(caseRow)}</div>
                  </div>
                ))}
              </Card>

              <MappingsCard
                clone={clone}
                placements={placements}
                folders={folders}
                busy={busy}
                actions={
                  <>
                    {unsaved && <span className="text-xs text-warning">Save the mappings first</span>}
                    <Button size="sm" variant="outline" disabled={busy || invalid.size > 0 || invalidOwn.size > 0} onClick={() => void saveMappings()}>
                      <IconConfirm aria-hidden />
                      Save mappings
                    </Button>
                  </>
                }
              />
            </div>
          </>
        )}
      </div>

      <div className="flex items-center justify-end gap-2 border-t border-border bg-surface px-5 py-3">
        {preview && !result && unsaved ? (
          <Hint className="mr-auto text-warning">Save the mappings to export.</Hint>
        ) : (
          preview && !result && ticked.length === 0 && listed.length > 0 && <Hint className="mr-auto">Tick at least one case to export.</Hint>
        )}
        <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          <IconCancel aria-hidden />
          {result ? "Close" : "Cancel"}
        </Button>
        <Button size="sm" disabled={!canExport} onClick={() => void doExport()}>
          <IconExport aria-hidden />
          {`Export (${ticked.length})`}
        </Button>
      </div>
    </Modal>
  );
}