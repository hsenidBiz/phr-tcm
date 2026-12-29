// The Work Manager's Pull Requests panel: three read-only groups ordered
// by actionability - awaiting your review, yours, then everything active
// on a chosen repo. Rows open the PR in the browser; voting/completing
// stays in Azure DevOps (this panel never writes).

import {
  useInfiniteQuery,
  useIsFetching,
  useQueries,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { copyText } from "../lib/clipboard";
import {
  Bug,
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  GitBranch,
  RefreshCw,
  Rocket,
  X,
} from "lucide-react";
import { Collapse } from "../components/ui/collapse";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "../lib/toast";
import {
  commands,
  type PrBuild,
  type PrOverview,
  type PrOverviewAll,
  type PullRequest,
  type PrWorkItem,
  type RepoRef,
} from "../bindings";
import PipelineDialog, { duration, failurePath, label, tone } from "../components/PipelineDialog";
import { keepStages, settled, stillMoving } from "../components/pipeline/status";
import PrThreads from "../components/PrThreads";
import ProjectChip from "../components/ProjectChip";
import { scopeSegment, seedCombinedKey, spansProjects } from "../lib/projectScope";
import { tourRunningSnapshot } from "../tour/tourState";
import { isResolved } from "../lib/threadStatus";
import MultiSelect from "../components/ui/multiselect";
import { Modal } from "../components/ui/modal";
import { Skeleton } from "../components/ui/skeleton";
import { cn } from "../lib/cn";
import { IconStopWatching } from "../lib/actionIcons";
import { unwrap } from "../lib/ipc";
import { CACHE, cacheKeys, cacheRead, cacheWrite } from "../lib/cache";
import MarkdownView from "../components/MarkdownView";
import { SpinHolder } from "../components/ui/spin-holder";

/** Mirrors AdoClient::PR_PAGE_SIZE - a full page implies a next page. */
const PR_PAGE = 25;

/** The one pull request a notification asked this panel to show. Structural
 * rather than the notification's own union: the panel only needs to know
 * which row to claim. `project` is the notification's own: together, two
 * projects can each have a repository of that name. */
type PrFocus = { repo: string; id: number; project?: string };

/** ADO reviewer votes: 10 approved, 5 approved w/ suggestions, 0 waiting,
 * -5 waiting for author, -10 rejected. */
function voteDot(vote: number): { cls: string; label: string } {
  if (vote >= 5) return { cls: "bg-success", label: "approved" };
  if (vote === -5) return { cls: "bg-warning", label: "waiting for author" };
  if (vote <= -10) return { cls: "bg-danger", label: "rejected" };
  return { cls: "bg-border-strong", label: "no vote yet" };
}

/** Work-item type colour, matching the board's swatches. */
const wiTypeColor: Record<string, string> = {
  Bug: "#e15b64",
  Task: "#d99e2b",
  "Product Backlog Item": "#2aa5e0",
  "User Story": "#2aa5e0",
  Feature: "#9a74d8",
  Epic: "#e0873c",
};

/** One linked work item as a DevOps-style chip: type-coloured icon, id,
 * title, and a state dot. Opens the work item in the browser. */
function WorkItemChip({ wi }: { wi: PrWorkItem }) {
  const color = wiTypeColor[wi.work_item_type] ?? "#9ca3af";
  return (
    // items-start, not center: the title wraps to as many lines as it
    // needs (the side column is 16rem, and "Participants - ..." told the
    // reader nothing), while the icon, id and state pin to the first line
    // like a DevOps chip. mt-px keeps the small marks on the text's
    // baseline once the row is taller than one line.
    <button
      className="flex w-full items-start gap-2 rounded-md border border-border bg-surface px-2.5 py-1.5 text-left transition-colors hover:border-border-strong hover:bg-surface-2"
      title={`Open ${wi.work_item_type} ${wi.id} in Azure DevOps`}
      onClick={() => openUrl(wi.url).catch(() => toast.error("Could not open the browser."))}
    >
      {wi.work_item_type === "Bug" ? (
        <Bug size={13} className="mt-px shrink-0" style={{ color }} />
      ) : (
        <span
          className="mt-1 inline-block h-2.5 w-2.5 shrink-0 rounded-sm"
          style={{ backgroundColor: color }}
        />
      )}
      <span className="id-mono shrink-0 text-faint">{wi.id}</span>
      <span className="min-w-0 flex-1 break-words text-text">{wi.title}</span>
      <span className="ml-auto flex shrink-0 items-center gap-1 text-muted">
        <span
          className="inline-block h-2 w-2 rounded-full"
          style={{ backgroundColor: wi.state_color ? `#${wi.state_color}` : "#9ca3af" }}
        />
        {wi.state}
      </span>
    </button>
  );
}

/** Azure DevOps truncates `description` in the pull request LIST response
 * around 400 characters, mid-word, with nothing marking it - so "was this
 * cut?" can't be answered from the API alone. 380 gives a small margin
 * below the documented-nowhere cutoff, catching anything close enough that
 * it was almost certainly cut mid-word. */
const DESCRIPTION_TRUNCATION_CAP = 380;

/** Same renderer, same look, wherever a PR description renders: the app's
 * marked + DOMPurify pipeline, which never lets remote-authored text
 * become live markup. */
function DescriptionMarkdown({ text }: { text: string }) {
  return <MarkdownView text={text} />;
}

/**
 * The row's description, clamped with a soft fade, plus "View more" when
 * there is more to see - either signal on its own is enough:
 *
 *  - the text is at the API's truncation cap, so it WAS cut server-side
 *    (this is the one that matters: it's what this feature exists to fix),
 *  - or it overflows the on-screen clamp, for a description short enough
 *    to dodge the cap but still too long to show in full.
 *
 * jsdom lays nothing out, so scrollHeight/clientHeight are both 0 there -
 * the overflow check can never fire in a test (or reveal a bug in it). The
 * char-length check has to stand on its own, which is also why it is
 * checked first.
 */
function PrDescription({ pr, org, project }: { pr: PullRequest; org: string; project: string }) {
  const [open, setOpen] = useState(false);
  const [overflowing, setOverflowing] = useState(false);
  const clamped = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = clamped.current;
    if (!el) return;
    const measure = () => setOverflowing(el.scrollHeight > el.clientHeight + 1);
    measure();
    // A description that fits on first paint can still reflow past the
    // clamp later - the window narrows, a markdown image finishes loading -
    // and that reflow needs to be caught too, not just the first layout.
    // jsdom's ResizeObserver (see tests/test-setup.ts) is a no-op, matching the
    // scrollHeight/clientHeight-are-both-0 reality noted above: it neither
    // fires in a test nor needs to.
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [pr.description]);

  // Fetched lazily, only while the modal is open - the row already has the
  // truncated text to show, so nothing blocks on this. A completed or
  // abandoned PR's description cannot change again, so once fetched it
  // never needs re-asking - same reasoning as pipeline's staleTime below.
  const finalized = pr.status === "completed" || pr.status === "abandoned";
  const full = useQuery({
    queryKey: ["pr-description", org, project, pr.repo, pr.id],
    queryFn: () => unwrap(commands.prDescription(org, project, pr.repo, pr.id)),
    enabled: open && Boolean(org && project),
    staleTime: finalized ? Infinity : 60_000,
    retry: false,
  });

  if (!pr.description.trim()) return <p className="text-faint">No description.</p>;

  const wasTruncated = pr.description.length >= DESCRIPTION_TRUNCATION_CAP;
  const showMore = wasTruncated || overflowing;
  // ?? would keep a legitimately empty fetch result ("" - description was
  // cleared between the list call and this fetch) and render a blank
  // modal with no explanation; || falls back to the text already on hand.
  const body = full.data || pr.description;

  return (
    <>
      <div className="relative">
        <div ref={clamped} className="max-h-40 overflow-hidden">
          <DescriptionMarkdown text={pr.description} />
        </div>
        {/* The clamp is deliberate - without it a long description makes
            the row enormous. The fade signals there is more below it - but
            only when the clamp actually cut something: a server-truncated
            ~400-char description usually renders well inside max-h-40, and
            painting a fade over text that isn't clipped just washes out the
            last visible line. `showMore` (which also covers wasTruncated)
            still gates the button - the button means "there is more to
            read", true either way; the fade means "this is cut off here",
            true only when the clamp did the cutting. */}
        {overflowing && (
          <div className="pointer-events-none absolute inset-x-0 bottom-0 h-8 bg-gradient-to-t from-surface to-transparent" />
        )}
      </div>
      {showMore && (
        <button
          className="text-[11px] font-medium text-accent hover:underline"
          onClick={() => setOpen(true)}
        >
          View more
        </button>
      )}
      {open && (
        <Modal
          onClose={() => setOpen(false)}
          className="flex max-h-[85vh] w-[min(46rem,92vw)] flex-col"
        >
          <header className="flex items-center gap-2 border-b border-border px-4 py-3">
            <h3 className="min-w-0 flex-1 truncate text-sm font-semibold text-text">
              <span className="id-mono text-faint">!{pr.id}</span> {pr.title}
            </h3>
            <button
              aria-label="Close description"
              className="shrink-0 rounded p-1 text-muted hover:text-text"
              onClick={() => setOpen(false)}
            >
              <X size={15} />
            </button>
          </header>
          <div className="min-h-0 flex-1 overflow-auto p-4 text-xs">
            <DescriptionMarkdown text={body} />
            {/* The truncated text shows immediately, but while the full
                fetch is in flight it visibly stops mid-word - say more is
                coming rather than leaving that unexplained. */}
            {full.isPending && <p className="mt-3 text-faint">Loading the full description…</p>}
            {/* Keep the modal, and the truncated text, on failure - losing
                both over a flaky fetch is worse than a short description. */}
            {full.isError && (
              <p className="mt-3 text-faint">The full description could not be loaded.</p>
            )}
          </div>
        </Modal>
      )}
    </>
  );
}

/** The latest run only - a summary, not a history. The dialog behind
 * "View history" is where the older runs and the step detail live. */
function BuildCard({ b, total }: { b: PrBuild; total: number }) {
  const when = b.started ? new Date(b.started).toLocaleString() : "";
  const failed = failurePath(b);
  const took = duration(b.started, b.finished);
  return (
    <div className="space-y-1.5 rounded-md border border-border bg-bg p-2">
      <div className="flex items-center gap-2">
        <span className={cn("rounded-full px-1.5 py-0.5 text-[10px] font-medium", tone(b.status, b.result))}>
          <span className="label-trim">{label(b.result || b.status)}</span>
        </span>
        <span className="truncate text-text">{b.name}</span>
        <span className="id-mono shrink-0 text-faint">{b.number}</span>
        <span className="shrink-0 rounded bg-surface-2 px-1 py-0.5 text-[10px] text-muted">
          <span className="label-trim">{b.is_validation ? "PR validation" : "CI"}</span>
        </span>
        {b.web_url && (
          <button
            type="button"
            aria-label={`Open build ${b.number} in Azure DevOps`}
            title="Open build in Azure DevOps"
            className="ml-auto shrink-0 rounded p-0.5 text-muted hover:text-accent"
            onClick={() => {
              openUrl(b.web_url).catch(() => toast.error("Could not open the browser."));
            }}
          >
            <ExternalLink size={12} />
          </button>
        )}
      </div>
      {b.stages.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {b.stages.map((s, i) => (
            <span
              key={i}
              className={cn("rounded px-1.5 py-0.5 text-[10px]", tone(s.state, s.result))}
              title={`Stage ${s.name}: ${label(s.result || s.state)}`}
            >
              <span className="label-trim">{s.name}</span>
            </span>
          ))}
        </div>
      )}
      {/* Environments are the whole point of the feature - which of these
          did this change actually reach, and how far did it get. */}
      {b.deployments.length > 0 && (
        <div className="flex flex-wrap items-center gap-1">
          <Rocket size={11} className="text-faint" />
          {b.deployments.map((d, i) => (
            <span
              key={i}
              className={cn("rounded-full px-1.5 py-0.5 text-[10px] font-medium", tone(d.status))}
              title={`${d.release} → ${d.environment}: ${label(d.status)}${
                d.on ? ` (${new Date(d.on).toLocaleString()})` : ""
              }`}
            >
              <span className="label-trim">{d.environment}</span>
            </span>
          ))}
        </div>
      )}
      {/* If it went red, say where without making the user open anything. */}
      {failed && <p className="text-danger">Failed at {failed}</p>}
      <p className="text-faint">
        {when}
        {took && ` · ${took}`}
        {total > 1 && ` · ${total - 1} earlier run${total === 2 ? "" : "s"}`}
      </p>
    </div>
  );
}

/** The project a pull request is read and written in: its own while the
 * projects show together (the home project fills in for one that names
 * none), otherwise the one the panel stands for. */
function prProject(pr: { project?: string }, project: string, allProjects: boolean): string {
  return allProjects ? pr.project || project : project;
}

/**
 * Validation state for every PR on screen, in one call per REPOSITORY.
 *
 * The expanded row already fetches a PR's builds in full, but that is
 * several calls and only worth it for the row someone opened. A pill on
 * every title needs the same answer for the whole list, so it is asked
 * per repo and sorted out server-side - see `pr_build_states`.
 *
 * A PR with no validation build is absent from the map, which is not the
 * same as passing: the caller shows nothing for either, but it must not
 * turn "no build" into a green claim.
 */
function usePrBuildStates(org: string, project: string, prs: PullRequest[], allProjects: boolean) {
  const byRepo = useMemo(() => {
    // Together a list holds several projects: one call per repository, in
    // the project that owns it (under the key a per-project panel uses).
    const m = new Map<string, { project: string; repoId: string; ids: number[] }>();
    for (const pr of prs) {
      const inProject = prProject(pr, project, allProjects);
      const k = `${inProject}\u0001${pr.repo_id}`;
      const entry = m.get(k) ?? { project: inProject, repoId: pr.repo_id, ids: [] };
      entry.ids.push(pr.id);
      m.set(k, entry);
    }
    // Sorted so the query key is stable across re-orders of the same set.
    return [...m.values()].map((e) => ({ ...e, ids: [...e.ids].sort((a, b) => a - b) }));
  }, [prs, project, allProjects]);

  const results = useQueries({
    queries: byRepo.map(({ project: inProject, repoId, ids }) => ({
      queryKey: ["pr-build-states", org, inProject, repoId, ids],
      queryFn: () => unwrap(commands.prBuildStates(org, inProject, repoId, ids)),
      enabled: Boolean(org && inProject) && ids.length > 0,
      staleTime: 60_000,
      retry: false,
    })),
  });

  const states = new Map<number, string>();
  for (const r of results) for (const s of r.data ?? []) states.set(s.pr_id, s.state);
  return states;
}

/** The pill beside a title. Nothing at all for a green run - a list where
 * most rows are fine should be quiet, and the pill is there to pick out
 * the ones that are not. */
function PipelinePill({ state }: { state?: string }) {
  if (state === "running") {
    // Amber, NOT the accent. The accent here is green, and a green pill
    // next to a title is read as "this one passed" - the opposite of what
    // a running build means. Amber is shared with Conflicts, which is
    // fine: both say "not settled yet", and the words tell them apart.
    return (
      <span className="rounded-full bg-warning/15 px-2 py-0.5 text-[10px] font-medium text-warning">
        <span className="label-trim">Pipeline In Progress</span>
      </span>
    );
  }
  if (state === "failed") {
    return (
      <span className="rounded-full bg-danger/15 px-2 py-0.5 text-[10px] font-medium text-danger">
        <span className="label-trim">Pipeline Error</span>
      </span>
    );
  }
  return null;
}

function PrRow({
  pr,
  org,
  project,
  showProject = false,
  buildState,
  focused = false,
  onFocused,
}: {
  pr: PullRequest;
  org: string;
  /** The project this pull request is read and written in. */
  project: string;
  /** The panel lists more than one project: name this pull request's. */
  showProject?: boolean;
  buildState?: string;
  /** This is the pull request a notification asked for. */
  focused?: boolean;
  onFocused?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [showPipeline, setShowPipeline] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  // The ring that says "this is the one you clicked": long enough to find
  // the row on a long page, short enough not to become part of the design.
  const [flash, setFlash] = useState(false);
  const flashTimer = useRef<number | null>(null);
  // Read through a ref so a new callback identity from the parent cannot
  // re-run the one-shot effect below.
  const onFocusedRef = useRef(onFocused);
  onFocusedRef.current = onFocused;
  useEffect(() => () => {
    if (flashTimer.current !== null) window.clearTimeout(flashTimer.current);
  }, []);
  useEffect(() => {
    if (!focused) return;
    setOpen(true);
    rootRef.current?.scrollIntoView({ block: "center" });
    setFlash(true);
    if (flashTimer.current !== null) window.clearTimeout(flashTimer.current);
    // Not cleared when the focus is handed back - the ring outlives the
    // handoff on purpose, so the user still sees where they landed.
    flashTimer.current = window.setTimeout(() => setFlash(false), 2500);
    onFocusedRef.current?.();
  }, [focused]);
  // Unresolved review threads, surfaced on the COLLAPSED row - the whole
  // point is knowing without opening anything. Same queryKey (and the same
  // staleTime) as PrThreads uses inside the expanded detail, so this is
  // one fetch per PR shared by both, not two. Active rows only: a
  // completed or abandoned PR has no comment anyone still needs to
  // resolve, and eagerly fetching threads for pages of closed PRs would
  // multiply the panel's ADO calls for nothing (the expanded view still
  // loads them on demand).
  const threadInfo = useQuery({
    queryKey: ["pr-threads", org, project, pr.repo, pr.id],
    queryFn: () => unwrap(commands.prThreads(org, project, pr.repo, pr.id)),
    enabled: pr.status === "active" && Boolean(org && project),
    staleTime: 2 * 60_000,
    retry: false,
  });
  const toResolve = (threadInfo.data ?? []).filter((t) => !isResolved(t.status)).length;
  const created = pr.created ? new Date(pr.created).toLocaleDateString() : "";
  const closed = pr.closed ? new Date(pr.closed).toLocaleDateString() : "";
  // Linked work items load lazily, only when the row is expanded.
  const workItems = useQuery({
    queryKey: ["pr-work-items", org, project, pr.repo, pr.id],
    queryFn: () => unwrap(commands.prWorkItems(org, project, pr.repo, pr.id)),
    enabled: open && Boolean(org && project),
    staleTime: (pr.status !== "active" ? 60 : 5) * 60_000,
    retry: false,
  });
  // Builds + deployments, also lazy: several ADO calls per PR, so only for
  // the row the user actually opened. A closed PR's builds/stages/logs are
  // immutable, so they come from the local cache - but a release can be
  // created against an old build LATER, so on every cache hit the
  // deployments (and only them: one cheap call instead of the full chain)
  // are re-asked and folded back into the cache. The cache stays, and it
  // can never show a deployment picture ADO has since moved past.
  const finalized = pr.status === "completed" || pr.status === "abandoned";
  const pipeline = useQuery({
    queryKey: ["pr-pipeline", org, project, pr.repo_id, pr.id, pr.merge_commit],
    queryFn: async ({ client, queryKey }) => {
      const key = cacheKeys.prPipeline(org, project, pr.id, pr.merge_commit);
      if (finalized) {
        const hit = cacheRead<PrBuild[]>(key, CACHE.finished.ttlMs);
        if (hit) {
          // Validation builds never deploy - only CI builds need re-asking.
          const ids = hit.filter((b) => !b.is_validation).map((b) => b.id);
          if (ids.length === 0) return hit;
          try {
            const fresh = await unwrap(commands.prDeployments(org, project, ids));
            const byId = new Map(fresh.map((f) => [f.build_id, f.deployments]));
            const merged = hit.map((b) =>
              byId.has(b.id) ? { ...b, deployments: byId.get(b.id)! } : b,
            );
            cacheWrite(key, merged);
            return merged;
          } catch {
            // Offline or throttled: the cached history is still the truth
            // about the builds themselves.
            return hit;
          }
        }
      }
      // repo_id, not repo: the Build API filters by repository GUID.
      const data = await unwrap(commands.prPipeline(org, project, pr.repo_id, pr.id, pr.merge_commit));
      if (finalized && settled(data)) cacheWrite(key, data);
      return keepStages(client.getQueryData<PrBuild[]>(queryKey), data);
    },
    enabled: open && Boolean(org && project),
    staleTime: finalized ? Infinity : 60_000,
    // While the pipeline window is open on a run still going, read it again,
    // so its steps move on and end there.
    refetchInterval: (query) =>
      showPipeline && query.state.data?.some(stillMoving) ? 15_000 : false,
    retry: false,
  });
  return (
    <div
      ref={rootRef}
      className={cn(
        "rounded-md border border-border bg-surface transition-colors hover:border-border-strong",
        flash && "ring-2 ring-accent",
      )}
    >
      {/* Clicking the row expands the detail; the external-link button is
          the way out to Azure DevOps. The two buttons sit beside the row's
          own button, not inside it: a button holding buttons cannot be
          reached or named by assistive technology. */}
      <div className="flex items-start gap-3 pr-3">
        <button
          className="flex min-w-0 flex-1 items-start gap-3 py-2 pl-3 text-left"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          {open ? (
            <ChevronDown size={14} className="mt-1 shrink-0 text-muted" />
          ) : (
            <ChevronRight size={14} className="mt-1 shrink-0 text-muted" />
          )}
          {/* No pull-request glyph here: every row on this tab is a pull
              request, so the icon repeated the heading rather than telling
              the rows apart. The chevron already carries the affordance. */}
          <span className="min-w-0 flex-1">
            <span className="flex flex-wrap items-center gap-2">
              <span className="truncate text-sm font-medium text-text">
                <span className="id-mono text-faint">!{pr.id}</span> {pr.title}
              </span>
              {pr.is_draft && (
                <span className="rounded-full bg-surface-2 px-2 py-0.5 text-[10px] font-medium text-muted">
                  <span className="label-trim">Draft</span>
                </span>
              )}
              {pr.has_conflicts && (
                <span className="rounded-full bg-warning/15 px-2 py-0.5 text-[10px] font-medium text-warning">
                  <span className="label-trim">Conflicts</span>
                </span>
              )}
              {/* Quiet when everything is settled, like the pipeline pill -
                  the pill exists to pick out rows that still need someone. */}
              {toResolve > 0 && (
                <span className="rounded-full bg-warning/15 px-2 py-0.5 text-[10px] font-medium text-warning">
                  <span className="label-trim">
                    {toResolve} comment{toResolve === 1 ? "" : "s"} to resolve
                  </span>
                </span>
              )}
              <PipelinePill state={buildState} />
            </span>
            <span className="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted">
              {/* Same repo-pill treatment as the board's PR chips. */}
              <span className="rounded-full bg-accent-soft px-1.5 py-0.5 text-[10px] font-medium text-accent">
                <span className="label-trim">{pr.repo}</span>
              </span>
              {showProject && pr.project && <ProjectChip project={pr.project} />}
              <span className="flex items-center gap-1">
                <GitBranch size={11} />
                {pr.source_branch} → {pr.target_branch}
              </span>
              <span>{pr.author}</span>
            </span>
          </span>
          {/* Reviewer pips: one dot per reviewer, tinted by vote. */}
          <span className="mt-1 flex shrink-0 items-center gap-1">
            {pr.reviewers.map((r, i) => {
              const d = voteDot(r.vote);
              return (
                <span
                  key={i}
                  className={cn("inline-block h-2 w-2 rounded-full", d.cls)}
                  title={`${r.display_name}: ${d.label}`}
                />
              );
            })}
          </span>
        </button>
        <button
          type="button"
          aria-label={`Open !${pr.id} in Azure DevOps`}
          title="Open in Azure DevOps"
          className="mt-2.5 shrink-0 rounded p-1 text-muted hover:text-accent"
          onClick={() => {
            openUrl(pr.web_url).catch(() => toast.error("Could not open the browser."));
          }}
        >
          <ExternalLink size={13} />
        </button>
        <button
          type="button"
          aria-label={`Copy link to !${pr.id}`}
          title="Copy link"
          className="mt-2.5 shrink-0 rounded p-1 text-muted hover:text-accent"
          onClick={() => {
            copyText(pr.web_url)
              .then(() => toast.success("Link copied."))
              .catch(() => toast.error("Could not copy to clipboard."));
          }}
        >
          <Copy size={13} />
        </button>
      </div>

      <Collapse open={open}>
        <div className="border-t border-border/60 px-9 py-2 text-xs">
          {/* Two columns once there's room, Azure DevOps' own layout: the
              description/threads/reviewers/pipeline stack on the left, work
              items as a side panel on the right. Below `lg` there isn't
              room for both, so it goes back to one stack, work items last -
              a squeezed two-column layout is worse than a stack on a
              narrow window. */}
          <div className="flex flex-col gap-4 lg:flex-row lg:items-start">
            <div className="min-w-0 flex-1 space-y-2">
              <PrDescription pr={pr} org={org} project={project} />
              {/* The review conversation, and the only write this panel
                  makes (resolving a thread). Lazy like the work items - one
                  more ADO call per PR, only for the row that was opened. */}
              <PrThreads
                org={org}
                project={project}
                repo={pr.repo}
                prId={pr.id}
                enabled={open}
                finalized={finalized}
              />
              <div className="space-y-1">
                {pr.reviewers.length === 0 && <p className="text-faint">No reviewers assigned.</p>}
                {pr.reviewers.map((r, i) => {
                  const d = voteDot(r.vote);
                  return (
                    <p key={i} className="flex items-center gap-2 text-muted">
                      <span className={cn("inline-block h-2 w-2 rounded-full", d.cls)} />
                      {r.display_name}
                      <span className="text-faint">— {d.label}</span>
                    </p>
                  );
                })}
              </div>
              {/* Pipeline: which builds ran for this PR and where they got
                  deployed. Best-effort - a PR with no pipeline just says so. */}
              <div className="space-y-1 pt-1">
                <div className="flex items-center gap-2">
                  <p className="font-semibold text-muted">Last Run Pipeline</p>
                  {(pipeline.data?.length ?? 0) > 0 && (
                    <button
                      className="ml-auto rounded border border-border px-2 py-0.5 text-[11px] text-muted transition-colors hover:border-border-strong hover:text-text"
                      onClick={() => setShowPipeline(true)}
                    >
                      <span className="label-trim">View history</span>
                    </button>
                  )}
                </div>
                {pipeline.isPending ? (
                  <Skeleton className="h-10" />
                ) : pipeline.isError ? (
                  // Show what Azure DevOps actually said - a bare "could not
                  // read" hid a 400 from a bad repositoryId for a whole release.
                  <p className="text-danger">{pipeline.error.message}</p>
                ) : (pipeline.data?.length ?? 0) === 0 ? (
                  <p className="text-faint">No builds found for this pull request.</p>
                ) : (
                  <BuildCard b={pipeline.data![0]} total={pipeline.data!.length} />
                )}
              </div>
              <div className="flex flex-wrap gap-x-3 text-faint">
                {created && <p>Created {created}</p>}
                {closed && <p>Closed {closed}</p>}
              </div>
            </div>
            {/* Related work items, rendered as DevOps-style chips (icon + id
                + title + state) from the PR's real linkage, not the
                description. No add/remove affordances: this panel never
                writes, and those are Azure DevOps' own UI's, not ours. */}
            {(workItems.data?.length ?? 0) > 0 && (
              <div className="w-full shrink-0 space-y-1 lg:w-64">
                <p className="font-semibold text-muted">Work items</p>
                <div className="space-y-1">
                  {workItems.data!.map((wi) => (
                    <WorkItemChip key={wi.id} wi={wi} />
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>
      </Collapse>

      {showPipeline && (
        <PipelineDialog
          prId={pr.id}
          prTitle={pr.title}
          repo={pr.repo}
          builds={pipeline.data ?? []}
          org={org}
          project={project}
          onClose={() => setShowPipeline(false)}
        />
      )}
    </div>
  );
}

function PrGroup({
  title,
  prs,
  emphasize = false,
  empty,
  error,
  org,
  project,
  allProjects,
  showProject = false,
  titleProject,
  focus = null,
  onFocusHandled,
}: {
  title: string;
  prs: PullRequest[];
  emphasize?: boolean;
  empty: string;
  /** Why this group could not load. Shown under the heading in place of
   * the list, so a failing group still says which one it is. */
  error?: string;
  org: string;
  /** The panel's project: every pull request's own while together. */
  project: string;
  allProjects: boolean;
  /** The panel lists more than one project: each row names its own. */
  showProject?: boolean;
  /** A repository section's project, named beside its heading. */
  titleProject?: string;
  focus?: PrFocus | null;
  onFocusHandled?: () => void;
}) {
  const buildStates = usePrBuildStates(org, project, prs, allProjects);
  return (
    <section className="space-y-2">
      <h2
        className={cn(
          "text-sm font-semibold",
          emphasize && prs.length > 0 ? "text-accent" : "text-muted",
        )}
      >
        {title}
        {prs.length > 0 && <span className="ml-2 text-xs font-normal text-faint">{prs.length}</span>}
        {titleProject && (
          <span className="ml-2 align-middle">
            <ProjectChip project={titleProject} />
          </span>
        )}
      </h2>
      {error && <p className="text-sm text-danger">{error}</p>}
      {prs.length === 0 ? (
        !error && (
          <p className="rounded-md border border-dashed border-border px-3 py-2 text-xs text-faint">
            {empty}
          </p>
        )
      ) : (
        <div className="space-y-1.5">
          {prs.map((pr) => (
            <PrRow
              key={`${pr.repo}-${pr.id}`}
              pr={pr}
              org={org}
              project={prProject(pr, project, allProjects)}
              showProject={showProject}
              buildState={buildStates.get(pr.id)}
              focused={focus != null && focus.repo === pr.repo && focus.id === pr.id}
              onFocused={onFocusHandled}
            />
          ))}
        </div>
      )}
    </section>
  );
}

/** The tracked repos for one org/project, with the pre-multi-select
 * single-repo key folded in so an existing choice keeps working. */
function readRepoIds(org: string, project: string): string[] {
  try {
    const raw = localStorage.getItem(`tcm-v2-pr-repos:${org}/${project}`);
    if (raw) {
      const arr = JSON.parse(raw);
      if (Array.isArray(arr)) return arr.filter((s) => typeof s === "string" && s);
    }
    const legacy = localStorage.getItem(`tcm-v2-pr-repo:${org}/${project}`);
    if (legacy) return [legacy];
  } catch {
    // session-only
  }
  return [];
}

/** The picker's first, non-repo row. A repo could in principle carry this
 * name too, but ADO repo names and this label colliding AND the user
 * needing both is not a case worth complicating the picker's shape for. */
const YOURS = "Your Pull Requests";

/** Copies what a person tracked in the home project into the keys the
 * projects-together panel uses (`<org>/*`), once. Nothing is moved: the home
 * project's keys stay exactly as they were, so switching the projects apart
 * finds them. The repositories come from `readRepoIds`, so a profile that
 * only has the old single-repository key (a raw id, not JSON, which a plain
 * key copy cannot carry) is carried over too. An existing combined key is
 * never overwritten, and the tour (sample data) copies nothing. */
function seedCombinedTracking(org: string, home: string): void {
  if (tourRunningSnapshot()) return;
  const reposKey = `tcm-v2-pr-repos:${org}/${scopeSegment(home, true)}`;
  try {
    if (localStorage.getItem(reposKey) === null) {
      const ids = readRepoIds(org, home);
      if (ids.length > 0) localStorage.setItem(reposKey, JSON.stringify(ids));
    }
  } catch {
    // unreadable storage -> nothing is copied
  }
  seedCombinedKey(`tcm-v2-pr-yours:${org}/*`, `tcm-v2-pr-yours:${org}/${home}`);
}

/** What the picker shows for a repository: its name, and its project too
 * when another listed repository has the same name (names are unique only
 * within a project). Only the label differs - ids are what is stored. */
function repoLabels(repos: RepoRef[], allProjects: boolean): Map<string, string> {
  const count = new Map<string, number>();
  for (const r of repos) count.set(r.name, (count.get(r.name) ?? 0) + 1);
  return new Map(
    repos.map((r) => [
      r.id,
      allProjects && r.project && (count.get(r.name) ?? 0) > 1 ? `${r.name} (${r.project})` : r.name,
    ]),
  );
}

export default function PrPanel({
  org,
  project,
  allProjects,
  focus = null,
  onFocusHandled,
}: {
  org: string;
  /** The project the panel stands for: the picked one, or the home project
   * while the projects show together (it then only fills in for what names
   * none, and seeds the combined choices). */
  project: string;
  /** The projects show together: every project's pull requests and repositories. */
  allProjects: boolean;
  /** A notification's handoff: the pull request to expand and ring. */
  focus?: PrFocus | null;
  onFocusHandled?: () => void;
}) {
  const qc = useQueryClient();
  // Together, tracked repositories and the toggle live under `<org>/*`,
  // copied once from the home project's.
  const seededFrom = useRef("");
  if (allProjects && seededFrom.current !== `${org}/${project}`) {
    seededFrom.current = `${org}/${project}`;
    seedCombinedTracking(org, project);
  }
  const segment = scopeSegment(project, allProjects);
  const repoKey = `tcm-v2-pr-repos:${org}/${segment}`;
  // "Your Pull Requests" is ON unless the user deselected it - the panel's
  // default view is your own PRs, with repositories opted into alongside.
  const yoursKey = `tcm-v2-pr-yours:${org}/${segment}`;
  const [showYours, setShowYoursRaw] = useState(() => localStorage.getItem(yoursKey) !== "off");
  const setShowYours = (on: boolean) => {
    setShowYoursRaw(on);
    try {
      localStorage.setItem(yoursKey, on ? "on" : "off");
    } catch {
      // session-only
    }
  };
  const [repoIds, setRepoIdsRaw] = useState<string[]>(() => readRepoIds(org, segment));
  // The seed above runs once, but repoKey changes the moment the user
  // switches org or project - and the previous project's repos stayed
  // selected, so the panel asked Azure DevOps for pull requests on repos
  // that are not in this project and showed the error it got back. Re-seed
  // from the key that is current. Adjusting state during render (rather
  // than in an effect) is what React prescribes here: it re-renders before
  // painting, so the wrong repos are never on screen or in a request.
  const seededFor = useRef(repoKey);
  if (seededFor.current !== repoKey) {
    seededFor.current = repoKey;
    setRepoIdsRaw(readRepoIds(org, segment));
    setShowYoursRaw(localStorage.getItem(yoursKey) !== "off");
  }
  const setRepoIds = (ids: string[]) => {
    setRepoIdsRaw(ids);
    try {
      localStorage.setItem(repoKey, JSON.stringify(ids));
    } catch {
      // session-only
    }
  };

  // Together: the organization's overview and repositories, each naming the
  // project it belongs to. Apart: the picked project's, as ever.
  const overview = useQuery<PrOverview | PrOverviewAll>({
    queryKey: allProjects ? ["pr-overview-all", org] : ["pr-overview", org, project],
    queryFn: () =>
      allProjects
        ? unwrap(commands.prOverviewAll(org))
        : unwrap(commands.prOverview(org, project)),
    enabled: allProjects ? Boolean(org) : Boolean(org && project),
    retry: false,
  });
  const repos = useQuery({
    queryKey: allProjects ? ["repos-all", org] : ["repos", org, project],
    queryFn: () =>
      allProjects ? unwrap(commands.listReposAll(org)) : unwrap(commands.listRepos(org, project)),
    enabled: allProjects ? Boolean(org) : Boolean(org && project),
    staleTime: 60 * 60_000,
  });
  // Projects a fan-out did not read are said, never dropped quietly.
  const coverage =
    allProjects && overview.data && "coverage" in overview.data ? overview.data.coverage : null;
  // Active vs completed on the chosen repo. Completed is a separate ADO
  // query (capped server-side), not a client filter.
  const statusKey = "tcm-v2-pr-status";
  const [prStatus, setPrStatusRaw] = useState<"active" | "completed">(() =>
    localStorage.getItem(statusKey) === "completed" ? "completed" : "active",
  );
  const setPrStatus = (s: "active" | "completed") => {
    setPrStatusRaw(s);
    try {
      localStorage.setItem(statusKey, s);
    } catch {
      // session-only
    }
  };
  // Completed: "Your pull requests" lists your most recently completed ones,
  // from every repository (and every project while together) - not only
  // the tracked ones. Asked only while that group is on screen.
  const showMyCompleted = showYours && prStatus === "completed";
  const myCompleted = useQuery({
    queryKey: allProjects ? ["my-completed-prs-all", org] : ["my-completed-prs", org, project],
    queryFn: () =>
      allProjects
        ? unwrap(commands.myCompletedPrsAll(org))
        : unwrap(commands.myCompletedPrs(org, project)),
    enabled: showMyCompleted && (allProjects ? Boolean(org) : Boolean(org && project)),
    // Completed history only ever gains newer entries.
    staleTime: 10 * 60_000,
    retry: false,
  });
  // A repository section drops any PR already shown in a group ABOVE it, so
  // a PR appears once. Only groups actually on screen count: with "Your
  // Pull Requests" deselected, your PRs must stay in the repo sections -
  // deduping against a hidden group would make them vanish entirely.
  const shownAbove = useMemo(() => {
    const ids = new Set<number>();
    if (prStatus === "active") {
      for (const pr of overview.data?.awaiting ?? []) ids.add(pr.id);
      if (showYours) for (const pr of overview.data?.mine ?? []) ids.add(pr.id);
    } else if (showYours) {
      for (const pr of myCompleted.data ?? []) ids.add(pr.id);
    }
    return ids;
  }, [overview.data, showYours, prStatus, myCompleted.data]);

  // Tracked repos render in the repo list's order, not click order - the
  // sections keep a stable arrangement however the selection was built.
  // Ids the project no longer has (a repo deleted, a stale import) simply
  // don't render; they stay in storage, harmless.
  // Memoised so the focus effect below is not restarted by every render
  // producing a fresh array.
  const trackedRepos = useMemo(
    () => (repos.data ?? []).filter((r) => repoIds.includes(r.id)),
    [repos.data, repoIds],
  );

  // Together, name the project beside each pull request and repository
  // section only when what is listed spans more than one - a single-project
  // panel stays as quiet as before. The sections' pull requests all belong
  // to their repository's project, so the tracked repositories stand for them.
  const showProject =
    allProjects &&
    spansProjects([
      ...(overview.data?.awaiting ?? []),
      ...(showYours && !showMyCompleted ? (overview.data?.mine ?? []) : []),
      ...(showMyCompleted ? (myCompleted.data ?? []) : []),
      ...trackedRepos,
    ]);

  // A notification named a pull request. A row claims it (expands, scrolls,
  // rings) - but only if a group on this page can hold it at all, and only
  // if that group's page is the one it is on. Both dead ends say so rather
  // than leaving the user looking at an unchanged list.
  const handledRef = useRef(onFocusHandled);
  handledRef.current = onFocusHandled;
  useEffect(() => {
    if (focus == null || !overview.isSuccess) return;
    // Judged once your completed ones are known, or one of them would be
    // sent to "track the repository" while it is still loading.
    if (showMyCompleted && myCompleted.isLoading) return;
    const holds = (list: PullRequest[]) =>
      list.some((p) => p.repo === focus.repo && p.id === focus.id);
    const isMine = holds(overview.data.mine);
    // Completed shows your completed group, not your active one: an
    // active PR of yours (the notifications name active ones) is one
    // toggle away, and a completed one in an untracked repo is listed.
    if (showMyCompleted && isMine) {
      toast.info(`PR #${focus.id} is still active. Switch to Active to see it.`);
      handledRef.current?.();
      return;
    }
    const couldHold =
      holds(overview.data.awaiting) ||
      (showYours && isMine) ||
      (showMyCompleted && holds(myCompleted.data ?? [])) ||
      // Together a repository is told apart by its project as well as its
      // name: two projects can each have a "web".
      trackedRepos.some(
        (r) =>
          r.name === focus.repo && (!allProjects || !focus.project || r.project === focus.project),
      );
    if (!couldHold) {
      // "Your Pull Requests" hidden is a different dead end than not
      // tracking the repo: the PR IS on this page's data, just not
      // rendered, so the fix is to flip the toggle, not track a repo.
      toast.info(
        !showYours && isMine
          ? `PR #${focus.id} is one of yours. Turn on Your Pull Requests to see it.`
          : `PR #${focus.id} is not listed here. Track the ${focus.repo} repository to see it.`,
      );
      handledRef.current?.();
      return;
    }
    // A tracked repo could hold it, but its pages are fetched a page at a
    // time: if no row has claimed the focus by now, it is behind "Load more".
    const timer = window.setTimeout(() => {
      toast.info(`PR #${focus.id} is not on this page.`);
      handledRef.current?.();
    }, 4000);
    return () => window.clearTimeout(timer);
  }, [
    focus,
    overview.isSuccess,
    overview.data,
    showYours,
    showMyCompleted,
    myCompleted.data,
    myCompleted.isLoading,
    trackedRepos,
    allProjects,
  ]);

  // A tick whose repository the fresh list no longer offers - disabled in
  // Azure DevOps, or gone from the project. It is not requested at all (it
  // never reaches trackedRepos) and the tick is left alone for the person
  // to remove. Only judged once the list has actually loaded: while it is
  // loading or failed, every saved repository would look missing.
  const missingRepoIds = useMemo(
    () => (repos.isSuccess ? repoIds.filter((id) => !repos.data.some((r) => r.id === id)) : []),
    [repos.isSuccess, repos.data, repoIds],
  );

  // Repo NAMES face the MultiSelect (they are what a person recognises,
  // and ADO keeps them unique within a project); ids face storage and the
  // API, which survive a repo being renamed. Together, a name another
  // listed repository shares carries its project too: `name (project)`.
  const labels = useMemo(() => repoLabels(repos.data ?? [], allProjects), [repos.data, allProjects]);
  const labelOf = (r: RepoRef) => labels.get(r.id) ?? r.name;
  const anyRepoFetching =
    useIsFetching({ queryKey: allProjects ? ["repo-prs", org] : ["repo-prs", org, project] }) > 0;

  return (
    // Pull requests are a list, so width costs nothing: the cap steps up
    // with the window and comes off entirely on a very wide one, rather
    // than stopping at 1024px and leaving half the screen black.
    <div className="max-w-3xl space-y-6 xl:max-w-5xl 2xl:max-w-none">
      <div className="flex items-center gap-2">
        <MultiSelect
          ariaLabel="Repositories"
          className="w-64"
          allLabel="Pick pull requests…"
          options={[YOURS, ...(repos.data ?? []).map(labelOf)]}
          selected={[...(showYours ? [YOURS] : []), ...trackedRepos.map(labelOf)]}
          checkedFirst
          onChange={(names) => {
            setShowYours(names.includes(YOURS));
            setRepoIds(
              (repos.data ?? []).filter((r) => names.includes(labelOf(r))).map((r) => r.id),
            );
          }}
        />
        {/* Which slice your own and the tracked repositories' groups show. */}
        <div className="flex rounded-md border border-border p-0.5">
          {(["active", "completed"] as const).map((s) => (
            <button
              key={s}
              className={cn(
                "rounded px-2 py-1 text-xs capitalize transition-colors",
                prStatus === s ? "bg-accent-soft text-accent" : "text-muted hover:text-text",
              )}
              aria-pressed={prStatus === s}
              onClick={() => setPrStatus(s)}
            >
              <span className="label-trim">{s}</span>
            </button>
          ))}
        </div>
        <button
          aria-label="Refresh pull requests"
          title="Refresh pull requests"
          className="rounded p-1.5 text-muted transition-colors hover:text-accent"
          onClick={() => {
            if (allProjects) {
              qc.invalidateQueries({ queryKey: ["pr-overview-all", org] });
              qc.invalidateQueries({ queryKey: ["repo-prs", org] });
              qc.invalidateQueries({ queryKey: ["my-completed-prs-all", org] });
            } else {
              qc.invalidateQueries({ queryKey: ["pr-overview", org, project] });
              qc.invalidateQueries({ queryKey: ["repo-prs", org, project] });
              qc.invalidateQueries({ queryKey: ["my-completed-prs", org, project] });
            }
          }}
        >
          <SpinHolder
            spinning={overview.isFetching || anyRepoFetching || myCompleted.isFetching}
            className="-m-px"
          >
            <RefreshCw size={14} />
          </SpinHolder>
        </button>
      </div>

      {overview.isError && <p className="text-sm text-danger">{overview.error.message}</p>}
      {coverage && coverage.shown < coverage.total && (
        <p className="text-xs text-muted">
          Showing pull requests from {coverage.shown} of {coverage.total} projects.
        </p>
      )}
      {overview.isLoading && (
        <div className="space-y-2">
          <Skeleton className="h-4 w-40" />
          <Skeleton className="h-14" />
          <Skeleton className="h-14" />
        </div>
      )}

      {overview.data && (
        <>
          <PrGroup
            title="Awaiting your review"
            prs={overview.data.awaiting}
            emphasize
            empty="Nothing waiting on you."
            org={org}
            project={project}
            allProjects={allProjects}
            showProject={showProject}
            focus={focus}
            onFocusHandled={onFocusHandled}
          />
          {showYours && !showMyCompleted && (
            <PrGroup
              title="Your pull requests"
              prs={overview.data.mine}
              empty="You have no active pull requests."
              org={org}
              project={project}
              allProjects={allProjects}
              showProject={showProject}
              focus={focus}
              onFocusHandled={onFocusHandled}
            />
          )}
          {showMyCompleted && (
            <PrGroup
              title="Your completed pull requests"
              prs={myCompleted.data ?? []}
              error={myCompleted.isError ? myCompleted.error.message : undefined}
              empty={
                myCompleted.isLoading ? "Loading…" : "You have no completed pull requests."
              }
              org={org}
              project={project}
              allProjects={allProjects}
              showProject={showProject}
              focus={focus}
              onFocusHandled={onFocusHandled}
            />
          )}
        </>
      )}

      {/* The list failing is said once, where the tracked sections would be:
          without it they just vanish. */}
      {repos.isError && <p className="text-sm text-danger">{repos.error.message}</p>}

      {missingRepoIds.length > 0 && (
        <div className="flex items-center gap-2 rounded-md border border-dashed border-border px-3 py-2 text-xs text-faint">
          {/* Only the ids are saved, so the names are not known here. */}
          <p className="min-w-0 flex-1">
            A repository you tracked is disabled in Azure DevOps, or no longer in this{" "}
            {allProjects ? "organization" : "project"}.
          </p>
          {/* A repository the list no longer offers has no tick to remove. */}
          <button
            type="button"
            className="inline-flex shrink-0 items-center gap-1 rounded border border-border px-2 py-1 text-xs font-medium text-muted transition-colors hover:text-accent [&_svg]:size-3.5"
            onClick={() => setRepoIds(repoIds.filter((id) => !missingRepoIds.includes(id)))}
          >
            <IconStopWatching aria-hidden />
            Stop tracking
          </button>
        </div>
      )}

      {trackedRepos.map((r) => (
        <RepoPrSection
          key={r.id}
          org={org}
          project={allProjects ? r.project || project : project}
          allProjects={allProjects}
          showProject={showProject}
          showRepoProject={allProjects && spansProjects(trackedRepos)}
          repoId={r.id}
          repoName={labelOf(r)}
          prStatus={prStatus}
          shownAbove={shownAbove}
          focus={focus}
          onFocusHandled={onFocusHandled}
        />
      ))}
    </div>
  );
}

/** One tracked repo's slice of the panel: its titled PR group, its own
 * error line, and its own pagination. A section per repo (rather than one
 * merged feed) keeps "Load more" honest - each repo pages independently
 * against its own skip count, and one repo's 400 does not blank the rest. */
function RepoPrSection({
  org,
  project,
  allProjects,
  showProject,
  showRepoProject,
  repoId,
  repoName,
  prStatus,
  shownAbove,
  focus = null,
  onFocusHandled,
}: {
  org: string;
  /** The repository's own project while together. */
  project: string;
  allProjects: boolean;
  /** The panel lists more than one project: each row names its own. */
  showProject: boolean;
  /** The tracked repositories span more than one project: name this one's. */
  showRepoProject: boolean;
  repoId: string;
  repoName: string;
  prStatus: "active" | "completed";
  shownAbove: Set<number>;
  focus?: PrFocus | null;
  onFocusHandled?: () => void;
}) {
  // One page at a time (PAGE mirrors Rust's PR_PAGE_SIZE); a full page
  // means there may be another behind it.
  const active = useInfiniteQuery({
    queryKey: ["repo-prs", org, project, repoId, prStatus],
    queryFn: ({ pageParam }) =>
      unwrap(commands.repoPullRequests(org, project, repoId, prStatus, pageParam)),
    initialPageParam: 0,
    getNextPageParam: (last, all) =>
      last.length === PR_PAGE ? all.reduce((n, p) => n + p.length, 0) : undefined,
    enabled: Boolean(org && project && repoId),
    // Completed history only ever gains newer entries - no need to refetch
    // the pages themselves for 10 minutes.
    staleTime: prStatus === "completed" ? 10 * 60_000 : 60_000,
    retry: false,
  });
  const fetched = useMemo(() => active.data?.pages.flat() ?? [], [active.data]);
  // `shownAbove` holds what the groups above list for this status: the
  // active ones, or your completed ones.
  const repoPrs = fetched.filter((pr) => !shownAbove.has(pr.id));

  return (
    <>
      <PrGroup
        title={`${prStatus === "active" ? "Active" : "Completed"} on ${repoName}`}
        prs={repoPrs}
        error={active.isError ? active.error.message : undefined}
        empty={
          active.isLoading
            ? "Loading…"
            : prStatus === "active"
              ? "No other active pull requests on this repository."
              : "No other completed pull requests on this repository."
        }
        org={org}
        project={project}
        allProjects={allProjects}
        showProject={showProject}
        titleProject={showRepoProject ? project : undefined}
        focus={focus}
        onFocusHandled={onFocusHandled}
      />
      {active.hasNextPage && (
        <div className="flex justify-center">
          <button
            className="rounded-md border border-border px-3 py-1.5 text-xs text-muted transition-colors hover:border-border-strong hover:text-text disabled:opacity-50"
            disabled={active.isFetchingNextPage}
            onClick={() => active.fetchNextPage()}
          >
            <span className="label-trim">{active.isFetchingNextPage ? "Loading" : "Load more"}</span>
          </button>
        </div>
      )}
    </>
  );
}
