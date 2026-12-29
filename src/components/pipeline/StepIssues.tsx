// What Azure DevOps reported about a picked step, under its log: the reason,
// without reading the log for it.

import type { StepIssue, TimelineTask } from "../../bindings";
import { IconStepIssue, IconWarning } from "../../lib/actionIcons";
import { cn } from "../../lib/cn";

const LOOK = {
  error: { row: "bg-danger/10 text-danger", Icon: IconStepIssue, spoken: "Error: " },
  warning: { row: "bg-warning/10 text-warning", Icon: IconWarning, spoken: "Warning: " },
  // Saved before the kind was kept, so neither colour would be honest.
  "": { row: "bg-surface-2 text-text", Icon: IconStepIssue, spoken: "" },
};

const counted = (n: number, word: string) => (n > 0 ? `${n} ${word}${n === 1 ? "" : "s"}` : "");

/** A closed pull request's saved history can hold issues as plain text. */
const read = (issue: StepIssue | string) =>
  typeof issue === "string" ? { kind: "" as const, message: issue } : { ...issue, kind: issue.kind as "error" | "warning" };

export function StepIssues({ step }: { step: TimelineTask }) {
  const issues = (step.issues as (StepIssue | string)[]).map(read);
  if (issues.length === 0) return null;
  const errors = step.error_count ?? 0;
  const warnings = step.warning_count ?? 0;
  const total = Math.max(errors + warnings, issues.length);
  const count = [counted(errors, "error"), counted(warnings, "warning")].filter(Boolean).join(", ");
  return (
    <section aria-label="Issues in this step" className="flex max-h-[45%] shrink-0 flex-col border-t border-border">
      <header className="flex shrink-0 flex-wrap items-baseline gap-x-2 px-3 pt-2">
        <h4 className="text-xs font-semibold text-text">Issues in this step</h4>
        <span className="text-xs text-muted">{count || total}</span>
        {total > issues.length && (
          <span className="text-[11px] text-faint">Showing the first {issues.length}{step.log_id > 0 && "; the rest are in the log"}</span>
        )}
      </header>
      <ul className="max-h-40 min-h-0 space-y-1 overflow-y-auto p-2">
        {issues.map(({ kind, message }, i) => {
          const { row, Icon, spoken } = LOOK[kind];
          return (
            <li key={i} className={cn("flex items-start gap-1 rounded px-1.5 py-1 text-[11px]", row)}>
              <Icon aria-hidden="true" className="mt-0.5 h-3 w-3 shrink-0" />
              <span className="min-w-0 break-words">
                {spoken && <span className="sr-only">{spoken}</span>}
                <span>{message}</span>
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
