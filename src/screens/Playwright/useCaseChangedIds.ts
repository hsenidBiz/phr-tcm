// Which of the listed cases Auto Test would mark "Case changed", and which
// could not be checked. Their text is read from Azure DevOps (./newCaseText)
// and compared by the hook Auto Test uses. Nothing waits for it, a read that
// fails takes no mark down, and Prepare itself refuses a changed case.

import { useQueries, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import type { NewSyncRow } from "../../bindings";
import { useFieldRefs } from "../../hooks/useFieldRefs";
import { loadFieldPrefs } from "../../lib/fieldPrefs";
import { useCaseChanges } from "../AutoRun/CaseChanged";
import { caseTextQuery, watchCaseText } from "./newCaseText";
import { NEW_CASES_KEY } from "./newSyncRules";

export function useCaseChangedIds(org: string, project: string, rows: NewSyncRow[]) {
  const qc = useQueryClient();
  useEffect(() => watchCaseText(qc), [qc]);
  const { prefs, fields } = useFieldRefs(org, project);
  // Until the preferences are known there is no telling whether the project
  // has a prerequisites field.
  const known = loadFieldPrefs(org, project) !== null;
  const ids = rows.filter((r) => r.has_script).map((r) => r.case_id);
  const reads = useQueries({
    queries: ids.map((id) => ({ ...caseTextQuery(org, id, prefs.moduleRef, prefs.preconditionsRef), enabled: known })),
  });
  const cases = reads.flatMap((q) => q.data ?? []);
  const { changes, compared, unread, more, failed } = useCaseChanges({
    org,
    project,
    scope: NEW_CASES_KEY,
    cases,
    casesUpdatedAt: Math.max(0, ...reads.map((q) => q.dataUpdatedAt)),
    preconditionsRef: prefs.preconditionsRef,
    ready: known && !reads.some((q) => q.isFetching),
  });

  // A mark stays until a comparison says otherwise.
  const [kept, setKept] = useState<ReadonlySet<number>>(() => new Set());
  const sent = new Set(cases.map((c) => c.id));
  const marked = ids.filter((id) => (sent.has(id) && compared(id) ? changes.has(id) : changes.has(id) || kept.has(id)));
  let changed = kept;
  if (marked.length !== kept.size || !marked.every((id) => kept.has(id))) {
    changed = new Set(marked);
    setKept(changed);
  }
  // Without the fields nothing is read at all.
  const blind = !known && fields.isError;
  // While there is more to compare, `unread` is what has not been reached yet.
  const left = more ? [] : unread;
  const unchecked: ReadonlySet<number> = new Set(
    ids.filter(
      (id, i) => !changed.has(id) && (blind || failed || reads[i].isError || reads[i].data === null || left.includes(id)),
    ),
  );
  return { changed, unchecked };
}
