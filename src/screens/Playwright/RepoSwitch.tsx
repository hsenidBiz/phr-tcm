// The header's choice between the two repos, shown only with a folder of each.

import type { RepoKind } from "../../bindings";
import { cn } from "../../lib/cn";

const KINDS: [RepoKind, string][] = [
  ["Current", "Current repo"],
  ["New", "New repo"],
];

export default function RepoSwitch({
  shown,
  disabled,
  describedBy,
  onShow,
}: {
  shown: RepoKind;
  /** A run or an accounts command is going. */
  disabled: boolean;
  /** The element that says why it is disabled. */
  describedBy?: string;
  onShow: (kind: RepoKind) => void;
}) {
  return (
    <div role="group" aria-label="Repository" className="flex rounded-md border border-border p-0.5">
      {KINDS.map(([kind, name]) => (
        <button
          key={kind}
          type="button"
          aria-pressed={shown === kind}
          disabled={disabled}
          aria-describedby={describedBy}
          title={disabled ? "Wait for what is going to finish before switching repos" : undefined}
          className={cn(
            "rounded px-2 py-1 text-xs transition-colors disabled:opacity-50",
            shown === kind ? "bg-accent-soft text-accent" : "text-muted hover:text-text",
          )}
          onClick={() => {
            if (kind !== shown) onShow(kind);
          }}
        >
          <span className="label-trim">{name}</span>
        </button>
      ))}
    </div>
  );
}
