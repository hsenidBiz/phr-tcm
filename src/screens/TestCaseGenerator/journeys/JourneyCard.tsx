// One journey step: a positioned card. Memoised, so a hover elsewhere on a
// 300-step map redraws only the cards whose lit state changed. The label is
// React text; notes and the "existing" reference are the card's title only.
import { memo, useId, useState } from "react";
import type { KeyboardEvent } from "react";
import type { JourneyNode } from "../../../bindings";
import { cn } from "../../../lib/cn";
import { JOURNEY_KINDS } from "./journeyKinds";
import { badgesOf, notesTitle, type Badge } from "./journeyModel";

type Props = {
  node: JourneyNode;
  /** Top after the folded rows are taken out. */
  top: number;
  lit: boolean;
  dim: boolean;
  /** Another step is selected and this one is not on its route. */
  faded: boolean;
  openQuestions: ReadonlySet<number>;
  onBadge: (b: Badge) => void;
  /** Hover or focus began (`true`) or ended (`false`) on this step. */
  onActive: (id: string, on: boolean) => void;
  /** A click on the card (never on a badge): select it, or clear it when it already is. */
  onSelect: (id: string) => void;
  /** Focus: bring the card into view. */
  onReveal: (id: string) => void;
};

/** True when focus came from the keyboard (a mouse press never counts). */
function keyboardFocus(el: EventTarget): boolean {
  try {
    return (el as Element).matches(":focus-visible");
  } catch {
    return false;
  }
}

function JourneyCardView({ node, top, lit, dim, faded, openQuestions, onBadge, onActive, onSelect, onReveal }: Props) {
  const kind = JOURNEY_KINDS[node.kind];
  const Glyph = kind.Icon;
  const badges = badgesOf(node);
  const shape = kind.shape;
  const outlined = shape === "diamond" || shape === "manual-input";
  const notes = notesTitle(node);
  const noteId = `jn${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const [showNotes, setShowNotes] = useState(false);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Enter" || e.target !== e.currentTarget || badges.length === 0) return;
    e.preventDefault();
    onBadge(badges[0]);
  };
  return (
    // The focusable box is never clipped, so its focus ring always shows; only the face is cut to a diamond.
    <div
      role="group"
      tabIndex={0}
      data-step={node.id}
      data-kind={node.kind}
      data-shape={shape}
      data-lit={lit ? "" : undefined}
      data-dim={dim ? "" : undefined}
      data-faded={faded ? "" : undefined}
      aria-label={`${kind.word}: ${node.label}`}
      aria-describedby={notes && showNotes ? noteId : undefined}
      title={notes}
      style={{ left: node.x ?? 0, top, width: node.w ?? undefined, height: node.h ?? undefined, opacity: faded ? 0.25 : undefined }}
      className={cn("absolute outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-surface data-[dim]:opacity-40", shape === "terminator" ? "rounded-full" : "rounded-md")}
      onClick={() => {
        if (!dim) onSelect(node.id);
      }}
      onMouseEnter={() => onActive(node.id, true)}
      onMouseLeave={() => onActive(node.id, false)}
      onFocus={(e) => {
        onActive(node.id, true);
        if (!keyboardFocus(e.target)) return;
        onReveal(node.id);
        if (e.target === e.currentTarget) setShowNotes(true);
      }}
      onBlur={() => {
        onActive(node.id, false);
        setShowNotes(false);
      }}
      onKeyDown={onKeyDown}
    >
      <div
        data-face=""
        className={cn(
          "flex size-full flex-col justify-center gap-1 overflow-hidden rounded-md border px-3 py-1.5 text-xs text-text",
          kind.tone,
          node.existing !== null && "border-dashed",
          shape === "process" && "rounded-none",
          shape === "terminator" && "rounded-full px-4",
          // A clipped face loses its CSS border: the outline is drawn beside it (below) instead.
          shape === "manual-input" && "rounded-none border-transparent pt-[18%] [clip-path:polygon(0_30%,100%_0,100%_100%,0_100%)]",
          shape === "diamond" && "rounded-none border-transparent px-[18%] [clip-path:polygon(50%_0,100%_50%,50%_100%,0_50%)]",
          // Hover's quieter cue: an accent border and a tint. Focus keeps the ring.
          lit && "border-accent bg-accent-soft",
        )}
      >
        <span className="flex items-start gap-1.5">
          <Glyph aria-hidden className="mt-0.5 size-3.5 shrink-0" />
          <span className="line-clamp-2 min-w-0 font-medium">{node.label}</span>
        </span>
        {(badges.length > 0 || node.existing !== null) && (
          <span className="flex flex-wrap items-center gap-1">
            {node.existing !== null && (
              <span className="rounded-full border border-border px-1.5 text-[10px] text-faint">
                <span className="label-trim">Existing</span>
              </span>
            )}
            {badges.map((b) => (
              <BadgeChip key={b.kind === "uac" ? `u:${b.label}` : `q:${b.q}`} badge={b} openQuestions={openQuestions} onBadge={onBadge} />
            ))}
          </span>
        )}
      </div>
      {outlined && (
        <svg
          aria-hidden
          data-outline=""
          viewBox="0 0 100 100"
          preserveAspectRatio="none"
          className={cn("pointer-events-none absolute inset-0 size-full overflow-visible", lit ? "text-accent" : kind.edge)}
        >
          <polygon
            points={shape === "diamond" ? "50,0 100,50 50,100 0,50" : "0,30 100,0 100,100 0,100"}
            fill="none"
            stroke="currentColor"
            strokeWidth={1}
            strokeLinejoin="round"
            strokeDasharray={node.existing !== null ? "4 3" : undefined}
            vectorEffect="non-scaling-stroke"
          />
        </svg>
      )}
      {notes && showNotes && (
        <span
          id={noteId}
          role="tooltip"
          className="absolute left-full top-0 z-10 ml-2 w-56 rounded-md border border-border bg-surface p-2 text-xs text-text shadow-md"
        >
          {notes}
        </span>
      )}
    </div>
  );
}

function BadgeChip({
  badge,
  openQuestions,
  onBadge,
}: {
  badge: Badge;
  openQuestions: ReadonlySet<number>;
  onBadge: (b: Badge) => void;
}) {
  if (badge.kind === "uac") {
    return (
      <button
        type="button"
        aria-label={`Open ${badge.label} in the documents`}
        className="rounded-full bg-accent-soft px-1.5 text-[10px] text-accent"
        onClick={(e) => {
        e.stopPropagation();
        onBadge(badge);
      }}
      >
        <span className="label-trim">{badge.text}</span>
      </button>
    );
  }
  const open = badge.num !== null && openQuestions.has(badge.num);
  return (
    <button
      type="button"
      aria-label={`Show Q${badge.q} in the answers${open ? " (open)" : ""}`}
      className="inline-flex items-center gap-1 rounded-full bg-warning/15 px-1.5 text-[10px] text-warning"
      onClick={(e) => {
        e.stopPropagation();
        onBadge(badge);
      }}
    >
      {open && <span aria-hidden className="size-1.5 rounded-full bg-warning" />}
      <span className="label-trim">{`Q${badge.q}`}</span>
    </button>
  );
}

const JourneyCard = memo(JourneyCardView);
export default JourneyCard;
