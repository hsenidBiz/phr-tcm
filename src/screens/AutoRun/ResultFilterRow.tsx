// The row of result filters above a list of cases (Run review) or runs
// (Past runs): All, Passed, Failed, Blocked, Not run - one pressed at a
// time, All by default, each with how many it would show. One component,
// so the two lists filter the same way. `ResultToggleRow` is its multi-select
// sibling for the Auto Test case list: no All, any number pressed, none
// pressed meaning no filter. `SuspectedDefectToggle` is one more pill of the
// same kind for that list: only the cases an assistant marked as a
// suspected application defect. `HasScriptToggle` is another: only the
// cases that already have an Auto Test script.
//
// Every button is a pill at body text size, outlined in its result's colour
// with its count in a badge, and filled with that colour while pressed. The
// accessible name stays "Failed (2)": the badge is a look, not new words.

import { cn } from "../../lib/cn";
import { RESULT_BUCKETS, type LastResult, type ResultBucket, type ResultFilter } from "./verdicts";

/** Each filter's colours: outlined at rest, filled while pressed, and the
 * count badge's tint at rest. Tokens only, the ones `bucketTone` uses. */
type PillName = ResultFilter | "Suspected defects" | "Has a script" | "Case changed";

const PILL_TONE: Record<PillName, { rest: string; on: string; badge: string }> = {
  All: { rest: "border-accent/60 text-accent", on: "border-accent bg-accent text-on-accent", badge: "bg-accent/15" },
  Passed: { rest: "border-success/60 text-success", on: "border-success bg-success text-on-status", badge: "bg-success/15" },
  Failed: { rest: "border-danger/60 text-danger", on: "border-danger bg-danger text-on-status", badge: "bg-danger/15" },
  Blocked: { rest: "border-warning/60 text-warning", on: "border-warning bg-warning text-on-status", badge: "bg-warning/15" },
  "Not run": { rest: "border-border-strong text-muted", on: "border-muted bg-muted text-on-status", badge: "bg-surface-2" },
  // A failure of a case marked Flaky: warning-toned, like its badge.
  Flaky: { rest: "border-warning/60 text-warning", on: "border-warning bg-warning text-on-status", badge: "bg-warning/15" },
  // The case row's Suspected defect badge is warning-toned; the pill matches it.
  "Suspected defects": { rest: "border-warning/60 text-warning", on: "border-warning bg-warning text-on-status", badge: "bg-warning/15" },
  // Warning-toned, like the case row's Case changed badge.
  "Case changed": { rest: "border-warning/60 text-warning", on: "border-warning bg-warning text-on-status", badge: "bg-warning/15" },
  // Not a result: the screen's own accent, like All.
  "Has a script": { rest: "border-accent/60 text-accent", on: "border-accent bg-accent text-on-accent", badge: "bg-accent/15" },
};

/** One pill: the filter's name, then its count in a badge when known. */
function Pill({
  filter,
  on,
  count,
  disabled = false,
  title,
  onClick,
}: {
  filter: PillName;
  on: boolean;
  count?: number;
  disabled?: boolean;
  title?: string;
  onClick: () => void;
}) {
  const tone = PILL_TONE[filter];
  return (
    <button
      type="button"
      aria-pressed={on}
      aria-label={count === undefined ? filter : `${filter} (${count})`}
      title={title}
      disabled={disabled}
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-sm font-medium transition-colors",
        on ? tone.on : cn(tone.rest, "bg-surface hover:bg-surface-2"),
        disabled && "pointer-events-none opacity-50",
      )}
      onClick={onClick}
    >
      <span className="label-trim">{filter}</span>
      {count !== undefined && (
        <span
          aria-hidden
          className={cn(
            "min-w-5 rounded-full px-1.5 text-center text-xs font-semibold",
            on ? "bg-on-status/20" : tone.badge,
          )}
        >
          <span className="label-trim">{count}</span>
        </span>
      )}
    </button>
  );
}

export default function ResultFilterRow({
  value,
  onChange,
  total,
  counts,
  flaky = 0,
  titleFor,
}: {
  value: ResultFilter;
  onChange: (f: ResultFilter) => void;
  /** What All shows. */
  total: number;
  /** What each bucket shows. */
  counts: Record<ResultBucket, number>;
  /** What Flaky shows: the failures of cases marked Flaky, which the Failed
   * count leaves out. The button appears while there is one, and while it
   * is pressed so it can always be let go of. */
  flaky?: number;
  /** A tooltip per button, when the counts are not of what the list shows
   * one-to-one (Past runs counts runs, not cases). */
  titleFor?: (f: ResultFilter) => string;
}) {
  const options: ResultFilter[] = ["All", ...RESULT_BUCKETS, ...(flaky > 0 || value === "Flaky" ? (["Flaky"] as const) : [])];
  return (
    <div role="group" aria-label="Filter by result" className="flex flex-wrap gap-1.5">
      {options.map((f) => (
        <Pill
          key={f}
          filter={f}
          on={value === f}
          count={f === "All" ? total : f === "Flaky" ? flaky : counts[f]}
          title={titleFor?.(f)}
          onClick={() => onChange(f)}
        />
      ))}
    </div>
  );
}

/** Several result buckets pressed at once. Each button is a toggle; the row
 * never says "All" - nothing pressed is every case. */
export function ResultToggleRow({
  label,
  pressed,
  onToggle,
  counts,
  disabled = false,
}: {
  /** The group's accessible name. */
  label: string;
  pressed: ReadonlySet<LastResult>;
  onToggle: (b: LastResult) => void;
  /** Left out while the numbers are not known yet: the buttons name just
   * the bucket. `Flaky`, when there is one, is a bucket of its own: the
   * failures of cases marked Flaky, which `Failed` leaves out. */
  counts?: Record<LastResult, number>;
  disabled?: boolean;
}) {
  return (
    <div role="group" aria-label={label} className="flex flex-wrap gap-1.5">
      {[...RESULT_BUCKETS, ...(counts?.Flaky || pressed.has("Flaky") ? (["Flaky"] as const) : [])].map((b) => (
        <Pill
          key={b}
          filter={b}
          on={pressed.has(b)}
          count={counts?.[b]}
          disabled={disabled}
          onClick={() => onToggle(b)}
        />
      ))}
    </div>
  );
}

/** Only the cases an assistant marked as a suspected application defect.
 * Works with the result pills: a case shows when it passes both. */
export function SuspectedDefectToggle({
  on,
  count,
  disabled = false,
  onToggle,
}: {
  on: boolean;
  count?: number;
  disabled?: boolean;
  onToggle: () => void;
}) {
  return (
    <Pill
      filter="Suspected defects"
      on={on}
      count={count}
      disabled={disabled}
      title="Only the cases marked as a suspected application defect"
      onClick={onToggle}
    />
  );
}

/** Only the scripted cases whose test case changed since the script was
 * written. Works with the other pills. */
export function CaseChangedToggle({ on, count, onToggle }: { on: boolean; count: number; onToggle: () => void }) {
  return (
    <Pill
      filter="Case changed"
      on={on}
      count={count}
      title="Only the cases whose test case changed after the script was written"
      onClick={onToggle}
    />
  );
}

/** Only the cases that already have an Auto Test script. Works with the
 * other pills: a case shows when it passes all of them. */
export function HasScriptToggle({
  on,
  count,
  onToggle,
}: {
  on: boolean;
  /** Left out until every case's script has been read. */
  count?: number;
  onToggle: () => void;
}) {
  return (
    <Pill
      filter="Has a script"
      on={on}
      count={count}
      title="Only the cases that already have an Auto Test script"
      onClick={onToggle}
    />
  );
}
