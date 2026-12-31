// Which of the listed cases Auto Test would mark "Case changed": their text
// is read from Azure DevOps and compared by the hook Auto Test uses. Nothing
// waits for it, and a read that fails marks nothing; Prepare itself refuses a
// changed case.

import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import type { NewSyncRow } from "../../bindings";
import { useFieldRefs } from "../../hooks/useFieldRefs";
import { loadFieldPrefs } from "../../lib/fieldPrefs";
import { useCaseChanges } from "../AutoRun/CaseChanged";
import { readCases } from "./caseModules";
import { NEW_CASES_KEY } from "./newSyncRules";

export function useCaseChangedIds(org: string, project: string, rows: NewSyncRow[]): ReadonlySet<number> {
  const { prefs } = useFieldRefs(org, project);
  // Until the preferences are known there is no telling whether the project
  // has a prerequisites field.
  const known = loadFieldPrefs(org, project) !== null;
  const ids = rows.filter((r) => r.has_script).map((r) => r.case_id);
  const cases = useQuery({
    queryKey: [NEW_CASES_KEY, org, ids, prefs.moduleRef, prefs.preconditionsRef],
    queryFn: async ({ signal }) =>
      (await readCases(org, ids, prefs.moduleRef, prefs.preconditionsRef, () => !signal.aborted)).cases,
    enabled: known && ids.length > 0,
    retry: false,
  });
  const { changes } = useCaseChanges({
    org,
    project,
    scope: NEW_CASES_KEY,
    cases: cases.data ?? [],
    casesUpdatedAt: cases.dataUpdatedAt,
    preconditionsRef: prefs.preconditionsRef,
    ready: known && !cases.isFetching && !cases.isError,
  });
  return useMemo(() => new Set(changes.keys()), [changes]);
}
