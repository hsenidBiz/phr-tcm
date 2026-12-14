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
            className={cn(
              "absolute rounded-lg border",
              index % 2 === 0 ? "border-info/30 bg-info/5" : "border-success/30 bg-success/5",
            )}
            style={{ left: lane.x + 4, top: top + 3, width: Math.max(lane.w - 8, 0), height: Math.max(bottom - top - 6, 0) }}
          >
            <div className="flex items-center gap-2 px-5 py-2 text-xs font-bold text-text">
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
              <span data-lane-number="" className="inline-flex size-5 shrink-0 items-center justify-center rounded-full bg-text text-[11px] font-bold tabular-nums leading-none text-surface">{lane.number}</span>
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
