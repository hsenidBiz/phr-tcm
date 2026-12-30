// The side of an opened pull request: the work items it is linked to, then
// who reviews it and how they voted. As in Azure DevOps it stays in view
// while the description and comments scroll past.

import { openUrl } from "@tauri-apps/plugin-opener";
import { Bug } from "lucide-react";
import type { PrReviewer, PrWorkItem } from "../bindings";
import { cn } from "../lib/cn";
import { toast } from "../lib/toast";
import { voteDot } from "../lib/voteDot";
import { WorkItemPreview } from "./previews";
import { HoverCard } from "./ui/hovercard";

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
 * title, and a state dot. Opens the work item in the browser; resting on it
 * previews it. */
function WorkItemChip({ org, project, wi }: { org: string; project: string; wi: PrWorkItem }) {
  const color = wiTypeColor[wi.work_item_type] ?? "#9ca3af";
  // items-start, not center: the title wraps to as many lines as it
  // needs (the side column is 16rem, and "Participants - ..." told the
  // reader nothing), while the icon, id and state pin to the first line
  // like a DevOps chip. mt-px keeps the small marks on the text's
  // baseline once the row is taller than one line.
  return (
    <HoverCard content={<WorkItemPreview org={org} project={project} wi={wi} />}>
      <button
        className="flex w-full items-start gap-2 rounded-md border border-border bg-surface px-2.5 py-1.5 text-left transition-colors hover:border-border-strong hover:bg-surface-2"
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
    </HoverCard>
  );
}

export default function PrSide({
  org,
  project,
  reviewers,
  workItems,
  failed,
}: {
  org: string;
  /** The pull request's project. */
  project: string;
  reviewers: PrReviewer[];
  /** Undefined until they are read. */
  workItems: PrWorkItem[] | undefined;
  /** The read failed. */
  failed: boolean;
}) {
  return (
    // Its own scroll when it is taller than the window: a stuck column's
    // end could not be reached otherwise. The padding, taken back by the
    // margin, keeps that from cutting the focus ring of a work item.
    <div className="w-full shrink-0 space-y-3 lg:sticky lg:top-2 lg:max-h-[calc(100vh-8rem)] lg:-mx-1 lg:w-[16.5rem] lg:overflow-y-auto lg:px-1">
      {/* From the PR's real linkage, not the description. No add/remove
          affordances: this panel never writes those. The heading is there
          from the start, so the reviewers below hardly move when the items
          arrive. */}
      <div className="space-y-1">
        <p className="font-semibold text-muted">Work items</p>
        {workItems === undefined ? (
          <p className="text-faint">{failed ? "The work items could not be read." : "Loading work items…"}</p>
        ) : (
          workItems.length === 0 && <p className="text-faint">No work items linked.</p>
        )}
        {workItems?.map((wi) => <WorkItemChip key={wi.id} org={org} project={project} wi={wi} />)}
      </div>
      <div className="space-y-1">
        <p className="font-semibold text-muted">Reviewers</p>
        {reviewers.length === 0 && <p className="text-faint">No reviewers assigned.</p>}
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
    </div>
  );
}
