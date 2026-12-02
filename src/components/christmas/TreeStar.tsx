import { useEffect, useState } from "react";
import { useReducedMotion } from "../decorShared";

/** The tree's star and its glints, drawn inside the tree's own SVG (viewBox
 * 0 0 60 84, apex at 30, 12). Decoration only: the parent SVG is aria-hidden
 * and takes no click. */

type Random = () => number;

/** How often one ornament glints, and for how long (as christmas-glint in
 * index.css, plus a little). */
const GLINT_EVERY_S = [5, 8] as const;
export const GLINT_MS = 700;

export function TreeStar() {
  return (
    <path
      className="christmas-star"
      d="M30 3.2 L31.9 8 L37 8.2 L33 11.3 L34.4 16.2 L30 13.4 L25.6 16.2 L27 11.3 L23 8.2 L28.1 8 Z"
    />
  );
}

/** The index of the ornament that is glinting right now, or null. Every 5-8 s
 * one of `count` ornaments is picked at random and held for a moment. Nothing
 * runs under reduced motion; unmounting clears both timers. */
export function useGlintIndex(count: number, random: Random): number | null {
  const reduced = useReducedMotion();
  const [index, setIndex] = useState<number | null>(null);

  useEffect(() => {
    if (reduced || count < 1) return;
    let wait: ReturnType<typeof setTimeout> | undefined;
    let hold: ReturnType<typeof setTimeout> | undefined;
    const schedule = () => {
      const [lo, hi] = GLINT_EVERY_S;
      wait = setTimeout(() => {
        setIndex(Math.min(count - 1, Math.floor(random() * count)));
        hold = setTimeout(() => {
          setIndex(null);
          schedule();
        }, GLINT_MS);
      }, (lo + random() * (hi - lo)) * 1000);
    };
    schedule();
    return () => {
      clearTimeout(wait);
      clearTimeout(hold);
      setIndex(null);
    };
  }, [count, random, reduced]);

  return index;
}
