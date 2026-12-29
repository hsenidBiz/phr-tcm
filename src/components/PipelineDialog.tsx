// Pipeline history for one pull request, in one window: a tree of runs,
// stages, jobs and steps on the left, and what is picked on the right.
//
// The PR row shows only the latest run; this is where you dig, with a search
// box and a failures-only filter for the case this exists to serve: "it went
// red, where?".

import { useState, useSyncExternalStore } from "react";
import type { PrBuild } from "../bindings";
import { IconCancel } from "../lib/actionIcons";
import { cn } from "../lib/cn";
import { LogPane } from "./pipeline/LogPane";
import { firstPick, pickedNode, pipelineTree, withAncestors, type Picked } from "./pipeline/pipelineTree";
import { RunDetail } from "./pipeline/RunDetail";
import { failurePath, furthest, isRunning } from "./pipeline/status";
import { StepIssues } from "./pipeline/StepIssues";
import { Modal } from "./ui/modal";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "./ui/resizable";
import { SearchInput } from "./ui/search-input";
import { TreeView } from "./ui/tree-view";

export { duration, failurePath, label, tone } from "./pipeline/status";

export const SPLIT_KEY = "tcm-v2-pipeline-split";
const SPLIT = { initial: 32, min: 20, max: 60 };
/** The run list's height when the sides are stacked; not remembered. */
const STACKED = 40;

/** The remembered width of the run list, if it is one the divider allows. */
function storedSplit(): number {
  const n = Number(localStorage.getItem(SPLIT_KEY));
  return n >= SPLIT.min && n <= SPLIT.max ? n : SPLIT.initial;
}

const NARROW = "(max-width: 759px)";
const watchNarrow = (changed: () => void) => {
  const query = window.matchMedia?.(NARROW);
  query?.addEventListener("change", changed);
  return () => query?.removeEventListener("change", changed);
};
const isNarrow = () => window.matchMedia?.(NARROW).matches ?? false;

function Detail({ picked, org, project }: { picked: Picked | null; org: string; project: string }) {
  if (!picked) return <p className="p-4 text-sm text-faint">Pick a run or a step.</p>;
  const { build, job, step } = picked;
  if (!step || !job) return <RunDetail picked={picked} />;
  const title = `${job.name} › ${step.name}`;
  return (
    <div className="flex h-full min-h-0 flex-col">
      {step.log_id > 0 ? (
        <LogPane
          key={`${build.id}/${step.log_id}`}
          org={org}
          project={project}
          buildId={build.id}
          title={title}
          logId={step.log_id}
          live={isRunning(step.state)}
          finished={step.state === "completed"}
        />
      ) : (
        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto p-4">
          <h3 className="break-words text-sm font-semibold text-text">{title}</h3>
          <p className="text-sm text-faint">This step has no log.</p>
        </div>
      )}
      <StepIssues step={step} />
    </div>
  );
}

/** The window's two sides. Holds what a refresh of the builds must keep:
 * the picked node, the open branches and the search. */
function History({ builds, org, project }: { builds: PrBuild[]; org: string; project: string }) {
  const [query, setQuery] = useState("");
  const [failuresOnly, setFailuresOnly] = useState(false);
  const [picked, setPicked] = useState(() => firstPick(builds));
  const [open, setOpen] = useState(() => (picked ? withAncestors(picked) : []));
  // While filtering, what matched is open unless the person closes it.
  const [closed, setClosed] = useState<string[]>([]);
  const [split] = useState(storedSplit);
  const narrow = useSyncExternalStore(watchNarrow, isNarrow);

  const filtering = failuresOnly || query.trim() !== "";
  const tree = pipelineTree(builds, query, failuresOnly);
  const anyFailures = builds.some((b) => failurePath(b) !== "");

  return (
    <ResizablePanelGroup
      direction={narrow ? "vertical" : "horizontal"}
      onLayout={(sizes) => {
        // Stacked heights are never written over the side-by-side width.
        if (narrow) return;
        try {
          localStorage.setItem(SPLIT_KEY, String(sizes[0]));
        } catch {
          // session-only
        }
      }}
      className="flex-1"
    >
      <ResizablePanel
        defaultSize={narrow ? STACKED : split}
        resetSize={narrow ? STACKED : SPLIT.initial}
        minSize={SPLIT.min}
        maxSize={SPLIT.max}
        className="flex flex-col"
      >
        <div className="flex flex-wrap items-center gap-2 border-b border-border px-3 py-2">
          <SearchInput
            aria-label="Search stages and steps"
            placeholder="Search stages, jobs and steps…"
            className="min-w-40 flex-1"
            value={query}
            onChange={(value) => {
              setQuery(value);
              setClosed([]);
            }}
          />
          <button
            aria-pressed={failuresOnly}
            disabled={!anyFailures}
            title={anyFailures ? "Show only failed steps" : "Nothing failed in these runs"}
            className={cn(
              "rounded border px-2 py-1 text-xs transition-colors disabled:cursor-not-allowed disabled:opacity-40 motion-reduce:transition-none",
              failuresOnly
                ? "border-danger/40 bg-danger/15 text-danger"
                : "border-border text-muted hover:text-text",
            )}
            onClick={() => {
              setFailuresOnly((f) => !f);
              setClosed([]);
            }}
          >
            <span className="label-trim">Failures only</span>
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-2">
          {!tree.matched && (
            <p className="px-2 py-1 text-xs text-faint">
              {failuresOnly ? "No failures in these runs." : "Nothing matches that search."}
            </p>
          )}
          <TreeView
            aria-label="Pipeline runs"
            items={tree.items}
            selected={picked}
            expanded={filtering ? tree.branches.filter((id) => !closed.includes(id)) : open}
            onExpandedChange={(next) =>
              filtering ? setClosed(tree.branches.filter((id) => !next.includes(id))) : setOpen(next)
            }
            onSelect={(id) => {
              setPicked(id);
              // Still in view once a search is cleared.
              setOpen((was) => [...new Set([...was, ...withAncestors(id).slice(0, -1)])]);
            }}
          />
        </div>
      </ResizablePanel>
      <ResizableHandle aria-label="Resize the run list" />
      <ResizablePanel className="flex flex-col">
        <Detail key={picked} picked={pickedNode(builds, picked)} org={org} project={project} />
      </ResizablePanel>
    </ResizablePanelGroup>
  );
}

export default function PipelineDialog({
  prId,
  prTitle,
  repo,
  builds,
  org,
  project,
  onClose,
}: {
  prId: number;
  prTitle: string;
  repo: string;
  builds: PrBuild[];
  org: string;
  project: string;
  onClose: () => void;
}) {
  return (
    // No max width: build logs have long lines, and the useful width is
    // however much the window has.
    <Modal onClose={onClose} label="Pipeline history" className="flex h-[88vh] w-[94vw] flex-col">
      <header className="flex items-start gap-3 border-b border-border px-4 py-3">
        <div className="min-w-0 flex-1">
          <h2 className="break-words text-sm font-semibold text-text">
            <span className="id-mono text-faint">!{prId}</span> {prTitle}
          </h2>
          <p className="mt-0.5 text-xs text-muted">
            {repo} · {builds.length} run{builds.length === 1 ? "" : "s"} · {furthest(builds)}
          </p>
        </div>
        <button
          aria-label="Close pipeline history"
          className="rounded p-1 text-muted hover:text-text"
          onClick={onClose}
        >
          <IconCancel aria-hidden="true" className="h-4 w-4" />
        </button>
      </header>
      {builds.length === 0 ? (
        <p className="p-4 text-sm text-faint">No builds found for this pull request.</p>
      ) : (
        <History builds={builds} org={org} project={project} />
      )}
    </Modal>
  );
}
