// One test case of the mind map: the row with its id, title, priority and ADO
// boxes, the tag pills to its right, the kind word on its branch line and the
// case's own UAC chip. Memoised like the node boxes. All text is React text.
import { memo } from "react";
import { cn } from "../../../lib/cn";
import { keyboardFocus } from "./keyboardFocus";
import MindMapChip from "./MindMapChip";
import type { PlacedCase } from "./mindMapModel";
import { uacText } from "./mindMapText";
import { toneOfKind } from "./mindMapTones";

/** The visible box is 22 high; the hover area is the whole 28 pitch, so rows touch and no gap clears a hover. */
const ROW_H = 22;
const HIT_H = 28;

type Props = {
  placed: PlacedCase;
  width: number;
  /** Where the trunk meets this case's own line: the kind word starts just right of it. */
  trunkX: number;
  lit: boolean;
  faded: boolean;
  /** This case's path is pinned lit by a click. */
  pinned: boolean;
  onActive: (id: string, on: boolean) => void;
  onPin: (id: string) => void;
  onReveal: (id: string) => void;
  onFocusId: (id: string, on: boolean, visible?: boolean) => void;
};

function CaseRowView({ placed, width, trunkX, lit, faded, pinned, onActive, onPin, onReveal, onFocusId }: Props) {
  const c = placed.case;
  const tone = toneOfKind(c.kind);
  const solid = c.priority === "1";
  return (
    <div
      role="group"
      tabIndex={0}
      data-case={placed.id}
      data-lit={lit ? "" : undefined}
      data-faded={faded ? "" : undefined}
      data-pinned={pinned ? "" : undefined}
      aria-label={`${tone.word ? `${tone.word} test case` : "Test case"} ${c.id}: ${c.title}`}
      style={{ left: placed.x, top: placed.cy - HIT_H / 2, width, height: HIT_H, opacity: faded ? 0.25 : undefined }}
      className="group absolute flex cursor-pointer items-center outline-none"
      onClick={() => onPin(placed.id)}
      onMouseEnter={() => onActive(placed.id, true)}
      onMouseLeave={() => onActive(placed.id, false)}
      onFocus={(e) => {
        onFocusId(placed.id, true, keyboardFocus(e.target));
        if (keyboardFocus(e.target)) onReveal(placed.id);
      }}
      onBlur={(e) => {
        if (e.currentTarget.isConnected) onFocusId(placed.id, false);
      }}
    >
      {tone.word && (
        <span
          style={{ left: trunkX + 8 - placed.x, top: -2, lineHeight: "14px" }}
          className={cn("pointer-events-none absolute whitespace-nowrap text-[11px] font-bold", tone.ink)}
        >
          {tone.word}
        </span>
      )}
      {c.uac.length > 0 && <MindMapChip text={uacText(c.uac)} className="right-full top-1/2 mr-2.5 -translate-y-1/2" />}
      <div style={{ height: ROW_H }} className={cn("flex w-full items-center gap-2 rounded-md border px-2.5 text-xs text-text group-focus-visible:ring-2 group-focus-visible:ring-accent group-focus-visible:ring-offset-2 group-focus-visible:ring-offset-surface", tone.face, pinned && "ring-2 ring-accent")}>
        <span title={c.id} className="w-14 shrink-0 truncate font-mono text-[11px] font-bold">{c.id}</span>
        <span title={c.title} className="min-w-0 flex-1 truncate">{c.title}</span>
        <span
          className={cn(
            "w-[26px] shrink-0 rounded border border-text text-center font-mono text-[10px] font-bold leading-4",
            solid ? "bg-text text-surface" : "bg-surface text-text",
          )}
        >
          <span className="label-trim">{`P${c.priority}`}</span>
        </span>
        {c.ado !== null && c.ado !== "" ? (
          <span className="w-[78px] shrink-0 truncate rounded bg-text px-1 text-center font-mono text-[10px] font-bold leading-4 text-surface">
            <span className="label-trim">{`ADO ${c.ado}`}</span>
          </span>
        ) : (
          <span className="w-[78px] shrink-0 rounded border border-dashed border-border-strong bg-surface px-1 text-center font-mono text-[10px] leading-4 text-muted">
            <span className="label-trim">ADO ID</span>
          </span>
        )}
      </div>
      {c.tags.length > 0 && (
        <span className="pointer-events-none absolute left-full top-1/2 ml-2 flex -translate-y-1/2 gap-1 whitespace-nowrap">
          {c.tags.map((t, i) => (
            <span key={`${i}-${t}`} className="rounded-full border border-border-strong bg-surface px-1.5 text-[10px] font-semibold leading-4 text-muted">
              <span className="label-trim">{t}</span>
            </span>
          ))}
        </span>
      )}
    </div>
  );
}

export default memo(CaseRowView);
