// What the hover cards say: a work item, and a pull request.

import { useQuery } from "@tanstack/react-query";
import type { PrReviewer, PrWorkItem } from "../bindings";
import { cn } from "../lib/cn";
import { voteDot } from "../lib/voteDot";
import { workItemDetailQuery } from "../lib/workItemDetailQuery";

/** Type, number, full title and state from what the page already holds; the
 * assignee once it has been read. A failed read leaves it out. */
export function WorkItemPreview({ org, project, wi }: { org: string; project: string; wi: PrWorkItem }) {
  // By number, which is unique across the organization: the pull request's
  // project is only the way in, so this can never be another item.
  // Resting on it again within a minute reads nothing more.
  const detail = useQuery({ ...workItemDetailQuery(org, project, wi.id), staleTime: 60_000 });
  return (
    <div className="space-y-1">
      <p className="text-faint">
        {wi.work_item_type} <span className="id-mono">#{wi.id}</span>
      </p>
      <p className="break-words font-semibold">{wi.title}</p>
      <p className="flex items-center gap-1.5 text-muted">
        <span
          className="inline-block h-2 w-2 shrink-0 rounded-full bg-border-strong"
          // The process's own colour for the state, where it gave one.
          style={wi.state_color ? { backgroundColor: `#${wi.state_color}` } : undefined}
        />
        {wi.state}
      </p>
      {detail.data && !detail.isError && (
        <p className="text-muted">
          {detail.data.assigned_to ? `Assigned to ${detail.data.assigned_to}` : "Unassigned"}
        </p>
      )}
    </div>
  );
}

/** Nothing is read to show this. With no reviewers to hand it says nothing
 * about them: that is not the same as there being none. */
export function PrPreview({
  number,
  title,
  repo,
  status,
  reviewers,
}: {
  number: number;
  title: string;
  repo: string;
  /** "active" | "completed" | "abandoned". */
  status: string;
  reviewers?: PrReviewer[];
}) {
  return (
    <div className="space-y-1">
      <p className="break-words font-semibold">{title}</p>
      <p className="break-words text-muted">
        <span className="id-mono">!{number}</span> in {repo}
      </p>
      <p className={status === "active" ? "text-accent" : "text-muted"}>
        {status.charAt(0).toUpperCase() + status.slice(1)}
      </p>
      {reviewers && reviewers.length > 0 && (
        <div className="space-y-1 border-t border-border pt-1">
          <p className="font-semibold text-muted">Reviewers</p>
          {reviewers.map((r, i) => {
            const d = voteDot(r.vote);
            return (
              <p key={i} className="flex items-start gap-2 text-muted">
                <span className={cn("mt-1 inline-block h-2 w-2 shrink-0 rounded-full", d.cls)} />
                <span className="min-w-0 break-words">
                  {r.display_name} <span className="text-faint">— {d.label}</span>
                </span>
              </p>
            );
          })}
        </div>
      )}
    </div>
  );
}
