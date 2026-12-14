import { useCallback, useMemo, useState } from "react";
import { ViewRow } from "../ViewCases/ViewRow";
import MindMapView, { type Folds } from "./MindMapView";
import { readDesign, toCaseRow, type DesignCase } from "./model";
import { useClearedStamp } from "./clearedCopy";
import { useDesignCases, useWorkspaceFile } from "./queries";

const MAP = "test-design/test-cases.svg";
const CASES = "test-design/test-cases.json";

const noop = () => {};

/** The design stage: the mind map and the designed cases, read only. */
export default function DesignPanel({
  org,
  feature,
  files,
  pbiId = null,
  moduleSaved = true,
  folds,
}: {
  org: string;
  feature: string;
  files: string[];
  /** The PBI picked in the bar, if any: the tags carry its RTM tag. */
  pbiId?: number | null;
  /** A Module is saved with the workspace: the upload tags every case with it (or the design's own). */
  moduleSaved?: boolean;
  /** The mind map's folded nodes, kept by the workspace so a tab switch keeps them. */
  folds?: Folds;
}) {
  const cleared = useClearedStamp();
  const hasMap = files.includes(MAP);
  const hasCases = files.includes(CASES);
  const map = useWorkspaceFile(org, feature, hasMap ? MAP : null);
  const json = useWorkspaceFile(org, feature, hasCases ? CASES : null);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = useCallback((id: string) =>
    setOpen((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    }), []);

  const uploads = useDesignCases(org, feature, pbiId, hasCases);
  const uploadById = useMemo(() => new Map((uploads.data ?? []).map((u) => [u.id, u])), [uploads.data]);

  const uploadsPending = uploads.isPending;
  const design = useMemo(() => (json.data !== undefined ? readDesign(json.data) : null), [json.data]);

  // Memoised: a fold in the mind map re-renders this panel, not its case rows.
  const groupsEl = useMemo(() => {
    if (!design?.ok) return null;
    const groups: { topic: string; cases: DesignCase[] }[] = [];
    for (const c of design.cases) {
      const g = groups.find((x) => x.topic === c.topic);
      if (g) g.cases.push(c);
      else groups.push({ topic: c.topic, cases: [c] });
    }
    return (
      <>
            {(uploadsPending ? [] : groups).map((g) => (
              <div key={g.topic} className="space-y-2">
                <h3 className="text-sm font-medium text-text">{g.topic}</h3>
                <ul className="space-y-2">
                  {g.cases.map((dc, i) => {
                    const row = toCaseRow(dc, design.commonPreconditions, uploadById.get(dc.id));
                    return (
                      <ViewRow
                        key={`${dc.id}-${i}`}
                        c={row.full}
                        idLabel={row.idLabel}
                        meta={row.meta}
                        selected={false}
                        open={open.has(dc.id)}
                        note=""
                        onCardClick={noop}
                        onToggleOpen={() => toggle(dc.id)}
                      />
                    );
                  })}
                </ul>
              </div>
            ))}
      </>
    );
  }, [design, uploadById, uploadsPending, open, toggle]);

  if (!hasMap && !hasCases) {
    return <p className="text-sm text-muted">No test design yet. It can start once the test analysis is published.</p>;
  }

  return (
    <div className="space-y-5">
      {hasMap && (
        <section aria-label="Mind map" className="space-y-2">
          {map.isError ? (
            <p className="text-sm text-danger">{map.error.message}</p>
          ) : (
            <MindMapView org={org} feature={feature} fileSvg={map.data} folds={folds} />
          )}
        </section>
      )}
      {hasCases && (
        <section aria-label="Designed test cases" className="space-y-3">
          {json.isError ? (
            <p className="text-sm text-danger">{json.error.message}</p>
          ) : design === null ? null : !design.ok ? (
            <p className="text-sm text-danger">{design.error}</p>
          ) : (
            <>
              <p className="text-sm text-muted">
                {`${design.cases.length} test case${design.cases.length === 1 ? "" : "s"}, ${design.cases.filter((c) => c.ado !== null).length} with an Azure DevOps ID.`}
              </p>
              {!moduleSaved && cleared === null && design.module === "" && design.cases.length > 0 && (
                <p className="text-sm text-muted">The Module tag is added once a Module is saved. The first upload asks for it.</p>
              )}
              {uploads.isError && <p className="text-sm text-danger">{uploads.error.message}</p>}
              {groupsEl}
            </>
          )}
        </section>
      )}
    </div>
  );
}
