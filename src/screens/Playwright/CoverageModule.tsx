// One foldable group of the Coverage view: a module (or the cases the record
// does not have), its counts, and when open its cases, `PAGE` of them until
// "Show all".

import { memo, useEffect, useId, useRef } from "react";
import type { CoverageCase } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconHideDetails, IconShowDetails } from "../../lib/actionIcons";
import { PAGE } from "../../lib/pwCoverage";
import CoverageCaseRow, { type Where } from "./CoverageCaseRow";

function CoverageModule({
  id,
  name,
  summary,
  cases,
  open,
  all,
  onToggle,
  onShowAll,
  unrecorded = false,
  org,
  project,
}: {
  /** What `onToggle` and `onShowAll` are told. */
  id: string;
  name: string;
  summary: string;
  cases: CoverageCase[];
  open: boolean;
  /** Every case, not only the first `PAGE`. */
  all: boolean;
  onToggle: (id: string, open: boolean) => void;
  onShowAll: (id: string) => void;
  unrecorded?: boolean;
} & Where) {
  const body = useId();
  const Fold = open ? IconHideDetails : IconShowDetails;
  // "Show all" goes with the button that had focus: on to the first new case.
  const rows = useRef<HTMLUListElement>(null);
  const moveOn = useRef(false);
  useEffect(() => {
    if (!all || !moveOn.current) return;
    moveOn.current = false;
    rows.current?.children[PAGE]?.querySelector("button")?.focus();
  }, [all]);
  return (
    <li className="overflow-hidden rounded-lg border border-border bg-surface">
      <button
        type="button"
        className="flex w-full flex-wrap items-center gap-x-3 gap-y-0.5 px-3 py-2 text-left hover:bg-surface-2 focus-visible:outline-2 focus-visible:outline-accent"
        aria-expanded={open}
        aria-controls={body}
        onClick={() => onToggle(id, !open)}
      >
        <Fold aria-hidden className="size-4 shrink-0 text-muted" />
        <span className="min-w-0 flex-1 break-words text-sm font-medium text-text">{name}</span>
        <span className="text-xs text-muted">{summary}</span>
      </button>
      <div id={body} hidden={!open}>
        {open && (
          <>
            {unrecorded && <p className="border-t border-border px-3 py-1.5 text-xs text-muted">Titles here are test titles.</p>}
            <ul ref={rows} className="divide-y divide-border border-t border-border" aria-label={name}>
              {(all ? cases : cases.slice(0, PAGE)).map((c) => (
                <CoverageCaseRow key={c.id} c={c} org={org} project={project} unrecorded={unrecorded} />
              ))}
            </ul>
            {!all && cases.length > PAGE && (
              <div className="border-t border-border p-2">
                <Button size="sm" variant="ghost" onClick={() => {
                  moveOn.current = true;
                  onShowAll(id);
                }}>
                  <IconShowDetails aria-hidden />
                  {`Show all ${cases.length}`}
                </Button>
              </div>
            )}
          </>
        )}
      </div>
    </li>
  );
}

export default memo(CoverageModule);
