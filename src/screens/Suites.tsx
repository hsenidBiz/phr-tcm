import { useIsFetching, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronDown, ChevronRight, Copy, ExternalLink, Folder, FolderOpen, FolderTree, RefreshCw } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { save } from "@tauri-apps/plugin-dialog";
import { copyText } from "../lib/clipboard";
import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { ListSkeleton } from "../components/ui/list-skeleton";
import { toast } from "../lib/toast";
import { commands, events, type SuiteRef, type SuiteScanProgress, type TestCase } from "../bindings";
import MoreActionsMenu, { type MoreAction } from "../components/MoreActionsMenu";
import ScanProgress from "../components/ScanProgress";
import { Collapse, useSettled } from "../components/ui/collapse";
import { Badge } from "../components/ui/badge";
import { ListToolbar } from "../components/ui/list-toolbar";
import { PageHeader } from "../components/ui/page-header";
import { SearchInput } from "../components/ui/search-input";
import { loadNotes } from "../lib/caseNotes";
import { pagePalette } from "../lib/reportTheme";
import { CACHE, cacheKeys, persistentQuery } from "../lib/cache";
import { cn } from "../lib/cn";
import { exportPathFor, rememberExportPath } from "../lib/exportDir";
import { unwrap, unwrapStr } from "../lib/ipc";
import { projectOfPlan, type ProjectPlans } from "../lib/plansAll";
import { noProjectSentence } from "../lib/projectScope";
import { NO_PROJECTS_SENTENCE, refreshPlansAll, usePlansAll } from "../lib/usePlansAll";
import { buildTree, type SuiteNode } from "../lib/suiteTree";
import { toTestCase } from "../lib/testCaseConvert";
import { matchesQuery, searchPlaceholder } from "../lib/search";
import { outcomeLabel } from "./RunPanel";
import { SpinHolder } from "../components/ui/spin-holder";
import { onActivateKey } from "../lib/activateKey";

// The same colours Run Tests and the runner give each outcome: Paused is
// the muted grey and Not Applicable the theme's own ink, so the two differ.
const outcomeColor: Record<string, string> = {
  passed: "text-success",
  failed: "text-danger",
  paused: "text-muted",
  blocked: "text-warning",
  notapplicable: "text-text",
};

function descendantIds(n: SuiteNode): number[] {
  return [n.suite.id, ...n.children.flatMap(descendantIds)];
}

/** Keep nodes whose name matches `q` (with their whole subtree) or that
 * contain a matching descendant (pruned to the matching branches). */
function pruneTree(nodes: SuiteNode[], q: string, planName: string): SuiteNode[] {
  return nodes
    .map((n) => {
      // The tree holds suites only: the cases inside one load when it opens.
      // The plan's name counts too, so "plan suite" words can be mixed.
      if (matchesQuery([planName, n.suite.name, n.suite.id, n.suite.requirement_id], q)) return n;
      const kids = pruneTree(n.children, q, planName);
      return kids.length ? { suite: n.suite, children: kids } : null;
    })
    .filter((n): n is SuiteNode => n !== null);
}

/** How far an opened suite's cases sit in from the tree's edge: past the
 * suite's own chevron (8px pad + 18px per level + the 14px chevron and its
 * gap). Every guide line above it hangs off an ancestor's chevron, further
 * left, so none can run through the table. */
export const pointsIndent = (depth: number) => 8 + depth * 18 + 22;

function SuitePoints({
  org,
  project,
  planId,
  suite,
  indent,
}: {
  org: string;
  project: string;
  planId: number;
  suite: SuiteRef;
  /** Left inset in px - see pointsIndent. */
  indent: number;
}) {
  // Outcomes DO move (a run changes them), so the disk seed only avoids
  // the empty-flash: it paints, then revalidates immediately.
  const points = useQuery({
    queryKey: ["points", org, project, planId, suite.id],
    ...persistentQuery({
      key: cacheKeys.points(org, project, planId, suite.id),
      fetcher: () => unwrap(commands.listTestPoints(org, project, planId, suite.id)),
      ...CACHE.outcomes,
    }),
    retry: false,
  });

  const inset = { marginLeft: indent };
  if (points.isLoading)
    return <ListSkeleton label="Loading test points" rows={3} rowClassName="h-6" style={inset} />;
  if (points.isError)
    return (
      <p className="text-sm text-danger" style={inset}>
        {points.error.message}
      </p>
    );
  if (!points.data || points.data.length === 0)
    return (
      <p className="text-sm text-muted" style={inset}>
        No test points in this suite.
      </p>
    );

  return (
    <table
      aria-label={`Test points in ${suite.name}`}
      className="border-collapse text-sm"
      style={{ ...inset, width: `calc(100% - ${indent}px)` }}
    >
      <thead>
        <tr className="border-b border-border text-left text-xs text-muted">
          <th className="px-2 py-1 font-medium">Test case</th>
          <th className="whitespace-nowrap px-2 py-1 font-medium">Configuration</th>
          <th className="whitespace-nowrap px-2 py-1 font-medium">Last outcome</th>
        </tr>
      </thead>
      <tbody>
        {points.data.map((p) => (
          <tr key={p.point_id} className="border-b border-border/50 hover:bg-surface-2">
            <td className="px-2 py-1 text-text">
              <span className="id-mono text-faint">#{p.test_case_id}</span> {p.test_case_name}
            </td>
            <td className="whitespace-nowrap px-2 py-1 text-muted">{p.config_name}</td>
            <td className={cn("px-2 py-1", outcomeColor[p.last_outcome.toLowerCase()] ?? "text-faint")}>
              {outcomeLabel(p.last_outcome) || "—"}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

type SuiteAction = { planId: number; suiteIds: number[]; label: string };

/** The v1 Search Suites browser: plan -> multi-level suite tree (plans with
 * no suites are hidden - the v1 rule). Folders collapse; a suite click
 * shows its points; folders and suites can be viewed in the browser or
 * handed to Update Test Cases; requirement suites also jump to Run. */
export default function Suites({
  org,
  project,
  allProjects,
  onOpenPbi,
  onEditCases,
  onManageSuite,
  onSetCurrentPbi,
  onRunFolder,
  onAutoTest,
}: {
  org: string;
  /** The project the screen works in when the projects are not shown
   * together; together it is only the fallback for a plan whose project
   * cannot be found (it always can, the plan came from the list). */
  project: string;
  /** Together, every project's plans are listed and every action on a plan
   * or suite uses that plan's own project. */
  allProjects: boolean;
  /** `project` is the plan's own: a PBI of another project becomes the
   * app's PBI with that project. */
  onOpenPbi?: (pbi: { id: number; title: string; project: string }, target: "edit" | "run") => void;
  /** `project` is the plan's: the cases are edited and deleted there. */
  onEditCases?: (label: string, caseIds: number[], project: string) => void;
  /** Hand this suite to Suite Management, which opens its plan with the
   * suite unfolded. */
  /** The plan's project comes with it: Suite Management opens the plan there,
   * which with the projects together is not the picked project. */
  onManageSuite?: (planId: number, suiteId: number, project: string) => void;
  /** Make a requirement suite's PBI the app's current PBI, without leaving
   * this screen. */
  onSetCurrentPbi?: (pbi: { id: number; title: string; project: string }) => void;
  /** Open a static suite (a folder) in Run Tests. `project` is the plan's. */
  onRunFolder?: (folder: {
    planId: number;
    suiteId: number;
    planName: string;
    title: string;
    project: string;
  }) => void;
  /** Open Auto Test on this suite (its own cases only). `project` is the plan's. */
  onAutoTest?: (suite: { planId: number; suiteId: number; planName: string; title: string; project: string }) => void;
}) {
  const qc = useQueryClient();
  const [openSuite, setOpenSuite] = useState<number | null>(null);
  // Folders start collapsed; clicking a folder row toggles it open.
  const [expanded, setExpanded] = useState<Set<number>>(new Set());
  const [search, setSearch] = useState("");
  // Search results start FULLY COLLAPSED - a query for one suite should
  // show the matching branches, not unfold every plan's tree. The set
  // tracks what the user opens inside a search (reset when it changes),
  // without disturbing the normal-mode expansion state.
  const [searchExpanded, setSearchExpanded] = useState<Set<number>>(new Set());
  const [scan, setScan] = useState<SuiteScanProgress | null>(null);

  // Scanning every plan is the expensive part - cache the result for the
  // session and re-scan only on explicit Refresh.
  // Scanning every plan is the expensive call in the app, and the suite
  // TREE barely changes - so it is cached on DISK, not just in memory.
  // React Query's cache is per-process: before this, every app start (and
  // every dev reload) re-scanned from scratch. Now the seed paints
  // instantly and only revalidates once it is hours old; Refresh still
  // forces a true re-scan.
  // In-flight outcome refetches across every mounted SuitePoints child.
  const pointsFetching = useIsFetching({ queryKey: ["points"] });
  const plans = useQuery({
    queryKey: ["plans-suites", org, project],
    ...persistentQuery({
      key: cacheKeys.plansSuites(org, project),
      fetcher: () => unwrap(commands.listPlansWithSuites(org, project)),
      ...CACHE.structure,
    }),
    enabled: !allProjects && Boolean(org && project),
    gcTime: 60 * 60_000,
    retry: false,
  });

  // Together: the organization's projects, then every project's plans, one
  // project at a time (the same query Suite Management uses). `scanNote`
  // says which project is being read right now.
  const { projectList, projectNames, plansAll, scanNote, noProjects } = usePlansAll(org, allProjects);

  useEffect(() => {
    // Only the read of every plan's suites: the search for one PBI's suite
    // (Run Tests, the background finder) is not this screen's wait. And
    // only the project this screen is reading: one project's walk can be
    // running for another screen (the app's prefetch of its current
    // project). Together, the projects are read one after another, so the
    // bar follows the project whose walk reports first and lets go of it
    // when that walk is done, which keeps two projects' counts from
    // alternating on one bar.
    setScan(null);
    let followed: string | null = null;
    const un = events.suiteScanProgress.listen((e) => {
      const p = e.payload;
      if (p.kind !== "plans") return;
      if (!allProjects) {
        if (p.project === project) setScan(p);
        return;
      }
      followed ??= p.project;
      if (p.project !== followed) return;
      setScan(p);
      if (p.total > 0 && p.done >= p.total && !p.pages) followed = null;
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [org, project, allProjects]);

  // One shape for both modes: the projects that have plans, each with its
  // plans. Switched off it is the picked project alone.
  const groups: ProjectPlans[] = useMemo(
    () =>
      allProjects
        ? (plansAll.data?.groups ?? [])
        : plans.data?.length
          ? [{ project, plans: plans.data }]
          : [],
    [allProjects, plansAll.data, plans.data, project],
  );
  const loaded = allProjects ? Boolean(plansAll.data) : Boolean(plans.data);
  const fetching = allProjects ? projectList.isFetching || plansAll.isFetching : plans.isFetching;
  const listError = allProjects
    ? (projectList.isError ? projectList.error : plansAll.isError ? plansAll.error : null)
    : plans.isError
      ? plans.error
      : null;
  const coverage = allProjects ? plansAll.data : undefined;

  /** The project a plan belongs to: its group's, never "the effective
   * project" - every read and write on a plan or suite goes there. */
  const projectOf = (planId: number) =>
    (allProjects ? projectOfPlan(plansAll.data, planId) : null) ?? project;

  const settled = useSettled(loaded);
  const trees = useMemo(
    () =>
      groups.flatMap((g) =>
        g.plans.map(({ plan, suites }) => ({ project: g.project, plan, roots: buildTree(suites) })),
      ),
    [groups],
  );

  const q = search.trim();
  useEffect(() => setSearchExpanded(new Set()), [q]);
  const visibleTrees = useMemo(() => {
    if (!q) return trees;
    return trees
      .map(({ project: owner, plan, roots }) => {
        // A matching plan name keeps the whole plan; otherwise prune to
        // the suites (or branches) that match.
        if (matchesQuery([plan.name], q)) return { project: owner, plan, roots };
        const pruned = pruneTree(roots, q, plan.name);
        return pruned.length ? { project: owner, plan, roots: pruned } : null;
      })
      .filter((t): t is (typeof trees)[number] => t !== null);
  }, [trees, q]);
  // Headers only tell projects apart: with plans from one project alone
  // the screen reads as it always has.
  const showHeaders = groups.length > 1;

  /** Collect the distinct test case ids under the given suites (a folder
   * action passes all its descendants). */
  const gatherCaseIds = async (planId: number, suiteIds: number[]) => {
    const owner = projectOf(planId);
    const ids = new Set<number>();
    for (const sid of suiteIds) {
      const pts = await unwrap(commands.listTestPoints(org, owner, planId, sid));
      for (const p of pts) if (p.test_case_id != null) ids.add(p.test_case_id);
    }
    return [...ids];
  };

  const view = useMutation({
    mutationFn: async ({ planId, suiteIds, label }: SuiteAction) => {
      const ids = await gatherCaseIds(planId, suiteIds);
      if (ids.length === 0) throw new Error("No test cases under this item.");
      const cases = await unwrap(commands.testCasesByIds(org, ids, null, null));
      const queue: TestCase[] = cases.map(toTestCase);
      await unwrapStr(commands.viewQueueHtml(queue, label, org, loadNotes(org), pagePalette()));
    },
    onError: (e) => toast.error(e.message),
  });

  // The suite's cases, its subfolders' included, as the Import Test Cases
  // JSON - ids kept, so importing the file back updates these exact cases
  // rather than creating copies (the same file View Cases exports).
  const exportJson = useMutation({
    mutationFn: async ({ planId, suiteIds, label }: SuiteAction) => {
      const ids = await gatherCaseIds(planId, suiteIds);
      if (ids.length === 0) throw new Error("No test cases under this item.");
      const path = await save({
        defaultPath: exportPathFor(`${fileNameOf(label)}.json`),
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      rememberExportPath(path);
      const cases = await unwrap(commands.testCasesByIds(org, ids, null, null));
      await unwrapStr(commands.exportQueueJson(path, cases.map(toTestCase)));
      toast.success(`Exported ${cases.length} case(s).`);
    },
    onError: (e) => toast.error(`Export failed: ${e.message}`),
  });

  const edit = useMutation({
    mutationFn: async (a: SuiteAction) => ({
      label: a.label,
      ids: await gatherCaseIds(a.planId, a.suiteIds),
      owner: projectOf(a.planId),
    }),
    onSuccess: ({ label, ids, owner }) => {
      if (ids.length === 0) {
        toast.info("No test cases under this item.");
        return;
      }
      onEditCases?.(label, ids, owner);
    },
    onError: (e) => toast.error(e.message),
  });

  const report = useMutation({
    mutationFn: ({ planId, suiteIds, label }: SuiteAction) =>
      unwrapStr(
        // Read at click time so the report matches the theme currently in
        // front of the user, not whatever was set at startup.
        // null = the whole suite tree - folder reports are not scoped.
        commands.viewExecutionReport(org, projectOf(planId), planId, suiteIds, label, pagePalette(), null),
      ),
    onError: (e) => toast.error(`Report failed: ${e.message ?? e}`),
  });

  /** Resolve a requirement suite's PBI to its real title (the suite's own
   * name can drift from it) and hand it up as the app's current PBI. Falls
   * back to the suite's own name if the search turns up nothing. */
  const useAsPbi = useMutation({
    mutationFn: async ({ suite: s, planId }: { suite: SuiteRef; planId: number }) => {
      // The PBI of a requirement suite lives in the suite's own project.
      const owner = projectOf(planId);
      const hits = await unwrap(commands.searchPbis(org, owner, String(s.requirement_id)));
      const hit = hits.find((h) => h.id === s.requirement_id);
      return hit
        ? { ...hit, project: hit.project || owner }
        : {
            id: s.requirement_id!,
            title: s.name,
            work_item_type: "Product Backlog Item",
            project: owner,
          };
    },
    onSuccess: (p) => {
      onSetCurrentPbi!({ id: p.id, title: p.title, project: p.project });
      toast.success(`Current PBI: #${p.id} ${p.title}`);
    },
    onError: (e) => toast.error(e.message),
  });

  const busy =
    view.isPending || edit.isPending || report.isPending || exportJson.isPending || useAsPbi.isPending;

  // Together there is no project to pick: an organization is all it needs.
  if (!org || (!allProjects && !project)) {
    return (
      <p className="text-sm text-muted">
        {allProjects
          ? "Pick an organization in the bar above to browse test suites."
          : noProjectSentence(false, "to browse test suites")}
      </p>
    );
  }

  /** ADO's own deep link to a suite inside the Test Plans hub. */
  const suiteUrl = (planId: number, suiteId: number) =>
    `https://dev.azure.com/${org}/${encodeURIComponent(projectOf(planId))}/_testPlans/define?planId=${planId}&suiteId=${suiteId}`;

  /** `label` names the chip for assistive tech: every row carries the same
   *  words, so the suite's name is what tells them apart. */
  const chip = (text: string, label: string, onClick: () => void) => (
    <span
      role="button"
      tabIndex={0}
      aria-label={label}
      className={cn(
        "whitespace-nowrap rounded-md border border-border bg-surface-2 px-2.5 py-1 text-xs font-medium text-muted transition-colors",
        "hover:border-accent hover:bg-accent-soft hover:text-accent",
        busy && "pointer-events-none opacity-50",
      )}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      onKeyDown={onActivateKey(() => {
        if (!busy) onClick();
      })}
    >
      <span className="label-trim">{text}</span>
    </span>
  );

  const renderNode = (node: SuiteNode, planId: number, depth: number): ReactNode => {
    const s = node.suite;
    const isFolder = node.children.length > 0;
    // Both modes start collapsed; search mode just keeps its own set so a
    // query does not disturb what the user had open in the full tree.
    const isCollapsed = q ? !searchExpanded.has(s.id) : !expanded.has(s.id);
    const allIds = descendantIds(node);
    const toggleFolder = () =>
      (q ? setSearchExpanded : setExpanded)((c) => {
        const next = new Set(c);
        if (next.has(s.id)) next.delete(s.id);
        else next.add(s.id);
        return next;
      });

    const pbiSuite = onOpenPbi && s.suite_type === "requirementTestSuite" && s.requirement_id ? onOpenPbi : null;
    const isRequirementSuite = Boolean(s.suite_type === "requirementTestSuite" && s.requirement_id);
    // The PBI behind a requirement suite is in the plan's own project.
    const pbiOf = () => ({ id: s.requirement_id!, title: s.name, project: projectOf(planId) });
    const more: MoreAction[] = [
      ...(onSetCurrentPbi && isRequirementSuite
        ? [{ label: "Use as current PBI", onSelect: () => useAsPbi.mutate({ suite: s, planId }) }]
        : []),
      ...(onManageSuite ? [{ label: "Manage", onSelect: () => onManageSuite(planId, s.id, projectOf(planId)) }] : []),
      {
        label: "Run Tests",
        onSelect: pbiSuite
          ? () => pbiSuite(pbiOf(), "run")
          : // The folder opens in Run Tests with its OWN points only, not
            // descendants: running is a sitting (one ADO run belongs to one
            // suite), and a folder's whole subtree is a report's job.
            () =>
              onRunFolder?.({
                planId,
                suiteId: s.id,
                planName: trees.find((t) => t.plan.id === planId)?.plan.name ?? "",
                title: s.name,
                project: projectOf(planId),
              }),
      },
      ...(onAutoTest
        ? [
            {
              label: "Auto Test",
              onSelect: () =>
                onAutoTest({
                  planId,
                  suiteId: s.id,
                  planName: trees.find((t) => t.plan.id === planId)?.plan.name ?? "",
                  title: s.name,
                  project: projectOf(planId),
                }),
            },
          ]
        : []),
      { label: "Report", onSelect: () => report.mutate({ planId, suiteIds: allIds, label: s.name }) },
      { label: "Export JSON", onSelect: () => exportJson.mutate({ planId, suiteIds: allIds, label: s.name }) },
    ];

    return (
      <li key={s.id} className="cv-row" style={{ "--cv-size": "32px" } as CSSProperties}>
        <button
          className="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-sm text-text hover:bg-accent-soft"
          style={{ paddingLeft: 8 + depth * 18 }}
          onClick={() =>
            isFolder ? toggleFolder() : setOpenSuite((o) => (o === s.id ? null : s.id))
          }
        >
          {isFolder ? (
            <>
              {isCollapsed ? <ChevronRight size={14} /> : <ChevronDown size={14} />}
              {isCollapsed ? (
                <Folder size={14} className="text-warning" />
              ) : (
                <FolderOpen size={14} className="text-warning" />
              )}
            </>
          ) : openSuite === s.id ? (
            <ChevronDown size={14} />
          ) : (
            <ChevronRight size={14} />
          )}
          {/* The PBI badge sits BEFORE the title: ADO's own suite name
              usually repeats the number, and reading the badge first is
              how the eye scans a tree of "<id> <name>" rows. */}
          {s.suite_type === "requirementTestSuite" && (
            <Badge className="shrink-0 bg-accent-soft text-accent">PBI {s.requirement_id}</Badge>
          )}
          {/* min-w-0 lets a long name wrap instead of forcing the row
              wider; centred while the window is narrow (where it wraps),
              left-aligned once there is room, like a tree label. */}
          <span className="min-w-0 flex-1 break-words text-center lg:text-left">{s.name}</span>
          <span className="flex shrink-0 flex-wrap items-center justify-end gap-1">
            <span
              role="button"
              tabIndex={0}
              aria-label={`Open ${s.name} in Azure DevOps`}
              title="Open in Azure DevOps"
              className={cn(
                "rounded p-1 text-muted transition-colors hover:text-accent",
                busy && "pointer-events-none opacity-50",
              )}
              onClick={(e) => {
                e.stopPropagation();
                openUrl(suiteUrl(planId, s.id)).catch(() =>
                  toast.error("Could not open the browser."),
                );
              }}
              onKeyDown={onActivateKey(() => {
                if (busy) return;
                openUrl(suiteUrl(planId, s.id)).catch(() =>
                  toast.error("Could not open the browser."),
                );
              })}
            >
              <ExternalLink size={13} />
            </span>
            <span
              role="button"
              tabIndex={0}
              aria-label={`Copy link to ${s.name}`}
              title="Copy link"
              className={cn(
                "rounded p-1 text-muted transition-colors hover:text-accent",
                busy && "pointer-events-none opacity-50",
              )}
              onClick={(e) => {
                e.stopPropagation();
                copyText(suiteUrl(planId, s.id))
                  .then(() => toast.success("Link copied."))
                  .catch(() => toast.error("Could not copy to clipboard."));
              }}
              onKeyDown={onActivateKey(() => {
                if (busy) return;
                copyText(suiteUrl(planId, s.id))
                  .then(() => toast.success("Link copied."))
                  .catch(() => toast.error("Could not copy to clipboard."));
              })}
            >
              <Copy size={13} />
            </span>
            {chip("View", `View ${s.name}`, () => view.mutate({ planId, suiteIds: allIds, label: s.name }))}
            {pbiSuite
              ? chip("Edit cases", `Edit cases in ${s.name}`, () => pbiSuite(pbiOf(), "edit"))
              : onEditCases &&
                chip("Edit cases", `Edit cases in ${s.name}`, () => edit.mutate({ planId, suiteIds: allIds, label: s.name }))}
            {/* Use as current PBI, Manage, Run Tests and Report are the
                extra options, folded into one chip so the row reads as
                View and Edit first. */}
            <MoreActionsMenu label={`More actions for ${s.name}`} actions={more} disabled={busy} />
          </span>
        </button>
        {!isFolder && (
          <Collapse open={openSuite === s.id} animateIn={settled}>
            <SuitePoints org={org} project={projectOf(planId)} planId={planId} suite={s} indent={pointsIndent(depth)} />
          </Collapse>
        )}
        {isFolder && (
          <Collapse open={!isCollapsed} animateIn={settled}>
            {/* Guide lines hang off the parent's chevron: --tree-x is that
                chevron's centre (8px pad + 18px per level + half of 14px),
                and the CSS draws the trunk and each child's elbow from
                there. */}
            <ul
              className="suite-tree"
              style={{ "--tree-x": `${8 + depth * 18 + 7}px` } as CSSProperties}
            >
              {node.children.map((c) => renderNode(c, planId, depth + 1))}
            </ul>
          </Collapse>
        )}
      </li>
    );
  };

  return (
    <div data-tour="plans-tree" className="space-y-3">
      <PageHeader
        title="Test plans"
        aside={
          <>
        <button
          aria-label="Refresh test plans"
          title="Refresh test plans"
          className="rounded p-1 text-muted hover:text-accent disabled:cursor-not-allowed disabled:opacity-50"
          // One walk at a time: a second Refresh would cancel the first.
          disabled={allProjects && plansAll.isFetching}
          onClick={() => {
            setScan(null);
            if (allProjects) {
              // A forced walk re-reads every project and replaces each
              // project's cache entry only once its read succeeded.
              refreshPlansAll(qc, org);
              for (const g of groups) {
                qc.invalidateQueries({ queryKey: ["plans-suites", org, g.project] });
              }
            } else {
              qc.invalidateQueries({ queryKey: ["plans-suites", org, project] });
            }
            qc.invalidateQueries({ queryKey: ["points"] });
          }}
        >
          {/* Both keys are invalidated, so the spin has to watch both. The
              outcome queries live one-per-suite inside SuitePoints, out of
              reach here - useIsFetching counts them by key, which is the
              same key this button just invalidated. */}
          <SpinHolder spinning={fetching || pointsFetching > 0} className="-m-px">
            <RefreshCw size={14} />
          </SpinHolder>
        </button>
        {busy && <span className="text-xs text-muted">Collecting test cases</span>}
          </>
        }
      />

      <ListToolbar
        search={
          <SearchInput
            aria-label="Search suites"
            className="w-full"
            placeholder={searchPlaceholder(["plan", "suite", "suite id", "PBI id"])}
            value={search}
            onChange={setSearch}
          />
        }
      />

      {/* The bar is for the FIRST scan only - once a tree is already on
          screen, a background revalidation keeps it there and spins only
          the toolbar Refresh icon above, not this bar over the tree. */}
      {(allProjects ? !loaded && !listError && (fetching || projectNames.length > 0) : fetching && !loaded) && (
        <ScanProgress
          label={
            scan?.pages
              ? `Reading a large plan (page ${scan.pages})`
              : scan
                ? "Scanning test plans"
                : "Loading test plans"
          }
          done={scan?.pages ? undefined : scan?.done}
          total={scan?.pages ? undefined : scan?.total}
        />
      )}
      {/* The tree's shape under the first scan's bar (the bar says what loads). */}
      {(allProjects ? !loaded && !listError && (fetching || projectNames.length > 0) : fetching && !loaded) && (
        <ListSkeleton rows={6} />
      )}
      {allProjects && scanNote && <p className="text-xs text-muted">{scanNote}</p>}
      {listError && <p className="text-sm text-danger">{listError.message}</p>}
      {coverage && coverage.shown < coverage.total && (
        <p className="text-xs text-muted">
          Showing plans from {coverage.shown} of {coverage.total} projects.
        </p>
      )}
      {allProjects && noProjects && <p className="text-sm text-muted">{NO_PROJECTS_SENTENCE}</p>}
      {loaded && groups.length === 0 && (
        <p className="text-sm text-muted">
          No test plans with test suites in this {allProjects ? "organization" : "project"} yet.
        </p>
      )}
      {q && groups.length > 0 && visibleTrees.length === 0 && (
        <p className="text-sm text-muted">Nothing matches "{search.trim()}".</p>
      )}

      {groups.map((g) => {
        const owned = visibleTrees.filter((t) => t.project === g.project);
        if (owned.length === 0) return null;
        return (
          <div key={g.project} className="space-y-3">
            {showHeaders && <h2 className="text-sm font-semibold text-text">{g.project}</h2>}
            {owned.map(({ plan, roots }) => (
              <section key={plan.id} className="rounded-md border border-border bg-surface">
                <header className="flex items-center gap-2 border-b border-border px-3 py-2 text-sm font-medium text-text">
                  <FolderTree size={14} className="text-accent" />
                  {plan.name}
                  <span className="text-xs text-faint">{plan.area_path}</span>
                </header>
                <ul className="p-1">{roots.map((n) => renderNode(n, plan.id, 0))}</ul>
              </section>
            ))}
          </div>
        );
      })}
    </div>
  );
}

/** A suite's name as a file name: what Windows cannot hold in one dropped,
 * the spaces left behind closed up. */
function fileNameOf(name: string): string {
  return name.replace(/[\\/:*?"<>|]+/g, " ").replace(/\s+/g, " ").trim() || "test-cases";
}
