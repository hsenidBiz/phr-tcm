// Adapted from affectUI (https://github.com/flohoeller/affectui), MIT, Copyright (c) 2026 Florian Höller (adfects).
//
// Panes side by side or stacked with a line between them that can be
// dragged. Sizes are in percent. The line is a real separator: arrow keys
// move it (Shift: twice as far), Home and End go to the limits, and a
// double-click puts it back where it started.
//
// A resize re-renders the group, the panes and the lines, but not what the
// panes hold: their children are the caller's own elements, unchanged.

import {
  Children,
  createContext,
  isValidElement,
  useContext,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
} from "react";
import { cn } from "../../lib/cn";

export type Limits = { min: number; max: number };

/** Moves the line after pane `at` by `delta` percent (positive: toward the
 * end), taking from one neighbour what it gives the other, inside both
 * panes' limits. */
export function shiftPanes(sizes: number[], limits: Limits[], at: number, delta: number): number[] {
  const low = Math.max(limits[at].min - sizes[at], sizes[at + 1] - limits[at + 1].max);
  const high = Math.min(limits[at].max - sizes[at], sizes[at + 1] - limits[at + 1].min);
  if (low > high) return sizes;
  const d = Math.min(high, Math.max(low, delta));
  if (d === 0) return sizes;
  const next = sizes.slice();
  next[at] += d;
  next[at + 1] -= d;
  return next;
}

type Group = {
  direction: "horizontal" | "vertical";
  sizes: number[];
  limits: Limits[];
  initial: number[];
  resize: (from: number[], at: number, delta: number) => void;
};

const GroupContext = createContext<Group | null>(null);
/** A pane's own place, or for a line the place of the pane before it. */
const SlotContext = createContext(0);

const KEY_STEP = 5;

export function ResizablePanelGroup({
  direction = "horizontal",
  onLayout,
  className,
  children,
}: {
  direction?: "horizontal" | "vertical";
  /** Every pane's size in percent, after the person resizes. */
  onLayout?: (sizes: number[]) => void;
  className?: string;
  children: ReactNode;
}) {
  const parts = Children.toArray(children).filter(isValidElement);
  const panes = parts.filter((c) => c.type === ResizablePanel).map((c) => c.props as PanelProps);
  const given = panes.reduce((sum, p) => sum + (p.defaultSize ?? 0), 0);
  const open = panes.filter((p) => p.defaultSize === undefined).length;
  const initial = panes.map((p) => p.defaultSize ?? Math.max(0, 100 - given) / open);
  const limits = panes.map((p) => ({ min: p.minSize ?? 0, max: p.maxSize ?? 100 }));
  const [moved, setMoved] = useState<number[] | null>(null);
  const sizes = moved && moved.length === panes.length ? moved : initial;

  const group: Group = {
    direction,
    sizes,
    limits,
    initial,
    resize: (from, at, delta) => {
      const next = shiftPanes(from, limits, at, delta);
      if (next.every((s, i) => Math.abs(s - sizes[i]) < 0.01)) return;
      setMoved(next);
      onLayout?.(next.map((s) => Math.round(s * 100) / 100));
    },
  };

  let pane = -1;
  return (
    <GroupContext.Provider value={group}>
      <div className={cn("flex min-h-0 min-w-0", direction === "vertical" && "flex-col", className)}>
        {parts.map((child) => {
          if (child.type === ResizablePanel) pane += 1;
          return (
            <SlotContext.Provider key={child.key} value={pane}>
              {child}
            </SlotContext.Provider>
          );
        })}
      </div>
    </GroupContext.Provider>
  );
}

type PanelProps = {
  defaultSize?: number;
  minSize?: number;
  maxSize?: number;
  className?: string;
  children: ReactNode;
};

export function ResizablePanel({ className, children }: PanelProps) {
  const group = useContext(GroupContext);
  const slot = useContext(SlotContext);
  return (
    <div
      data-panel=""
      className={cn("min-h-0 min-w-0", className)}
      style={{ flex: `${group?.sizes[slot] ?? 1} 1 0px` }}
    >
      {children}
    </div>
  );
}

export function ResizableHandle({ "aria-label": ariaLabel }: { "aria-label": string }) {
  const group = useContext(GroupContext);
  const at = useContext(SlotContext);
  const drag = useRef<{ pos: number; px: number; sizes: number[] } | null>(null);
  const [dragging, setDragging] = useState(false);
  if (!group) return null;
  const horizontal = group.direction === "horizontal";
  const position = (e: PointerEvent) => (horizontal ? e.clientX : e.clientY);

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    const box = e.currentTarget.parentElement?.getBoundingClientRect();
    if (e.button !== 0 || !box) return;
    e.preventDefault();
    e.currentTarget.focus({ preventScroll: true });
    e.currentTarget.setPointerCapture?.(e.pointerId);
    drag.current = { pos: position(e), px: Math.max(1, horizontal ? box.width : box.height), sizes: group.sizes };
    setDragging(true);
  };
  const onPointerMove = (e: PointerEvent) => {
    const d = drag.current;
    if (d) group.resize(d.sizes, at, ((position(e) - d.pos) / d.px) * 100);
  };
  const release = () => {
    drag.current = null;
    setDragging(false);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const step = KEY_STEP * (e.shiftKey ? 2 : 1);
    const back = horizontal ? "ArrowLeft" : "ArrowUp";
    const forward = horizontal ? "ArrowRight" : "ArrowDown";
    let delta: number;
    if (e.key === back) delta = -step;
    else if (e.key === forward) delta = step;
    else if (e.key === "Home") delta = group.limits[at].min - group.sizes[at];
    else if (e.key === "End") delta = group.limits[at].max - group.sizes[at];
    else return;
    e.preventDefault();
    group.resize(group.sizes, at, delta);
  };

  return (
    <div
      role="separator"
      tabIndex={0}
      aria-label={ariaLabel}
      // Panes side by side are split by an upright line.
      aria-orientation={horizontal ? "vertical" : "horizontal"}
      aria-valuenow={Math.round(group.sizes[at])}
      aria-valuemin={Math.round(group.limits[at].min)}
      aria-valuemax={Math.round(group.limits[at].max)}
      data-dragging={dragging || undefined}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={release}
      onPointerCancel={release}
      onLostPointerCapture={release}
      onDoubleClick={() => group.resize(group.sizes, at, group.initial[at] - group.sizes[at])}
      onKeyDown={onKeyDown}
      className={cn(
        "relative shrink-0 touch-none bg-border outline-none transition-colors motion-reduce:transition-none",
        "hover:bg-border-strong focus-visible:bg-accent data-[dragging]:bg-accent",
        // A wider strip to take hold of than the line that is drawn.
        "after:absolute after:content-['']",
        horizontal
          ? "w-px cursor-col-resize after:-left-1.5 after:-right-1.5 after:inset-y-0"
          : "h-px cursor-row-resize after:-bottom-1.5 after:-top-1.5 after:inset-x-0",
      )}
    />
  );
}
