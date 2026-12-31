// What the two Syncs (./Sync and ./NewSync) and the Export dialog share: the
// export environment refusal and how a saved time reads.

import { Hint } from "./parts";

/** How Rust's refusal to export or sync outside the export environment
 * begins (`environments::not_export_env`). It is the reason Sync is closed,
 * not something that failed. */
export const EXPORT_REFUSAL = "Export and Sync run only in ";

export function ExportClosed({ why, label = "Why Sync is closed" }: { why: string; label?: string }) {
  return (
    <div
      role="note"
      aria-label={label}
      className="rounded-lg border border-dashed border-border bg-surface px-4 py-6 text-center"
    >
      <p className="text-sm text-text">{why}</p>
      <Hint className="mt-1">
        Use the export environment line above to change which environment exports; that change is made only here.
      </Hint>
    </div>
  );
}

/** A UTC stamp as a local date and time; anything unreadable as it is. */
export function localTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
}
