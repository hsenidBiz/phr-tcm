import { useEffect, useLayoutEffect, useState } from "react";

/** A tiny stocking for each screen button on the left rail. It hangs in the
 * rail's own right-hand padding (the 8px between a button and the rail's
 * border), so it never touches a button's icon or label and the rail keeps
 * its width. The current screen's stocking is fuller, with a small present
 * peeking out of the top. The rail's markup is untouched: the buttons are
 * found by their data-tour="nav-*" and aria-current, and each stocking sits
 * at the button's measured position (fixed, so it takes no layout). Decoration
 * only: aria-hidden, pointer-events none, still. */

const BUTTONS = 'nav button[data-tour^="nav-"]';
const STOCKING_W = 8;
const STOCKING_H = 14;

type Spot = { top: number; left: number; current: boolean };

function measure(): Spot[] {
  const spots: Spot[] = [];
  for (const btn of document.querySelectorAll(BUTTONS)) {
    const nav = btn.closest("nav");
    if (!nav) continue;
    const b = btn.getBoundingClientRect();
    const n = nav.getBoundingClientRect();
    spots.push({
      top: Math.round(b.top + (b.height - STOCKING_H) / 2),
      // Inside the rail, against its right border.
      left: Math.round(n.right - STOCKING_W - 1),
      current: btn.getAttribute("aria-current") === "page",
    });
  }
  return spots;
}

const same = (a: Spot[], b: Spot[]) =>
  a.length === b.length && a.every((s, i) => s.top === b[i].top && s.left === b[i].left && s.current === b[i].current);

/** The rail's buttons, measured now and again whenever the page changes under
 * them (a screen switch, the rail collapsing, the window resizing). */
function useRailSpots(): Spot[] {
  const [spots, setSpots] = useState<Spot[]>([]);
  const refresh = () =>
    setSpots((old) => {
      const next = measure();
      return same(old, next) ? old : next;
    });

  useLayoutEffect(refresh, []);
  useEffect(() => {
    let frame: ReturnType<typeof setTimeout> | number | undefined;
    const later = () => {
      if (frame !== undefined) return;
      const run = () => {
        frame = undefined;
        refresh();
      };
      frame = typeof requestAnimationFrame === "function" ? requestAnimationFrame(run) : setTimeout(run, 16);
    };
    // The rail's width animates when it collapses: follow it frame by frame.
    let sizes: ResizeObserver | null = null;
    const watchRails = () => {
      for (const nav of document.querySelectorAll("nav")) {
        if (!nav.querySelector(BUTTONS) || typeof ResizeObserver !== "function") continue;
        sizes ??= new ResizeObserver(later);
        sizes.observe(nav);
      }
    };
    watchRails();
    const observer = new MutationObserver(() => {
      watchRails();
      later();
    });
    observer.observe(document.body, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["aria-current", "data-tour", "class"],
    });
    // The end of a transition and the window's size also move a stocking.
    document.addEventListener("transitionend", later, true);
    window.addEventListener("resize", later);
    return () => {
      observer.disconnect();
      sizes?.disconnect();
      document.removeEventListener("transitionend", later, true);
      window.removeEventListener("resize", later);
      if (typeof frame === "number" && typeof cancelAnimationFrame === "function") cancelAnimationFrame(frame);
      else clearTimeout(frame);
    };
  }, []);
  return spots;
}

export default function Stockings() {
  const spots = useRailSpots();
  if (spots.length === 0) return null;
  return (
    <div className="christmas-stockings" aria-hidden="true">
      {spots.map((s, i) => (
        <svg
          key={i}
          className={`christmas-stocking${s.current ? " is-current" : ""}`}
          style={{ top: s.top, left: s.left }}
          width={STOCKING_W}
          height={STOCKING_H}
          viewBox="0 0 8 14"
        >
          {s.current && (
            <g className="christmas-stocking-gift">
              <rect className="christmas-tone-1 christmas-paper" x="2" y="0" width="4" height="3.4" rx="0.5" />
              <path className="christmas-ribbon" d="M3.7 0h0.6v3.4H3.7z" />
            </g>
          )}
          <path
            className="christmas-stocking-sock"
            d={s.current ? "M1 3 L7 3 L7 9 Q7.6 12.6 4.6 13 L1.6 13 Q0.2 12.6 1 10z" : "M2 4 L6 4 L6 9 Q6.6 12.6 4.4 13 L1.8 13 Q0.6 12.6 2 10z"}
          />
          <rect className="christmas-stocking-cuff" x={s.current ? 0.6 : 1.6} y="3" width={s.current ? 6.8 : 4.8} height="2" rx="0.6" />
        </svg>
      ))}
    </div>
  );
}
