// Where each case stands in the new repo, which of them Auto Test marks Case
// changed, and which are ticked. The Sync section reads every case; the
// Export dialog names its PBI's.

import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";
import { commands, type NewSyncRow } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { inAll, NEW_SYNC_KEY, tickable } from "./newSyncRules";
import { EXPORT_REFUSAL } from "./syncParts";
import { useCaseChangedIds } from "./useCaseChangedIds";
import { useReadAgainOnScripts } from "./useReadAgainOnScripts";

const NO_ROWS: NewSyncRow[] = [];

export function useNewSync({
  clone,
  org,
  project,
  caseIds,
  tickedByDefault,
}: {
  /** Empty while there is none: nothing is read. */
  clone: string;
  org: string;
  project: string;
  /** Null for every case with a script or a hand-over. */
  caseIds: number[] | null;
  /** Whether a row "all" would tick starts ticked. */
  tickedByDefault: boolean;
}) {
  useReadAgainOnScripts(NEW_SYNC_KEY);
  const states = useQuery({
    queryKey: [NEW_SYNC_KEY, clone, org, project, caseIds],
    queryFn: () => unwrapStr(commands.pwNewSyncStates(clone, org, project, caseIds)),
    enabled: Boolean(clone && org && project),
    // Kept until something says it changed, as the old Sync is. The dialog
    // is opened afresh: the repo may have moved on since it last was.
    staleTime: Infinity,
    refetchOnMount: caseIds ? "always" : true,
    retry: false,
  });
  const rows = states.data ?? NO_ROWS;
  const { changed, unchecked } = useCaseChangedIds(org, project, rows);

  /** Only the rows a person has ticked or unticked. */
  const [chosen, setChosen] = useState<ReadonlyMap<number, boolean>>(new Map());
  const isTicked = (r: NewSyncRow) =>
    tickable(r, changed) && (chosen.get(r.case_id) ?? (tickedByDefault && inAll(r, changed)));
  // A tick on a row that is gone, or can no longer be ticked, is dropped. An
  // untick stays: a row may stop being tickable only for a moment.
  useEffect(() => {
    if (!states.data) return;
    const can = new Set(states.data.filter((r) => tickable(r, changed)).map((r) => r.case_id));
    const stays = ([id, on]: [number, boolean]) => !on || can.has(id);
    setChosen((cur) => ([...cur].every(stays) ? cur : new Map([...cur].filter(stays))));
  }, [states.data, changed]);

  const tick = useCallback((ids: number[], on: boolean) => {
    setChosen((cur) => new Map([...cur, ...ids.map((id): [number, boolean] => [id, on])]));
  }, []);
  const clearTicks = useCallback(() => setChosen(new Map()), []);

  const refusal = states.isError && states.error.message.startsWith(EXPORT_REFUSAL) ? states.error.message : "";
  return {
    states,
    rows,
    changed,
    unchecked,
    refusal,
    isTicked,
    picked: rows.filter(isTicked).map((r) => r.case_id),
    tick,
    clearTicks,
  };
}
