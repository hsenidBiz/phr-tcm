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

function JourneyCardView({
  node,
  top,
  lit,
  dim,
  faded,
  openQuestions,
  onBadge,
  onActive,
  onSelect,
  onReveal,
}: Props) {
  const kind = JOURNEY_KINDS[node.kind];
  const Glyph = kind.Icon;
  const badges = badgesOf(node);
  const chips = badges.length + (node.existing !== null ? 1 : 0) > 0;
  const shape = kind.shape;
  const diamond = shape === "diamond";
  const notes = notesTitle(node);
  const noteId = `jn${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const [showNotes, setShowNotes] = useState(false);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (
      e.key !== "Enter" ||
      e.target !== e.currentTarget ||
      badges.length === 0
    )
      return;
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
      title={notes || (diamond || chips ? node.label : undefined)}
      style={{
        left: node.x ?? 0,
        top,
        width: node.w ?? undefined,
        height: node.h ?? undefined,
        opacity: faded ? 0.25 : undefined,
      }}
      className={cn(
        "absolute outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-surface data-[dim]:opacity-40",
        shape === "pill" ? "rounded-full" : "rounded-md",
      )}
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
          shape === "pill" && "rounded-full px-4",
          // A clipped face loses its CSS border: the outline is drawn beside it (below) instead.
          shape === "diamond" &&
            "relative rounded-none border-transparent [clip-path:polygon(50%_0,100%_50%,50%_100%,0_50%)]",
          // Hover's quieter cue: an accent border and a tint. Focus keeps the ring.
          lit && "border-accent bg-accent-soft",
        )}
      >
        {/* A diamond's content sits in its inscribed rectangle (half the width and height, centred), so no corner cuts it. */}
        <div
          data-content=""
          className={cn(
            diamond
              ? "absolute left-1/4 top-1/4 flex h-1/2 w-1/2 flex-col items-center justify-center gap-0.5 overflow-hidden text-center"
              : "contents",
          )}
        >
          <span
            className={cn(
              "flex gap-1.5",
              diamond
                ? "max-w-full items-center justify-center"
                : "items-start",
            )}
          >
            {Glyph && (
              <Glyph
                aria-hidden
                className={cn("size-3.5 shrink-0", !diamond && "mt-0.5")}
              />
            )}
            <span className="line-clamp-2 min-w-0 font-medium">
              {node.label}
            </span>
          </span>
        </div>
      </div>
      {/* The chips straddle the card's top-left edge, outside the clipped face, so nothing cuts them and they stay clickable. The row clips its own overflow, so 3px of padding keeps the chips' focus outline and halo inside the clip; the offsets are 3px less so the chips sit where they would without it. */}
      {chips && (
        <span className="absolute -top-[11px] left-[3px] z-[1] flex max-w-[calc(100%-0.375rem+6px)] items-center gap-1 overflow-hidden p-[3px]">
          {node.existing !== null && (
            <span className="rounded-full bg-muted px-1.5 ring-2 ring-surface text-[10px] font-semibold leading-4 text-on-status">
              <span className="label-trim">Existing</span>
            </span>
          )}
          {badges.map((b) => (
            <BadgeChip
              key={b.kind === "uac" ? `u:${b.label}` : `q:${b.q}`}
              badge={b}
              openQuestions={openQuestions}
              onBadge={onBadge}
            />
          ))}
        </span>
      )}
      {diamond && (
        <svg
          aria-hidden
          data-outline=""
          viewBox="0 0 100 100"
          preserveAspectRatio="none"
          className={cn(
            "pointer-events-none absolute inset-0 size-full overflow-visible",
            lit ? "text-accent" : kind.edge,
          )}
        >
          <polygon
            points="50,0 100,50 50,100 0,50"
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
        className="shrink-0 whitespace-nowrap rounded-full bg-accent px-1.5 ring-2 ring-surface focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-text text-[10px] font-semibold leading-4 text-on-accent"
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
      className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full bg-warning px-1.5 ring-2 ring-surface focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-text text-[10px] font-semibold leading-4 text-on-status"
      onClick={(e) => {
        e.stopPropagation();
        onBadge(badge);
      }}
    >
      {open && (
        <span aria-hidden data-open-dot="" className="size-1.5 rounded-full bg-on-status" />
      )}
      <span className="label-trim">{`Q${badge.q}`}</span>
    </button>
  );
}

const JourneyCard = memo(JourneyCardView);
export default JourneyCard;
