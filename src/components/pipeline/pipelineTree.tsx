// The runs of a pull request as a tree: run, stage, job, step. A node's id
// is the build id and the places below it ("901/0/1/2"), so two runs of one
// pipeline, or two steps of one name, never collide.

import type { BuildJob, BuildStage, PrBuild, TimelineTask } from "../../bindings";
import { cn } from "../../lib/cn";
import { matchesQuery } from "../../lib/search";
import type { TreeNode } from "../ui/tree-view";
import { duration, isFailure, label } from "./status";

function Dot({ state, result }: { state: string; result: string }) {
  const s = result || state;
  return (
    <span
      className={cn(
        "inline-block h-2 w-2 shrink-0 rounded-full",
        s === "succeeded"
          ? "bg-success"
          : isFailure(s)
            ? "bg-danger"
            : s === "inProgress"
              ? "animate-pulse bg-accent motion-reduce:animate-none"
              : "bg-border-strong",
      )}
    />
  );
}

function node(
  id: string,
  name: string,
  item: { state: string; result: string; started: string; finished: string },
  children?: TreeNode[],
): TreeNode {
  return {
    id,
    label: name,
    icon: <Dot state={item.state} result={item.result} />,
    // The dot's colour, in words.
    meta: (
      <>
        <span className="sr-only">{label(item.result || item.state)} </span>
        {duration(item.started, item.finished)}
      </>
    ),
    tone: isFailure(item.result) ? "danger" : undefined,
    children: children && children.length > 0 ? children : undefined,
  };
}

/** The tree, narrowed by the search box and Failures only. Every run stays;
 * `matched` is false when a filter left nothing under any of them. */
export function pipelineTree(builds: PrBuild[], query: string, failuresOnly: boolean) {
  const filtering = failuresOnly || query.trim() !== "";
  const hit = (name: string) => matchesQuery([name], query);
  const branches: string[] = [];
  let matched = !filtering;

  const items = builds.map((b) => {
    const run = String(b.id);
    const stages: TreeNode[] = [];
    b.stages.forEach((st, si) => {
      const jobs: TreeNode[] = [];
      st.jobs.forEach((j, ji) => {
        const jobId = `${run}/${si}/${ji}`;
        const steps: TreeNode[] = [];
        j.tasks.forEach((t, ti) => {
          const keep =
            (!failuresOnly || isFailure(t.result)) && (hit(t.name) || hit(j.name) || hit(st.name));
          if (keep) steps.push(node(`${jobId}/${ti}`, t.name, t));
        });
        const jobMatches = (!failuresOnly || isFailure(j.result)) && hit(j.name);
        if (!filtering || steps.length > 0 || jobMatches) jobs.push(node(jobId, j.name, j, steps));
      });
      const stageMatches = (!failuresOnly || isFailure(st.result)) && hit(st.name);
      if (!filtering || jobs.length > 0 || stageMatches) {
        stages.push(node(`${run}/${si}`, st.name, st, jobs));
      }
    });
    if (stages.length > 0) matched = true;
    return node(
      run,
      `${b.name} ${b.number}`,
      { state: b.status, result: b.result, started: b.started, finished: b.finished },
      stages,
    );
  });

  const collect = (list: TreeNode[]) => {
    for (const n of list) {
      if (!n.children) continue;
      branches.push(n.id);
      collect(n.children);
    }
  };
  collect(items);
  return { items, branches, matched };
}

export type Picked = { build: PrBuild; stage?: BuildStage; job?: BuildJob; step?: TimelineTask };

/** What an id points at, or null when a refresh took it away. */
export function pickedNode(builds: PrBuild[], id: string | null): Picked | null {
  if (!id) return null;
  const [run, ...at] = id.split("/");
  const build = builds.find((b) => String(b.id) === run);
  if (!build) return null;
  const [si, ji, ti] = at.map(Number);
  const stage = at.length > 0 ? build.stages[si] : undefined;
  const job = at.length > 1 ? stage?.jobs[ji] : undefined;
  const step = at.length > 2 ? job?.tasks[ti] : undefined;
  if ((at.length > 0 && !stage) || (at.length > 1 && !job) || (at.length > 2 && !step)) return null;
  return { build, stage, job, step };
}

/** A node's own id and the ids of the branches above it. */
export function withAncestors(id: string): string[] {
  const parts = id.split("/");
  return parts.map((_, i) => parts.slice(0, i + 1).join("/"));
}

/** Where the window opens: the first failed step with a log, else the step
 * running now, else the newest run. */
export function firstPick(builds: PrBuild[]): string | null {
  const find = (wanted: (t: TimelineTask) => boolean) => {
    for (const b of builds) {
      for (const [si, st] of b.stages.entries()) {
        for (const [ji, j] of st.jobs.entries()) {
          const ti = j.tasks.findIndex(wanted);
          if (ti >= 0) return `${b.id}/${si}/${ji}/${ti}`;
        }
      }
    }
    return null;
  };
  return (
    find((t) => isFailure(t.result) && t.log_id > 0) ??
    find((t) => t.state === "inProgress") ??
    (builds[0] ? String(builds[0].id) : null)
  );
}
