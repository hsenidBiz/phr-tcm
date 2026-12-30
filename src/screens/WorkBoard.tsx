import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, ChevronDown, ChevronRight, GitPullRequest } from "lucide-react";
import { memo, useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { toast } from "../lib/toast";
import { commands, type BoardData, type BoardItem, type PbiHit, type PrLink } from "../bindings";
import PbiPicker from "../components/PbiPicker";
import ProjectChip from "../components/ProjectChip";
import { PrPreview } from "../components/previews";
import { HoverCard } from "../components/ui/hovercard";
import WorkItemDrawer from "../components/WorkItemDrawer";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import Combobox from "../components/ui/combobox";
import { SearchInput } from "../components/ui/search-input";
import { FilterChips, FilterMenu, type FilterGroup, type FilterValue } from "../components/ui/filter-menu";
import { Skeleton } from "../components/ui/skeleton";
import { ListToolbar, ToolbarSwitch } from "../components/ui/list-toolbar";
import { PageHeader } from "../components/ui/page-header";
import { cn } from "../lib/cn";
import { requiredFieldsFromError } from "../lib/adoFieldErrors";
import { unwrap } from "../lib/ipc";
import { priorityText, matchesQuery, searchPlaceholder } from "../lib/search";
import { CACHE, cacheKeys, persistentQuery } from "../lib/cache";
import { boardNotice } from "./boardNotice";
import { UNASSIGNED, useBoardData } from "./useBoardData";
import { useColumnPages } from "./useColumnPages";
import { IconCollapseAll, IconExpandAll, IconHideColumn, IconShowColumn } from "../lib/actionIcons";
import { Collapse, useRegroupMotion, useSettled } from "../components/ui/collapse";
import {
  NO_PARENT,
  cardCount,
  groupIntoLanes,
  laneHasOpenWork,
  laneIdOf,
  laneLabel,
  laneToggleName,
  loadCollapsedLanes,
  loadOpenLanesOnly,
  loadSwimlanes,
  saveCollapsedLanes,
  saveOpenLanesOnly,
  saveSwimlanes,
  seedCombinedLanes,
} from "../lib/boardLanes";
import { loadPinnedAreas, savePinnedAreas, seedCombinedPins, togglePin } from "../lib/boardPins";
import { noProjectSentence, scopeSegment, spansProjects } from "../lib/projectScope";
import { sidebarCollapsedSnapshot, stickyLeftPx, subscribeSidebar } from "../lib/sidebarState";

const COLUMNS = ["To Do", "In Progress", "Done"] as const;

/** The states of a card's type. The organization-wide board files them by
 * project, because two projects can run different processes; the
 * per-project board has the one list by type. The new maps are read with
 * `?.` because the mocks of older tests omit them. */
const statesFor = (d: BoardData, i: Pick<BoardItem, "project" | "work_item_type">) =>
  d.states_by_project?.[i.project]?.[i.work_item_type] ?? d.states_by_type?.[i.work_item_type] ?? [];

/** A lane header's rule: one fixed colour per column, never taken from the
 * cards. A name outside the three falls back to the strong border. */
const LANE_RULE: Record<string, string> = {
  "To Do": "border-faint",
  "In Progress": "border-info",
  Done: "border-success",
};
const laneRule = (col: string) => LANE_RULE[col] ?? "border-border-strong";

const typeColor: Record<string, string> = {
  Bug: "#e15b64",
  Task: "#d99e2b",
  "Product Backlog Item": "#2aa5e0",
  "User Story": "#2aa5e0",
  Feature: "#9a74d8",
  Epic: "#e0873c",
};

/** Cards untouched for this long get the amber "stale" edge. */
const STALE_DAYS = 7;

function staleDays(changed: string): number {
  const t = Date.parse(changed);
  if (Number.isNaN(t)) return 0;
  return Math.floor((Date.now() - t) / 86_400_000);
}

/** One board card. Memo: its handlers are the board's state setters,
 * called with the card's own item, so a drag or a hover elsewhere on the
 * board draws no card again. */
const Card = memo(function Card({
  item,
  prLinks = [],
  showProject = false,
  onDragStart,
  onOpen,
}: {
  item: BoardItem;
  prLinks?: PrLink[];
  /** Name the card's project: only where the board spans more than one. */
  showProject?: boolean;
  onDragStart: (item: BoardItem) => void;
  onOpen: (item: BoardItem) => void;
}) {
  const stale = staleDays(item.changed_date);
  const isStale = stale >= STALE_DAYS && item.column !== "Done";
  // While the id is pressed the card is no drag source, so the press can
  // select the id's text for copying; it is one again when the press ends,
  // wherever that is.
  const [pressingId, setPressingId] = useState(false);
  const pressId = useCallback(() => {
    setPressingId(true);
    window.addEventListener("pointerup", () => setPressingId(false), { once: true });
  }, []);
  return (
    <div
      draggable={!pressingId}
      onDragStart={() => onDragStart(item)}
      title={isStale ? `No changes in ${stale} days` : undefined}
      className={cn(
        "cv-row relative cursor-pointer space-y-1 rounded-md border border-border bg-surface p-2 text-sm hover:border-accent",
        isStale && "border-l-2 border-l-warning",
      )}
      style={{ "--cv-size": "84px" } as CSSProperties}
    >
      <div className="flex items-center gap-2">
        <Badge color={typeColor[item.work_item_type] ?? "#9ca3af"}>
          {item.work_item_type}
        </Badge>
        {showProject && <ProjectChip project={item.project} />}
        {/* Selectable, and a click on it does not open the drawer: the
            first click of a double-click would. */}
        <span
          className="id-mono relative z-10 cursor-text select-text text-xs text-faint"
          onPointerDown={pressId}
        >
          #{item.id}
        </span>
        {item.assigned_to && (
          <span className="ml-auto truncate text-[10px] text-faint">{item.assigned_to}</span>
        )}
      </div>
      {/* The title is the card's button: its overlay (after:inset-0) covers
          the whole card, so a click anywhere on the card opens it, and the
          id and the PR chips sit above the overlay (z-10) to stay their own. */}
      <button
        type="button"
        className="block w-full cursor-pointer text-left text-text after:absolute after:inset-0 after:content-['']"
        onClick={() => onOpen(item)}
      >
        {item.title}
      </button>
      {/* Wraps, so a long tag or the PR chips take a line of their own
          instead of running past the card's right edge on a narrow column. */}
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted">
        <span
          className="inline-block h-2 w-2 shrink-0 rounded-full"
          style={{ backgroundColor: item.state_color ? `#${item.state_color}` : "#9ca3af" }}
        />
        {item.state}
        {item.tags && <span className="min-w-0 break-words text-faint">{item.tags}</span>}
        {/* PR chips: the item's linked pull requests, labelled by REPO so
            "database ●" and "web ✓" read apart when one item carries PRs
            in several repos; active outranks completed. Click opens the PR
            without opening the card. */}
        {prLinks.length > 0 && (
          <span className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1">
            {prLinks.map((l) => (
              <HoverCard
                key={l.pr_id}
                content={
                  <PrPreview number={l.pr_id} title={l.title} repo={l.repo} status={l.status} reviewers={l.reviewers} />
                }
              >
                <button
                  className={cn(
                    "relative z-10 flex min-w-0 max-w-32 items-center gap-1 rounded-full px-1.5 py-0.5 text-[10px] font-medium",
                    l.status === "active"
                      ? "bg-accent-soft text-accent"
                      : "bg-surface-2 text-muted",
                  )}
                  aria-label={`${l.status === "active" ? "Active" : "Completed"} PR !${l.pr_id} in ${l.repo}: ${l.title}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    openUrl(l.web_url).catch(() => toast.error("Could not open the browser."));
                  }}
                >
                  <GitPullRequest size={10} className="shrink-0" />
                  <span className="label-trim truncate">{l.repo}</span>
                  {/* The status mark is geometry, not a glyph. As text, "●"
                      carries its ink about 1.5px below the repo name's at
                      this size and "✓" about half that - they sit low next
                      to the label however the line is aligned, because the
                      offset is inside the glyph, not the box. A shaped span
                      and an SVG both centre exactly on the flex line. */}
                  {l.status === "active" ? (
                    <span aria-hidden className="h-1.5 w-1.5 shrink-0 rounded-full bg-current" />
                  ) : (
                    <Check size={11} aria-hidden className="shrink-0" />
                  )}
                </button>
              </HoverCard>
            ))}
          </span>
        )}
      </div>
    </div>
  );
});

export default function WorkBoard({
  org,
  project,
  allProjects,
  homeProject,
  focusItem = null,
  focusProject = null,
  onFocusHandled,
}: {
  org: string;
  /** The picked project. Used while the projects show apart; the board
   * across projects reads every one and ignores it (but for PR chips, until
   * they follow). */
  project: string;
  /** The projects show together: one board for the whole organization. */
  allProjects: boolean;
  /** Where a lane parent or a handed-over item with no project of its own
   * opens, and whose pins and collapsed lanes the combined board starts from. */
  homeProject: string;
  /** One work item to open as soon as the board is up - a notification's
   * handoff. Reported back through onFocusHandled so it fires once. */
  focusItem?: number | null;
  /** The project that handoff came from: where the item opens when the
   * board does not hold it. */
  focusProject?: string | null;
  onFocusHandled?: () => void;
}) {
  const qc = useQueryClient();
  const [dragging, setDragging] = useState<BoardItem | null>(null);
  const [scope, setScope] = useState(""); // "" = my work, else an area path
  // Third scope mode: everything parented under one PBI (plus the PBI
  // itself). pbiMode without a picked PBI shows the picker and waits.
  const [pbiMode, setPbiMode] = useState(false);
  const [pbiScope, setPbiScope] = useState<PbiHit | null>(null);
  const [filterText, setFilterText] = useState("");
  // Multi-select type filter (empty = all), persisted across sessions.
  const [typeFilter, setTypeFilter] = useState<string[]>(() => {
    try {
      const raw = JSON.parse(localStorage.getItem("tcm-v2-type-filter") ?? "[]");
      return Array.isArray(raw) ? raw.filter((t) => typeof t === "string") : [];
    } catch {
      return [];
    }
  });
  const changeTypeFilter = (v: string[]) => {
    setTypeFilter(v);
    try {
      localStorage.setItem("tcm-v2-type-filter", JSON.stringify(v));
    } catch {
      // session-only
    }
  };
  // Per-column visibility: any column can hide (collapsing to a slim rail
  // that restores it), but at least ONE must stay visible - Hide on the
  // last open column disables once two are hidden. Persisted; migrates the
  // old "Hide Done" checkbox's key.
  const [hiddenCols, setHiddenCols] = useState<Set<string>>(() => {
    try {
      const raw = localStorage.getItem("tcm-v2-hidden-cols");
      if (raw) {
        const arr = JSON.parse(raw);
        if (Array.isArray(arr)) return new Set(arr.filter((c) => typeof c === "string"));
      }
      if (localStorage.getItem("tcm-v2-hide-done") === "on") {
        localStorage.removeItem("tcm-v2-hide-done");
        localStorage.setItem("tcm-v2-hidden-cols", JSON.stringify(["Done"]));
        return new Set(["Done"]);
      }
    } catch {
      // session-only
    }
    return new Set();
  });
  // Two-phase hide/show so card text never visibly squishes mid-resize:
  // hiding fades the content out FIRST (column still full width), then the
  // empty column shrinks; showing widens the empty column first, then the
  // content fades in. `colAnim` holds the transient phase per column.
  const [colAnim, setColAnim] = useState<Record<string, "fadeOut" | "grow" | "fadeIn">>({});
  const animTimers = useRef<Record<string, number[]>>({});
  const setAnim = (col: string, phase: "fadeOut" | "grow" | "fadeIn" | null) =>
    setColAnim((prev) => {
      const next = { ...prev };
      if (phase) next[col] = phase;
      else delete next[col];
      return next;
    });
  const clearAnimTimers = (col: string) => {
    (animTimers.current[col] ?? []).forEach(clearTimeout);
    animTimers.current[col] = [];
  };
  const after = (col: string, ms: number, run: () => void) => {
    animTimers.current[col] = [...(animTimers.current[col] ?? []), window.setTimeout(run, ms)];
  };

  const FADE_MS = 150;
  const SLIDE_MS = 300;

  const toggleCol = (col: string) => {
    const hiding = !hiddenCols.has(col);
    if (hiding && hiddenCols.size >= COLUMNS.length - 1) return; // keep one visible
    clearAnimTimers(col);

    setHiddenCols((prev) => {
      const next = new Set(prev);
      if (hiding) next.add(col);
      else next.delete(col);
      try {
        localStorage.setItem("tcm-v2-hidden-cols", JSON.stringify([...next]));
      } catch {
        // session-only
      }
      return next;
    });

    if (hiding) {
      // Full width + invisible content, then the shrink runs against the rail.
      setAnim(col, "fadeOut");
      after(col, FADE_MS, () => setAnim(col, null));
    } else {
      // Widen with content invisible, then fade it in.
      setAnim(col, "grow");
      after(col, SLIDE_MS, () => setAnim(col, "fadeIn"));
      after(col, SLIDE_MS + FADE_MS, () => setAnim(col, null));
    }
  };
  // Server-side @CurrentIteration filter (default-team context), persisted.
  const [thisSprint, setThisSprint] = useState(
    () => localStorage.getItem("tcm-v2-this-sprint") === "on",
  );
  // The sprint filter belongs to AREA scope only: "My work" is already a
  // personal slice ("what is on my plate", sprint or not) and PBI scope is
  // a parent-child slice - filtering either by iteration mostly hides
  // items people are looking for. The checkbox hides there, and the query
  // ignores the persisted preference until an area is picked again.
  const sprintApplies = Boolean(scope) && !pbiMode;
  const sprintFilter = sprintApplies && thisSprint;
  // The work item whose drawer is open, and the project it lives in. The
  // project is fixed once, when the drawer opens, and kept until it closes:
  // the board can stop holding the item while its drawer is still up (it was
  // reassigned and saved, a teammate changed it), and everything the drawer
  // reads, saves or comments must keep going to the item's own project.
  const [open, setOpen] = useState<{ id: number; project: string } | null>(null);
  /** The project a card's item lives in: its own where the projects show
   * together, else the picked one. */
  const cardProject = useCallback(
    (item: BoardItem) => (allProjects ? item.project || homeProject : project),
    [allProjects, homeProject, project],
  );
  const openCardItem = useCallback(
    (item: BoardItem) => setOpen({ id: item.id, project: cardProject(item) }),
    [cardProject],
  );
  // Fields ADO said were blocking a move - the drawer rings them.
  const [highlightFields, setHighlightFields] = useState<string[]>([]);
  // Per-area, session-only (an assignee list rarely transfers between areas).
  const [assigneeFilter, setAssigneeFilter] = useState<string[]>([]);
  // Swimlanes by direct parent: a view option, off by default, remembered
  // on this machine. Collapsed lanes are remembered per org/project.
  const [swimlanes, setSwimlanes] = useState(loadSwimlanes);
  const changeSwimlanes = (on: boolean) => {
    setSwimlanes(on);
    saveSwimlanes(on);
  };
  // Together, lanes and pins live under the organization's `*` key, started
  // from the home project's the first time (copied, never moved).
  const segment = scopeSegment(project, allProjects);
  const seedCombined = () => {
    if (!allProjects) return;
    seedCombinedLanes(org, homeProject);
    seedCombinedPins(org, homeProject);
  };
  const [collapsedLanes, setCollapsedLanes] = useState<Set<number>>(() => {
    seedCombined();
    return loadCollapsedLanes(org, segment);
  });
  useEffect(() => {
    seedCombined();
    setCollapsedLanes(loadCollapsedLanes(org, segment));
  }, [org, segment, allProjects, homeProject]);
  const updateCollapsed = (next: Set<number>) => {
    setCollapsedLanes(next);
    saveCollapsedLanes(org, segment, next);
  };
  // Open lanes only: a lane whose every card is Done is hidden, for
  // whoever reads the board for what is still moving. Remembered here.
  const [openLanesOnly, setOpenLanesOnly] = useState(loadOpenLanesOnly);
  const changeOpenLanesOnly = (on: boolean) => {
    setOpenLanesOnly(on);
    saveOpenLanesOnly(on);
  };
  // Areas pinned to the top of the scope list, per org/project.
  const [pinnedAreas, setPinnedAreas] = useState<string[]>(() => loadPinnedAreas(org, segment));
  useEffect(() => {
    // The lanes effect above has seeded the combined key by now.
    setPinnedAreas(loadPinnedAreas(org, segment));
  }, [org, segment, allProjects, homeProject]);
  const togglePinnedArea = (area: string) => {
    const next = togglePin(pinnedAreas, area);
    setPinnedAreas(next);
    savePinnedAreas(org, segment, next);
  };
  const toggleLane = (id: number) => {
    const next = new Set(collapsedLanes);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    updateCollapsed(next);
  };

  // Areas (the classification tree) instead of the project's team list:
  // teams accumulate forever in ADO project settings, while areas are what
  // boards actually scope by - and what users recognize.
  const areas = useQuery({
    queryKey: ["areas", org, project],
    queryFn: () => unwrap(commands.classificationPaths(org, project, "areas")),
    enabled: Boolean(org && project) && !allProjects,
    staleTime: 60 * 60_000,
  });
  // Together: every project's areas (each path starts with its project's
  // name, which is the grouping), and how many projects they cover.
  // Up to a hundred projects are read to make it, so it is kept on disk and
  // an hour fresh: a later visit, or the next launch, reads none of them
  // again. A failure is reported once (no retries - each retry is the whole
  // fan-out again) and the screen says so.
  const areasAll = useQuery({
    queryKey: ["areas-all", org],
    ...persistentQuery({
      key: cacheKeys.areasAll(org),
      fetcher: () => unwrap(commands.classificationPathsAll(org)),
      ...CACHE.areas,
    }),
    enabled: Boolean(org) && allProjects,
    retry: false,
  });
  const areaPaths = allProjects ? (areasAll.data?.paths ?? []) : (areas.data ?? []);
  const areaCoverage = allProjects ? areasAll.data?.coverage : undefined;

  const {
    boardKey,
    board,
    shown,
    shownId,
    byPerson,
    partial,
    assignees,
    peopleFailed,
    peopleListing,
    peopleFetching,
    listed,
    areaCapped,
    refresh,
  } = useBoardData({
    org,
    project,
    allProjects,
    scope,
    pbiMode,
    pbiId: pbiScope?.id ?? null,
    sprintFilter,
    assigneeFilter,
  });
  // What the board draws: the scope's items, or the chosen person's own.
  const data = shown.data;
  const pages = useColumnPages(
    JSON.stringify([boardKey, assigneeFilter, typeFilter, filterText, openLanesOnly]),
  );
  // A drag belongs to the list it started on.
  useEffect(() => setDragging(null), [shownId]);

  // A notification handed us an item: open its drawer. It waits for the
  // board's own load because the drawer takes a card's states from it; an
  // item outside the loaded board still opens, and the drawer reads its
  // type's states itself. Handled once: the handoff is cleared by the caller.
  // Its project is fixed here, as for any drawer, because the caller clears
  // the handoff the moment it is handled: the board's card for it, else its
  // lane's, else the one the notification came from, else home.
  useEffect(() => {
    if (focusItem == null || !board.data) return;
    const card = board.data.items.find((i) => i.id === focusItem);
    setOpen({
      id: focusItem,
      project: !allProjects
        ? project
        : card
          ? cardProject(card)
          : (board.data.parent_projects?.[focusItem] ?? focusProject ?? homeProject),
    });
    onFocusHandled?.();
  }, [focusItem, focusProject, board.data, onFocusHandled, allProjects, project, homeProject, cardProject]);

  // Work-item -> PR chips, resolved PR-side (one list + one small call per
  // PR). Best-effort decoration: failures just mean no chips.
  // Persisted like points/run-history: the chips paint instantly from the
  // last visit's answer while a background refetch brings them current.
  // 5 min stale keeps the previous throttle - resolving is one list plus
  // a small call per PR, not something to redo on every mount.
  // Together: the organization's links, each naming the project its pull
  // request lives in, under their own keys.
  const prLinks = useQuery({
    queryKey: allProjects ? ["board-prs-all", org] : ["board-prs", org, project],
    ...persistentQuery({
      key: allProjects ? cacheKeys.boardPrsAll(org) : cacheKeys.boardPrs(org, project),
      fetcher: () =>
        allProjects
          ? unwrap(commands.boardPrLinksAll(org))
          : unwrap(commands.boardPrLinks(org, project)),
      // A week on disk like any structure, but PR links move within minutes.
      ...CACHE.structure,
      staleMs: 5 * 60_000,
    }),
    enabled: allProjects ? Boolean(org) : Boolean(org && project),
    retry: false,
  });
  const prByItem = useMemo(() => {
    const m = new Map<number, PrLink[]>();
    for (const l of prLinks.data ?? []) {
      const list = m.get(l.work_item_id) ?? [];
      list.push(l);
      m.set(l.work_item_id, list);
    }
    // Active PRs outrank completed ones on the card.
    for (const list of m.values()) {
      list.sort((a, b) => (a.status === b.status ? a.pr_id - b.pr_id : a.status === "active" ? -1 : 1));
    }
    return m;
  }, [prLinks.data]);

  const move = useMutation({
    mutationFn: async ({ item, column }: { item: BoardItem; column: string }) => {
      // A card moves in the project it lives in, never the one the screen
      // happens to stand for.
      const state = await unwrap(
        commands.moveBoardItem(
          org,
          allProjects ? item.project : project,
          item.id,
          item.work_item_type,
          column,
        ),
      );
      return { item, column, state };
    },
    onMutate: async ({ item, column }) => {
      await qc.cancelQueries({ queryKey: boardKey });
      const prev = qc.getQueriesData<BoardData>({ queryKey: boardKey });
      qc.setQueriesData<BoardData>({ queryKey: boardKey }, (d) =>
        d && { ...d, items: d.items.map((i) => (i.id === item.id ? { ...i, column } : i)) },
      );
      return { key: boardKey, prev };
    },
    onError: (e, { item, column }, ctx) => {
      for (const [key, data] of ctx?.prev ?? []) qc.setQueryData(key, data);
      // Re-sync with the server: the snapshot may itself be stale by now.
      qc.invalidateQueries({ queryKey: ctx?.key ?? boardKey });
      // ADO rule errors name the fields blocking the transition - say so,
      // open the item, and highlight them instead of a generic failure.
      const fields = requiredFieldsFromError(e.message);
      if (fields.length > 0) {
        toast.error(
          `#${item.id} can't move to ${column}: fill ${fields.join(", ")} first - opening the item.`,
        );
        setHighlightFields(fields);
        setOpen({ id: item.id, project: cardProject(item) });
      } else {
        toast.error(`Could not move #${item.id}: ${e.message}`);
      }
    },
    onSuccess: async ({ item, column, state }, _vars, ctx) => {
      const key = ctx?.key ?? boardKey;
      // A fetch still running began during the move and may answer from
      // before it: drop it and read again.
      const running = qc.isFetching({ queryKey: key }) > 0;
      if (running) await qc.cancelQueries({ queryKey: key });
      qc.setQueriesData<BoardData>({ queryKey: key }, (d) => {
        if (!d) return d;
        const color = statesFor(d, item).find((s) => s.name === state)?.color ?? "";
        return {
          ...d,
          items: d.items.map((i) =>
            i.id === item.id ? { ...i, column, state, state_color: color } : i,
          ),
        };
      });
      toast.success(`#${item.id} moved to ${state}`);
      if (running) void qc.invalidateQueries({ queryKey: key });
    },
  });


  const types = useMemo(
    () => [...new Set((data?.items ?? []).map((i) => i.work_item_type))].sort(),
    [data],
  );

  // What the Filters button and its chips offer. Assignee only where the
  // board is an area's: a chip for a pick that is not applied would mislead.
  const filterGroups: FilterGroup[] = [
    ...(scope && !pbiMode ? [{ id: "assignee", label: "Assignee", options: assignees }] : []),
    { id: "type", label: "Type", options: types },
  ];
  const filterValue: FilterValue = { type: typeFilter, ...(scope && !pbiMode ? { assignee: assigneeFilter } : {}) };
  const changeFilters = (next: FilterValue) => {
    if (next.assignee && next.assignee !== filterValue.assignee) setAssigneeFilter(next.assignee);
    if (next.type !== filterValue.type) changeTypeFilter(next.type);
  };
  const filtersButton = useRef<HTMLButtonElement>(null);

  // Cards and lanes name their project only where the board spans two or
  // more; one project's board stays as quiet as it was.
  const showProject = useMemo(
    () => allProjects && spansProjects(data?.items ?? []),
    [allProjects, data],
  );

  // The assignee filter is offered on area boards only (My work is already
  // one person; a PBI board is small). A person's own list is already only
  // theirs; a complete board is filtered here.
  const visible = (data?.items ?? []).filter((i) => {
    if (typeFilter.length > 0 && !typeFilter.includes(i.work_item_type)) return false;
    if (
      scope &&
      !pbiMode &&
      !byPerson &&
      assigneeFilter.length > 0 &&
      !assigneeFilter.includes(i.assigned_to || UNASSIGNED)
    )
      return false;
    if (
      filterText &&
      !matchesQuery(
        [
          i.id,
          i.title,
          i.tags,
          i.state,
          i.assigned_to,
          i.work_item_type,
          priorityText(i.priority),
          i.parent?.id,
          i.parent?.title,
          i.project,
        ],
        filterText,
      )
    )
      return false;
    return true;
  });

  // A removed item has no column and is never drawn; the board says how many.
  const drawn = visible.filter((i) => i.column !== null);
  const removed = visible.length - drawn.length;

  // Swimlanes: the filters above apply first, so a lane they emptied never
  // appears.
  const allLanes = swimlanes ? groupIntoLanes(drawn) : [];
  const lanes = openLanesOnly ? allLanes.filter(laneHasOpenWork) : allLanes;
  const doneLanes = allLanes.length - lanes.length;
  // A lane opened by its toggle unfolds; the lanes the board first loads
  // with, or that switching Swimlanes on brings in, arrive already open -
  // the switch plays one entrance for the whole set instead.
  const lanesSettled = useSettled(Boolean(data));
  const laneRegroup = useRegroupMotion(swimlanes);
  const collapseAllLanes = () =>
    updateCollapsed(new Set([...collapsedLanes, ...lanes.map((l) => l.id)]));
  const expandAllLanes = () => updateCollapsed(new Set());
  // The lanes on screen still open: while any is, the sticky button folds
  // them; once every one is folded it turns into Expand all.
  const openLaneCount = lanes.filter((l) => !collapsedLanes.has(l.id)).length;
  const sidebarCollapsed = useSyncExternalStore(subscribeSidebar, sidebarCollapsedSnapshot);
  // A drop lands only in the dragged card's own lane: a column changes a
  // card's state, and nothing on this board changes a parent.
  const canDrop = (laneId: number | null) =>
    dragging !== null && (laneId === null || laneIdOf(dragging) === laneId);

  /** One To Do / In Progress / Done grid holding `cards`: the whole board
   * with swimlanes off (`laneId` null), or one lane's cards. */
  const renderGrid = (cards: BoardItem[], laneId: number | null) => (
    // Hidden columns collapse to a slim rail (never to nothing) so the
    // control that restores them stays visible; the track animation
    // glides the open columns wider. Cards aren't rendered while
    // collapsed - a 0-width column's wrapped cards once made the board
    // scroll far past the visible items. Every lane shares the one set of
    // hidden columns.
    <div
      data-tour={laneId === null ? "board-columns" : undefined}
      className="grid gap-6 transition-[grid-template-columns] duration-300 ease-out"
      style={{
        // All-fr on purpose: Chromium can't interpolate fr<->px track
        // lists and leaves the transition STUCK at the start value.
        // A 0fr track still floors at its content's min size - the
        // rail's fixed w-9 - so hidden columns settle at 36px.
        // A hiding column keeps its full track while its content
        // fades ("fadeOut"); only then does the track collapse.
        gridTemplateColumns: COLUMNS.map((c) =>
          hiddenCols.has(c) && colAnim[c] !== "fadeOut" ? "0fr" : "1fr",
        ).join(" "),
      }}
    >
      {COLUMNS.map((col) => {
        const collapsed = hiddenCols.has(col) && colAnim[col] !== "fadeOut";
        const contentInvisible = colAnim[col] === "fadeOut" || colAnim[col] === "grow";
        const items = cards.filter((i) => i.column === col);
        if (collapsed) {
          return (
            <div
              key={col}
              data-testid={`col-${col}`}
              // Fixed w-9 (no min-w-0): this is the 0fr track's floor. A bare
              // strip with the lane's colour rule on its left; the whole strip
              // reopens the column, the eye button is the keyboard way in.
              className={cn(
                "rail-in flex w-9 cursor-pointer flex-col items-center gap-2 border-l-2 py-2",
                laneRule(col),
              )}
              onClick={() => toggleCol(col)}
            >
              <button
                aria-label={`Open ${col}`}
                title={`Open ${col}`}
                className="rounded p-1 text-muted transition-colors hover:text-accent focus-visible:outline-2"
                onClick={(e) => {
                  e.stopPropagation();
                  toggleCol(col);
                }}
              >
                <IconShowColumn aria-hidden className="h-3.5 w-3.5" />
              </button>
              <span
                className="whitespace-nowrap text-[10px] font-semibold text-muted"
                style={{ writingMode: "vertical-rl" }}
              >
                {col} <span className="text-faint">· {items.length}</span>
              </span>
            </div>
          );
        }
        return (
          <div
            key={col}
            data-testid={`col-${col}`}
            className="min-w-0 overflow-hidden"
            onDragOver={(e) => {
              if (canDrop(laneId)) e.preventDefault();
            }}
            onDrop={() => {
              if (dragging && canDrop(laneId) && dragging.column !== col) {
                move.mutate({ item: dragging, column: col });
              }
              setDragging(null);
            }}
          >
            {/* Fades as one unit: out before the column shrinks, in
                after it finishes widening - card text never visibly
                re-wraps while the width animates. */}
            <div
              className={cn(
                "space-y-2 transition-opacity duration-150",
                contentInvisible ? "opacity-0" : "opacity-100",
              )}
            >
            <h3
              data-testid={`col-rule-${col}`}
              className={cn("mb-2 flex items-center whitespace-nowrap border-b-2 px-1 pb-1 text-xs font-semibold text-muted", laneRule(col))}
            >
              {col} <span className="ml-1 text-faint">{items.length}</span>
              <button
                aria-label={`Hide ${col}`}
                title={
                  hiddenCols.size >= COLUMNS.length - 1
                    ? "At least one column must stay visible"
                    : `Hide ${col}`
                }
                disabled={hiddenCols.size >= COLUMNS.length - 1}
                className="ml-auto rounded p-1 text-muted transition-colors hover:text-accent focus-visible:outline-2 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:text-muted"
                onClick={() => toggleCol(col)}
              >
                <IconHideColumn aria-hidden className="h-3.5 w-3.5" />
              </button>
            </h3>
            {items.slice(0, pages.limitOf(`${laneId}:${col}`)).map((item) => (
              <Card
                key={item.id}
                item={item}
                prLinks={prByItem.get(item.id)}
                showProject={showProject}
                onDragStart={setDragging}
                onOpen={openCardItem}
              />
            ))}
            {items.length > pages.limitOf(`${laneId}:${col}`) && (
              <Button
                size="sm"
                variant="ghost"
                className="w-full"
                onClick={() => pages.showMore(`${laneId}:${col}`)}
              >
                Show {pages.step(items.length - pages.limitOf(`${laneId}:${col}`))} more
              </Button>
            )}
            </div>
          </div>
        );
      })}
    </div>
  );

  // The open item's card, when the board holds it (a lane parent, or an item
  // a notification named, may not be on it).
  // The drawer outlives a change of list: while a person's items load it
  // keeps reading the scope's board, so an open edit is not thrown away.
  const drawerData = data ?? board.data;
  const openCard =
    data?.items.find((i) => i.id === open?.id) ?? board.data?.items.find((i) => i.id === open?.id);
  const notice = data ? boardNotice(data, partial && !byPerson) : null;
  const failure = shown.error ?? board.error;
  const inSprint = sprintFilter ? " in this sprint" : "";

  // Together there is no project to be missing: the board reads them all.
  if (!org || (!allProjects && !project)) {
    return (
      <p className="text-sm text-muted">
        {allProjects ? "Pick an organization in the bar above first." : noProjectSentence(false, "first")}
      </p>
    );
  }

  return (
    <div className="flex h-full min-h-0 gap-0">
      <div className="min-w-0 flex-1 space-y-3 overflow-y-auto pr-3">
        <PageHeader
          title="Work items"
          onRefresh={refresh}
          refreshLabel="Refresh work items"
          // The one spinner on this page. The PR first-load note beside it
          // used to carry its own - two spinning arrows side by side for one
          // wait - so that load spins THIS icon too and the note stays
          // text-only.
          refreshing={
            board.isFetching ||
            shown.isFetching ||
            peopleFetching ||
            (prLinks.isFetching && !prLinks.data)
          }
          aside={
            // Only the FIRST-ever load - once the disk cache has an answer,
            // chips paint instantly and the background refresh needs no
            // announcement.
            prLinks.isFetching && !prLinks.data ? (
              <span role="status" className="text-xs text-faint">
                Loading pull requests…
              </span>
            ) : undefined
          }
        />
        <ListToolbar
          search={
            <SearchInput
              aria-label="Filter items"
              className="w-full"
              placeholder={searchPlaceholder(["title", "id", "tag", "state", "assignee", "type", "parent"])}
              value={filterText}
              onChange={setFilterText}
            />
          }
        >
          {/* Searchable scope: type to find a team in long team lists. */}
          <Combobox
            ariaLabel="Board scope"
            className="w-56"
            triggerClassName="h-10"
            placeholder="My work"
            value={pbiMode ? "By PBI…" : scope ? `Area: ${scope}` : "My work"}
            options={[
              "My work",
              "By PBI…",
              // Retired teams get parked under a "Scrum Archive" area node in
              // this org - hide that whole subtree from the picker.
              ...areaPaths
                .filter((a) => !a.split("\\").some((seg) => seg.trim().toLowerCase() === "scrum archive"))
                .map((a) => `Area: ${a}`),
            ]}
            // Pinned areas sit above everything else; "My work" and
            // "By PBI…" are one click already and cannot be pinned.
            pins={{
              pinned: pinnedAreas.map((a) => `Area: ${a}`),
              canPin: (v) => v.startsWith("Area: "),
              onToggle: (v) => togglePinnedArea(v.replace(/^Area: /, "")),
            }}
            onChange={(v) => {
              if (v === "By PBI…") {
                setPbiMode(true);
                return;
              }
              setPbiMode(false);
              setScope(!v || v === "My work" ? "" : v.replace(/^Area: /, ""));
              setAssigneeFilter([]); // a different area means different people
            }}
          />
          {pbiMode && (
            <div className="w-72">
              <PbiPicker perProject={!allProjects} org={org} project={project} pbi={pbiScope} onChange={setPbiScope} />
            </div>
          )}
          <FilterMenu
            groups={filterGroups}
            value={filterValue}
            onChange={changeFilters}
            buttonRef={filtersButton}
          />
          {sprintApplies && (
            <ToolbarSwitch
              label="This sprint"
              title="Only items in the current sprint (project default team's iteration)"
              checked={thisSprint}
              onCheckedChange={(v) => {
                setThisSprint(v);
                try {
                  localStorage.setItem("tcm-v2-this-sprint", v ? "on" : "off");
                } catch {
                  // session-only
                }
              }}
            />
          )}
          <ToolbarSwitch
            label="Swimlanes"
            title="Group cards under their parent work item"
            checked={swimlanes}
            onCheckedChange={changeSwimlanes}
          />
          {swimlanes && (
            <span className="flex items-center gap-2">
              <ToolbarSwitch
                label="Open lanes only"
                title="Hide the lanes whose cards are all Done"
                checked={openLanesOnly}
                onCheckedChange={changeOpenLanesOnly}
              />
              {openLanesOnly && doneLanes > 0 && (
                <span className="text-xs text-faint">({doneLanes} done hidden)</span>
              )}
            </span>
          )}
          {/* Creation moved to the sidebar's "New Work Item" screen - the
              board stays a read-and-move surface. */}
        </ListToolbar>

        <FilterChips
          groups={filterGroups}
          value={filterValue}
          onChange={changeFilters}
          returnFocus={filtersButton}
        />

        {/* The area list is capped at a number of projects: say so when it
            left some out, rather than look complete. */}
        {areaCoverage && areaCoverage.shown < areaCoverage.total && (
          <p className="text-xs text-muted">
            Showing areas from {areaCoverage.shown} of {areaCoverage.total} projects.
          </p>
        )}

        {allProjects && areasAll.isError && (
          <p className="text-xs text-danger">
            Could not list the areas of every project: {areasAll.error.message}
          </p>
        )}

        {failure && <p className="text-sm text-danger">{failure.message}</p>}

        {peopleFailed && (
          <p className="text-xs text-danger">
            Could not list everyone in this area, so only the people on these cards are offered.
            Press Refresh to try again.
          </p>
        )}

        {peopleListing && (
          <p role="status" className="text-xs text-faint">
            Still listing everyone in this area
          </p>
        )}

        {notice && <p className="text-xs text-muted">{notice}</p>}

        {areaCapped && board.data && (
          <p className="text-xs text-muted">
            The assignee list covers only the {board.data.total.toLocaleString()} most recently
            changed items.
          </p>
        )}

        {byPerson && data && data.items.length > 0 && (
          <p className="text-xs text-muted">
            {`${data.items.length.toLocaleString()} item${data.items.length === 1 ? "" : "s"} for ${assigneeFilter.join(", ")}`}
          </p>
        )}

        {removed > 0 && (
          <p className="text-xs text-muted">
            {removed === 1
              ? "1 removed item is not shown."
              : `${removed.toLocaleString()} removed items are not shown.`}
          </p>
        )}

        {shown.isLoading && (
          <div className="grid grid-cols-3 gap-3">
            {COLUMNS.map((col) => (
              <div key={col} className="space-y-2 rounded-md border border-border p-2">
                <Skeleton className="h-4 w-20" />
                <Skeleton className="h-16" />
                <Skeleton className="h-16" />
              </div>
            ))}
          </div>
        )}

        {pbiMode && !pbiScope && (
          <p className="rounded-md border border-border p-6 text-center text-sm text-muted">
            Pick a PBI above to see everything parented under it.
          </p>
        )}

        {/* Parent links are how items land here - say so when the result is
            sparse, instead of looking silently broken. */}
        {pbiMode && pbiScope && data && (
          <p className="text-xs text-muted">
            {data.items.length} item{data.items.length === 1 ? "" : "s"} under{" "}
            <span className="id-mono">#{pbiScope.id}</span> (items must have this PBI as their
            parent to appear)
          </p>
        )}

        {data && data.items.length === 0 && !pbiMode && (
          <p className="rounded-md border border-border p-6 text-center text-sm text-muted">
            {byPerson && listed.length > 0
              ? `Azure DevOps returned no items for ${listed.join(", ")} although the area lists them. Press Refresh.`
              : byPerson
              ? `Nothing assigned to ${assigneeFilter.join(", ")} under the ${scope} area${inSprint}.`
              : scope
              ? `Nothing under the ${scope} area${inSprint} yet.`
              : `Nothing assigned to you in ${allProjects ? "any project" : "this project"} - quick create one above, or switch to an area board.`}
          </p>
        )}

        {data && !swimlanes && renderGrid(drawn, null)}

        {/* Swimlanes group by parent - filtering out every card also
            empties every lane, so the columns below have nothing to show.
            The switch-off board still renders its (empty) columns in that
            case; lanes have no such "nothing left, still show the frame"
            fallback, so this says so instead of going blank. */}
        {data && swimlanes && lanes.length === 0 && data.items.length > 0 && !(removed > 0 && drawn.length === 0) && (
          <p className="rounded-md border border-border p-6 text-center text-sm text-muted">
            {allLanes.length > 0
              ? "Every lane here is done. Turn off Open lanes only to see them."
              : "No cards match these filters."}
          </p>
        )}

        {data && swimlanes && (
          // Room under the last lane, so the sticky Collapse all never sits
          // over its header once the board is scrolled to its end.
          <div ref={laneRegroup.ref} data-tour="board-columns" className="space-y-3 pb-20">
            {lanes.map((lane) => {
              const collapsed = collapsedLanes.has(lane.id);
              return (
                <div
                  key={lane.id}
                  data-testid={`lane-${lane.id}`}
                  className="rounded-md border border-border bg-surface p-2"
                >
                  {/* The header row. The toggle carries the lane's name,
                      its size and what a press will do; the title opens
                      the parent in the drawer, the way a card click does.
                      A collapsed lane is just this row. */}
                  <div className="flex min-w-0 items-center gap-2 px-1">
                    <button
                      aria-label={laneToggleName(lane, collapsed)}
                      aria-expanded={!collapsed}
                      title={collapsed ? "Expand lane" : "Collapse lane"}
                      className="shrink-0 rounded p-0.5 text-muted transition-colors hover:text-accent"
                      onClick={() => toggleLane(lane.id)}
                    >
                      {collapsed ? <ChevronRight size={15} aria-hidden /> : <ChevronDown size={15} aria-hidden />}
                    </button>
                    {lane.parent?.work_item_type && (
                      <Badge color={typeColor[lane.parent.work_item_type] ?? "#9ca3af"}>
                        {lane.parent.work_item_type}
                      </Badge>
                    )}
                    {/* The lane is its parent's: the project the parent lives in
                        (the one its title opens in), else its first card's.
                        No parent is cards of every project - nothing to name. */}
                    {showProject && lane.id !== NO_PARENT && (
                      <ProjectChip
                        project={data.parent_projects?.[lane.id] || lane.items[0]?.project || ""}
                      />
                    )}
                    {lane.id === NO_PARENT ? (
                      <span className="text-sm font-semibold text-muted">{laneLabel(lane)}</span>
                    ) : (
                      <button
                        className="min-w-0 truncate text-left text-sm font-semibold text-text hover:text-accent hover:underline"
                        title={`Open #${lane.id}`}
                        onClick={() =>
                          setOpen({
                            id: lane.id,
                            project: allProjects
                              ? (data.parent_projects?.[lane.id] ?? homeProject)
                              : project,
                          })
                        }
                      >
                        <span className="id-mono text-xs text-faint">#{lane.id}</span>
                        {lane.parent?.title ? ` ${lane.parent.title}` : ""}
                      </button>
                    )}
                    <span className="shrink-0 text-xs text-faint">{cardCount(lane.items.length)}</span>
                  </div>
                  <Collapse open={!collapsed} animateIn={lanesSettled && !laneRegroup.regrouping}>
                    <div className="pt-2">{renderGrid(lane.items, lane.id)}</div>
                  </Collapse>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Collapse all, stuck bottom left like the test case screens' own:
          one button that folds every open lane, and opens them all again
          once every lane is folded. Portalled so it pins to the window. */}
      {swimlanes &&
        lanes.length > 0 &&
        createPortal(
          <div
            className="fixed bottom-6 z-40 rounded-full border border-accent bg-bg shadow-2xl transition-[left] duration-200"
            style={{ left: stickyLeftPx(sidebarCollapsed) }}
          >
            <Button
              size="sm"
              variant="ghost"
              className="rounded-full text-text hover:bg-surface-2 hover:text-text"
              onClick={openLaneCount > 0 ? collapseAllLanes : expandAllLanes}
            >
              {openLaneCount > 0 ? (
                <>
                  <IconCollapseAll aria-hidden />
                  Collapse all ({openLaneCount})
                </>
              ) : (
                <>
                  <IconExpandAll aria-hidden />
                  Expand all ({lanes.length})
                </>
              )}
            </Button>
          </div>,
          document.body,
        )}

      {open != null && drawerData && (
        <WorkItemDrawer
          org={org}
          project={allProjects ? open.project : project}
          itemId={open.id}
          states={openCard ? statesFor(drawerData, openCard).map((s) => s.name) : []}
          highlightFields={highlightFields}
          onClose={() => {
            setOpen(null);
            setHighlightFields([]);
          }}
          onSaved={() => qc.invalidateQueries({ queryKey: boardKey })}
        />
      )}
    </div>
  );
}
