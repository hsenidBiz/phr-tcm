// A short preview that opens beside what it describes, modelled on a hover
// card: it opens when the pointer rests on the trigger (or the keyboard
// reaches it), stays while the pointer moves into it, and holds nothing you
// have to press - everything in it is also on the page the trigger opens.
// Only one is open at a time.
//
// It never opens on touch. The content is only mounted while the card is
// open, so a read it makes happens then and not before.
//
// The trigger takes `title=""`: it has no tooltip of its own, and must not
// show the one of whatever it sits in over the card.

import {
  cloneElement,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type DOMAttributes,
  type FocusEvent,
  type PointerEvent,
  type ReactElement,
  type ReactNode,
  type SyntheticEvent,
} from "react";
import { createPortal } from "react-dom";

/** How long the pointer rests on the trigger before the card opens. */
const OPEN_DELAY_MS = 600;
/** How long the pointer may be between the trigger and the card. */
const GRACE_MS = 180;
const OFFSET = 6;
const MARGIN = 8;

type Phase = "idle" | "waiting" | "open";

/** Closes the card that is open now, if any. */
let closeOpen: (() => void) | null = null;

/** Whether the trigger has left the window, or the part of a scrolling
 * parent that shows. */
function outOfView(el: Element): boolean {
  const t = el.getBoundingClientRect();
  const off = (b: { top: number; bottom: number; left: number; right: number }) =>
    t.bottom < b.top || t.top > b.bottom || t.right < b.left || t.left > b.right;
  if (off({ top: 0, left: 0, bottom: window.innerHeight, right: window.innerWidth })) return true;
  for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
    const s = getComputedStyle(p);
    if (/auto|scroll|hidden/.test(`${s.overflow} ${s.overflowX} ${s.overflowY}`) && off(p.getBoundingClientRect())) {
      return true;
    }
  }
  return false;
}

/** The card is a React child of whatever holds the trigger, so without this
 * a click in it would open the board card or fold the pull request row. */
const stop = (e: SyntheticEvent) => e.stopPropagation();

function keyboardFocus(el: Element): boolean {
  try {
    return el.matches(":focus-visible");
  } catch {
    return true;
  }
}

export function HoverCard({
  content,
  children,
}: {
  content: ReactNode;
  /** One element that takes pointer and focus handlers. */
  children: ReactElement<DOMAttributes<HTMLElement> & { title?: string; "aria-describedby"?: string }>;
}) {
  const id = useId();
  const [phase, setPhase] = useState<Phase>("idle");
  const [pos, setPos] = useState<{ style: CSSProperties; origin: string } | null>(null);
  const anchor = useRef<HTMLElement | null>(null);
  const card = useRef<HTMLDivElement>(null);
  const closing = useRef<number | undefined>(undefined);
  /** The keyboard opened it, so the pointer and scrolling do not close it. */
  const byFocus = useRef(false);
  /** The window took the focus away; the next focus is only its return. */
  const returning = useRef(false);
  const placing = useRef<() => void>(() => {});

  const stay = () => window.clearTimeout(closing.current);
  const close = () => {
    stay();
    setPhase("idle");
    setPos(null);
  };
  const leave = () => {
    stay();
    if (phase === "open" && byFocus.current) return;
    // One still waiting is dropped at once; an open one gives the pointer
    // time to reach it.
    if (phase === "open") closing.current = window.setTimeout(close, GRACE_MS);
    else close();
  };
  useEffect(() => stay, []);

  useEffect(() => {
    if (phase !== "waiting") return;
    const timer = window.setTimeout(() => setPhase("open"), OPEN_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [phase]);

  useEffect(() => {
    if (phase !== "open") return;
    const mine = close;
    closeOpen?.();
    closeOpen = mine;
    return () => {
      if (closeOpen === mine) closeOpen = null;
    };
  }, [phase]);

  // Anything that moves the trigger or takes the person elsewhere.
  useEffect(() => {
    if (phase === "idle") return;
    // The browser scrolls a trigger into view as the keyboard reaches it,
    // so a card opened that way follows it until it is out of sight.
    const onMoved = (e: Event) => {
      if (e.target instanceof Node && card.current?.contains(e.target)) return;
      if (byFocus.current && anchor.current && !outOfView(anchor.current)) placing.current();
      else close();
    };
    // Capture on the window, so it is heard before any dialog or drawer:
    // Escape closes an open card and nothing behind it.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (phase === "open") e.stopPropagation();
      close();
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("scroll", onMoved, true);
    window.addEventListener("dragstart", close, true);
    window.addEventListener("resize", onMoved);
    // Not capture: only the window's own blur, not every element's.
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("scroll", onMoved, true);
      window.removeEventListener("dragstart", close, true);
      window.removeEventListener("resize", onMoved);
      window.removeEventListener("blur", close);
    };
  }, [phase]);

  // Below the trigger, above it when there is no room below, and always
  // inside the window. Measured again when what is in it grows.
  useLayoutEffect(() => {
    const el = card.current;
    if (phase !== "open" || !el || !anchor.current) return;
    const place = () => {
      if (!anchor.current) return;
      const t = anchor.current.getBoundingClientRect();
      const c = el.getBoundingClientRect();
      const left = Math.max(MARGIN, Math.min(t.left, window.innerWidth - c.width - MARGIN));
      const above = t.bottom + OFFSET + c.height > window.innerHeight - MARGIN && t.top > window.innerHeight - t.bottom;
      // The furthest from its own edge a card this tall can start.
      const most = window.innerHeight - c.height - MARGIN;
      setPos(
        above
          ? { style: { left, bottom: Math.min(window.innerHeight - t.top + OFFSET, most) }, origin: "bottom-left" }
          : { style: { left, top: Math.max(MARGIN, Math.min(t.bottom + OFFSET, most)) }, origin: "top-left" },
      );
    };
    placing.current = place;
    place();
    const seen = new ResizeObserver(place);
    seen.observe(el);
    return () => seen.disconnect();
  }, [phase]);

  const own = children.props;
  const trigger = cloneElement(children, {
    title: "",
    "aria-describedby": phase === "open" ? id : own["aria-describedby"],
    onPointerEnter: (e: PointerEvent<HTMLElement>) => {
      own.onPointerEnter?.(e);
      if (e.pointerType === "touch") return;
      anchor.current = e.currentTarget;
      stay();
      if (phase === "idle") byFocus.current = false;
      setPhase((p) => (p === "idle" ? "waiting" : p));
    },
    onPointerLeave: (e: PointerEvent<HTMLElement>) => {
      own.onPointerLeave?.(e);
      leave();
    },
    onPointerDown: (e: PointerEvent<HTMLElement>) => {
      own.onPointerDown?.(e);
      close();
    },
    onClick: (e) => {
      close();
      own.onClick?.(e);
    },
    onFocus: (e: FocusEvent<HTMLElement>) => {
      own.onFocus?.(e);
      if (returning.current) {
        returning.current = false;
        return;
      }
      // A click or a tap focuses too; only the keyboard asks for the card.
      if (!keyboardFocus(e.currentTarget)) return;
      anchor.current = e.currentTarget;
      byFocus.current = true;
      stay();
      setPhase("open");
    },
    onBlur: (e: FocusEvent<HTMLElement>) => {
      own.onBlur?.(e);
      // Still the active element: the window lost the focus, not this.
      returning.current = document.activeElement === e.currentTarget;
      close();
    },
  });

  return (
    <>
      {trigger}
      {phase === "open" &&
        createPortal(
          <div
            ref={card}
            id={id}
            role="tooltip"
            data-hover-card
            data-origin={pos?.origin}
            className="t-dropdown fixed z-50 max-h-[calc(100vh-1rem)] w-max max-w-72 cursor-default overflow-y-auto rounded-md border border-border bg-surface p-2.5 text-left text-xs font-normal text-text shadow-2xl"
            // Hidden until measured, so it never flashes at 0,0.
            style={pos?.style ?? { top: 0, left: 0, visibility: "hidden" }}
            onPointerEnter={stay}
            onPointerLeave={leave}
            onClick={stop}
            onDoubleClick={stop}
            onContextMenu={stop}
            onMouseDown={stop}
            onPointerDown={stop}
            onKeyDown={stop}
            onDragStart={stop}
          >
            {content}
          </div>,
          document.body,
        )}
    </>
  );
}
