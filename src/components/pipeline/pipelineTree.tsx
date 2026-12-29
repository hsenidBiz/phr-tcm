// The runs of a pull request as a tree: run, stage, job, step. A node's id
// is the build id and, for each level below it, the name and which of the
// same-named siblings it is ("901/Build#0/Job#0/Test#1"). Two runs of one
// pipeline, or two steps of one name, never collide, and a row a refresh
// inserts above does not move the others' ids.

import type { BuildJob, BuildStage, PrBuild, TimelineTask } from "../../bindings";
import { cn } from "../../lib/cn";
import { matchesQuery } from "../../lib/search";
import type { TreeNode } from "../ui/tree-view";
import { duration, isFailure, label } from "./status";

/** Each item with its part of the id. "/" separates the parts, so a name's
 * own slashes are escaped. */
function keyed<T extends { name: string }>(list: T[]): [string, T][] {
  const seen = new Map<string, number>();
  return list.map((item) => {
    const name = item.name.replace(/%/g, "%25").replace(/\//g, "%2F");
    const nth = seen.get(name) ?? 0;
    seen.set(name, nth + 1);
    return [`${name}#${nth}`, item];
  });
}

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
    keyed(b.stages).forEach(([si, st]) => {
      const jobs: TreeNode[] = [];
      keyed(st.jobs).forEach(([ji, j]) => {
        const jobId = `${run}/${si}/${ji}`;
        const steps: TreeNode[] = [];
        keyed(j.tasks).forEach(([ti, t]) => {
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
  const [si, ji, ti] = at;
  const find = <T extends { name: string }>(list: T[] | undefined, key: string) =>
    keyed(list ?? []).find(([k]) => k === key)?.[1];
  const stage = at.length > 0 ? find(build.stages, si) : undefined;
  const job = at.length > 1 ? find(stage?.jobs, ji) : undefined;
  const step = at.length > 2 ? find(job?.tasks, ti) : undefined;
  if ((at.length > 0 && !stage) || (at.length > 1 && !job) || (at.length > 2 && !step)) return null;
  return { build, stage, job, step };
}

/** A node's own id and the ids of the branches above it. */
export function withAncestors(id: string): string[] {
  const parts = id.split("/");
  return parts.map((_, i) => parts.slice(0, i + 1).join("/"));
}

/** Where the window opens: in the newest run that is failing or still going,
 * its first failed step with a log, else its running step, else the run. With
 * no such run, the newest one. */
export function firstPick(builds: PrBuild[]): string | null {
  const b = builds.find((x) => isFailure(x.result) || x.status !== "completed") ?? builds[0];
  if (!b) return null;
  const find = (wanted: (t: TimelineTask) => boolean) => {
    for (const [si, st] of keyed(b.stages)) {
      for (const [ji, j] of keyed(st.jobs)) {
        const hit = keyed(j.tasks).find(([, t]) => wanted(t));
        if (hit) return `${b.id}/${si}/${ji}/${hit[0]}`;
      }
    }
    return null;
  };
  return (
    find((t) => isFailure(t.result) && t.log_id > 0) ?? find((t) => t.state === "inProgress") ?? String(b.id)
  );
}
