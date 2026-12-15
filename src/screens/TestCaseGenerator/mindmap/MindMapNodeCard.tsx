// One node of the mind map (root, functional layer or test scenario): a
// positioned box with its fold button (an eye) on the right edge. A click on
// the box pins its branch lit. Memoised, so a hover
// elsewhere on a 300-case map redraws only the boxes whose lit state changed.
// The label is React text, never markup.
import { memo } from "react";
import type { KeyboardEvent } from "react";
import { IconHideBranch, IconShowBranch } from "../../../lib/actionIcons";
import { cn } from "../../../lib/cn";
import { keyboardFocus } from "./keyboardFocus";
import type { PlacedNode } from "./mindMapModel";
import { casesLine } from "./mindMapText";
import { boxHeight, nodeTone } from "./mindMapTones";

type Props = {
  node: PlacedNode;
  /** The root's second line, e.g. "12 test cases". */
  sub?: string;
  lit: boolean;
  faded: boolean;
  /** This box's branch is pinned lit by a click. */
  pinned: boolean;
  onActive: (id: string, on: boolean) => void;
  onPin: (id: string) => void;
  onToggle: (id: string) => void;
  onReveal: (id: string) => void;
  /** Focus entered (`true`) or left this box or its button. */
  onFocusId: (id: string, on: boolean, visible?: boolean) => void;
};

function NodeCardView({ node, sub, lit, faded, pinned, onActive, onPin, onToggle, onReveal, onFocusId }: Props) {
  const h = boxHeight(node.depth);
  const root = node.depth === 0;
  const Glyph = node.folded ? IconShowBranch : IconHideBranch;
  const verb = node.folded ? "Unfold" : "Fold";
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!node.foldable || e.target !== e.currentTarget || (e.key !== "Enter" && e.key !== " ")) return;
    e.preventDefault();
    onToggle(node.id);
  };
  return (
    <div
      role="group"
      tabIndex={0}
      data-node={node.id}
      data-lit={lit ? "" : undefined}
      data-faded={faded ? "" : undefined}
      data-pinned={pinned ? "" : undefined}
      aria-label={root ? `${node.label}, ${sub ?? ""}`.replace(/, $/, "") : node.label}
      style={{ left: node.x, top: node.cy - h / 2, width: node.w, height: h, opacity: faded ? 0.25 : undefined }}
      className={cn(
        "absolute cursor-pointer outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-surface",
        root ? "rounded-[22px]" : "rounded-md",
        pinned && "ring-2 ring-accent",
      )}
      onClick={(e) => {
        // The fold button folds; anywhere else on the box pins the branch.
        if ((e.target as Element).closest("button")) return;
        onPin(node.id);
      }}
      onMouseEnter={() => onActive(node.id, true)}
      onMouseLeave={() => onActive(node.id, false)}
      onFocus={(e) => {
        onFocusId(node.id, true, keyboardFocus(e.target));
        if (keyboardFocus(e.target)) onReveal(node.id);
      }}
      onBlur={(e) => {
        if (e.currentTarget.isConnected) onFocusId(node.id, false);
      }}
      onKeyDown={onKeyDown}
    >
      <div
        className={cn(
          "flex size-full flex-col items-center justify-center overflow-hidden px-2",
          root ? "rounded-[22px]" : "rounded-md",
          nodeTone(node.depth),
          node.foldable && "pr-7",
        )}
      >
        <span
          title={node.label}
          className={cn("max-w-full truncate font-semibold", root ? "text-[15px] font-bold" : node.depth === 1 ? "text-[13px]" : "text-xs")}
        >
          {node.label}
        </span>
        {root && sub && <span className="text-[11px] opacity-70">{sub}</span>}
      </div>
      {node.foldable && (
        <button
          type="button"
          aria-expanded={!node.folded}
          aria-label={`${verb} ${node.label}`}
          title={`${verb} ${node.label}`}
          className="absolute right-1 top-1/2 inline-flex size-5 -translate-y-1/2 items-center justify-center rounded text-muted hover:bg-surface hover:text-text"
          onClick={() => onToggle(node.id)}
        >
          <Glyph aria-hidden className="size-3.5" />
        </button>
      )}
      {node.folded && (
        <span
          style={{ left: node.w + 24 }}
          className="absolute top-1/2 -translate-y-1/2 whitespace-nowrap text-xs text-muted"
        >
          {casesLine(node.count)}
        </span>
      )}
    </div>
  );
}

export default memo(NodeCardView);
