// The lane bands behind the map: an alternating tint, the lane's number and
// title, and the button that folds it to its title row. A lane with no usable
// size is skipped, never drawn broken.
import { memo } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { IconFoldLane, IconUnfoldLane } from "../../../lib/actionIcons";
import { cn } from "../../../lib/cn";
import { shiftY, type Band } from "./journeyModel";

type Props = {
  geometry: JourneyGeometry;
  bands: readonly Band[];
  folded: ReadonlySet<number>;
  onToggleLane: (index: number) => void;
  /** Keyboard focus reached a fold button: bring its lane's title row into view. */
  onReveal: (index: number) => void;
};

/** True when focus came from the keyboard (a mouse press never counts). */
function keyboardFocus(el: EventTarget): boolean {
  try {
    return (el as Element).matches(":focus-visible");
  } catch {
    return false;
  }
}

const size = (n: number | null): n is number => n !== null && Number.isFinite(n);

function JourneyLanesView({ geometry, bands, folded, onToggleLane, onReveal }: Props) {
  return (
    <>
      {geometry.lanes.map((lane, index) => {
        if (!size(lane.x) || !size(lane.y) || !size(lane.w) || !size(lane.h) || lane.w <= 0 || lane.h <= 0) return null;
        const top = shiftY(lane.y, bands);
        const bottom = shiftY(lane.y + lane.h, bands);
        const isFolded = folded.has(index);
        const name = `${isFolded ? "Unfold" : "Fold"} lane ${lane.number}: ${lane.title}`;
        const Glyph = isFolded ? IconUnfoldLane : IconFoldLane;
        return (
          <div
            key={index}
            data-lane={index}
            className={cn("absolute border-y border-border", index % 2 === 0 ? "bg-surface-2/60" : "bg-surface")}
            style={{ left: lane.x, top, width: lane.w, height: Math.max(bottom - top, 0) }}
          >
            <div className="flex items-center gap-2 px-6 py-2 text-xs font-medium text-muted">
              <button
                type="button"
                aria-expanded={!isFolded}
                aria-label={name}
                title={name}
                className="inline-flex size-5 items-center justify-center rounded text-muted hover:bg-surface-2 hover:text-text"
                onFocus={(e) => { if (keyboardFocus(e.currentTarget)) onReveal(index); }}
                onClick={() => onToggleLane(index)}
              >
                <Glyph aria-hidden className="size-3.5" />
              </button>
              <span className="tabular-nums">{lane.number}</span>
              <span className="min-w-0 truncate">{lane.title}</span>
            </div>
          </div>
        );
      })}
    </>
  );
}

const JourneyLanes = memo(JourneyLanesView);
export default JourneyLanes;
