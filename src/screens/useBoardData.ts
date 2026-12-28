// What the board shows. An Area board holds only its newest items when the
// Area has more, so a chosen person's items are then read by name, and the
// people offered come from the whole Area.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { commands } from "../bindings";
import { CACHE, cacheKeys, persistentQuery } from "../lib/cache";
import { unwrap } from "../lib/ipc";

export const UNASSIGNED = "Unassigned";

export function useBoardData({
  org,
  project,
  allProjects,
  scope,
  pbiMode,
  pbiId,
  sprintFilter,
  assigneeFilter,
}: {
  org: string;
  project: string;
  allProjects: boolean;
  /** "" = my work, else an area path. */
  scope: string;
  pbiMode: boolean;
  pbiId: number | null;
  sprintFilter: boolean;
  /** The names ticked in the assignee filter. */
  assigneeFilter: string[];
}) {
  const qc = useQueryClient();
  const pbiPart = pbiMode ? (pbiId ?? "none") : "";
  // The board across projects is the organization's one board, so its key
  // names no project; the per-project key is as it always was.
  const boardKey = allProjects
    ? ["board-all", org, scope, pbiPart, sprintFilter]
    : ["board", org, project, scope, pbiPart, sprintFilter];
  const area = pbiMode ? null : scope || null;
  const pbi = pbiMode ? pbiId : null;

  const fetchBoard = (assignees: string[]) =>
    allProjects
      ? unwrap(commands.fetchBoardAll(org, area, pbi, sprintFilter, assignees))
      : unwrap(commands.fetchBoard(org, project, area, pbi, sprintFilter, assignees));
  const enabled =
    (allProjects ? Boolean(org) : Boolean(org && project)) && (!pbiMode || pbiId !== null);
  const options = {
    retry: false,
    // Cached-first: a tab flip inside a minute renders instantly from
    // cache; after that the cached list still paints while a background
    // refetch updates it. Refresh buttons and mutation invalidations
    // bypass this and always hit the network.
    staleTime: 60_000,
  };

  const board = useQuery({ queryKey: boardKey, queryFn: () => fetchBoard([]), enabled, ...options });
  const partial = Boolean(
    area && board.data && board.data.total > board.data.items.length,
  );

  const peopleProject = allProjects ? null : project;
  const peopleKey = ["board-assignees", org, peopleProject, scope, sprintFilter];
  const people = useQuery({
    queryKey: peopleKey,
    ...persistentQuery({
      key: cacheKeys.boardAssignees(org, peopleProject, scope, sprintFilter),
      fetcher: () => unwrap(commands.boardAssignees(org, peopleProject, scope, sprintFilter)),
      ...CACHE.areas,
    }),
    enabled: partial,
    retry: false,
  });

  // Every name offered, with the unique names it stands for: two people with
  // one display name are one option that asks for both.
  const uniqueByName = useMemo(() => {
    const m = new Map<string, string[]>();
    if (!partial) return m;
    for (const p of people.data ?? []) {
      const name = p.display_name || UNASSIGNED;
      m.set(name, [...(m.get(name) ?? []), p.unique_name]);
    }
    return m;
  }, [partial, people.data]);

  // Loaded cards first-hand, plus (partial board) everyone in the area.
  const assignees = useMemo(() => {
    const names = new Set((board.data?.items ?? []).map((i) => i.assigned_to || UNASSIGNED));
    for (const name of uniqueByName.keys()) names.add(name);
    return [...names].sort((a, b) =>
      a === UNASSIGNED ? 1 : b === UNASSIGNED ? -1 : a.localeCompare(b),
    );
  }, [board.data, uniqueByName]);

  // A name the list does not have (not arrived, or it failed) is asked for
  // as it reads, which Azure DevOps also accepts.
  const wanted = assigneeFilter
    .flatMap((name) => uniqueByName.get(name) ?? [name === UNASSIGNED ? "" : name])
    .sort();
  const byPerson = partial && wanted.length > 0;
  const personKey = [...boardKey, [...assigneeFilter].sort(), wanted];
  // Everything of the key but the unique names: the scope, the sprint and the
  // ticked names.
  const asked = (key: readonly unknown[]) => JSON.stringify(key.slice(0, -1));
  const person = useQuery({
    queryKey: personKey,
    queryFn: () => fetchBoard(wanted),
    enabled: byPerson,
    ...options,
    // The people list arriving only spells the same ticked names as unique
    // names: the cards stay while they are read again. Any other change of
    // key starts from nothing.
    placeholderData: (previous, previousQuery) =>
      previousQuery && asked(previousQuery.queryKey) === asked(personKey) ? previous : undefined,
  });

  /** The person's Refresh: every board of the scope, and the people list.
   * A save refreshes the boards only. */
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: boardKey });
    if (partial) void qc.invalidateQueries({ queryKey: peopleKey });
  };

  return {
    /** Prefix of every board query of this scope: invalidating it refreshes all. */
    boardKey,
    /** The whole board of the scope, newest items only when it is partial. */
    board,
    /** The query the board draws from. */
    shown: byPerson ? person : board,
    /** Which list is shown: changes when the board draws a different one. */
    shownId: JSON.stringify(byPerson ? personKey : boardKey),
    byPerson,
    partial,
    assignees,
    peopleFailed: partial && people.isError && !people.data,
    /** The first read of the people list is still running. */
    peopleListing: partial && people.isLoading,
    peopleFetching: partial && people.isFetching,
    /** Ticked names the people list offers. */
    listed: assigneeFilter.filter((name) => uniqueByName.has(name)),
    /** An area board whose whole-scope query hit its limit. */
    areaCapped: Boolean(area && board.data?.total_capped),
    refresh,
  };
}
