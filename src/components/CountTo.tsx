// A number that rolls up to its value like the side of a turning wheel (an
// odometer): each digit is a one-line window onto a strip of 0-9 that slides
// up. It starts from 0 when it begins to play (a tab opening), and from the
// digits it showed when the value changes after. About 700 ms, easing out,
// the rightmost digit first and the leftmost a few tens of ms behind. A
// re-render with the same value starts nothing; more digits than before add
// leading columns that roll in from 0.
//
// At rest it is the plain value as text (select, copy and find work). The
// strip exists only while it moves: aria-hidden, with the value in visually
// hidden text beside it, so a screen reader never hears the rolling.
//
// Nothing moves under prefers-reduced-motion, or in the docs' screenshot
// capture: the value is simply there - and a roll already going when reduced
// motion is switched on jumps to its value. The only thing that moves is a
// CSS transform; colours are the text's own. The app's one counter: every
// count-up uses it.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { isCaptureMode } from "../dev/capture";

/** How long a roll takes, in ms. */
export const COUNT_MS = 700;

/** The most the leftmost column starts after the rightmost, in ms. */
const STAGGER_MS = 80;

const REDUCE = "(prefers-reduced-motion: reduce)";

const still = () => isCaptureMode() || (window.matchMedia?.(REDUCE).matches ?? false);

/** Ease-out: quick at first, settling onto the digit. */
const EASE = "cubic-bezier(0.22, 0.61, 0.36, 1)";

const DIGITS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

type Roll = {
  /** Start digits, one per column (padded with 0s on the left). */
  from: number[];
  /** Target digits, one per column. */
  to: number[];
  /** False until the frame after the strips are in place at `from`. */
  go: boolean;
};

const digitsOf = (n: string, cols: number) => n.padStart(cols, "0").slice(-cols).split("").map(Number);

/** `value`, rolling up to it while `play` (see the top of this file). */
export default function CountTo({ value, play }: { value: number; play: boolean }) {
  const [roll, setRoll] = useState<Roll | null>(null);
  /** The last run's inputs, so a rehearsed effect (StrictMode) repeats it. */
  const lastRun = useRef<{ value: number; play: boolean; from: string } | null>(null);

  // A layout effect: a tab shown again is set back to 0 before it paints, so
  // the value never flashes first.
  useLayoutEffect(() => {
    const prev = lastRun.current;
    const to = String(value);
    if (prev && prev.value === value && prev.play === play) {
      // The same run again: nothing new to decide.
      if (!play) setRoll(null);
      return;
    }
    const from = prev?.play ? String(prev.value) : "0";
    lastRun.current = { value, play, from };
    if (!play || still() || from === to || !/^\d+$/.test(to) || !/^\d+$/.test(from)) {
      setRoll(null);
      return;
    }
    setRoll({ from: digitsOf(from, to.length), to: digitsOf(to, to.length), go: false });
  }, [value, play]);

  // The strips are painted at their start digits; the next frame moves them.
  const placed = roll !== null && !roll.go;
  useEffect(() => {
    if (!placed) return;
    let b = 0;
    const a = requestAnimationFrame(() => {
      b = requestAnimationFrame(() => setRoll((r) => (r ? { ...r, go: true } : r)));
    });
    return () => {
      cancelAnimationFrame(a);
      cancelAnimationFrame(b);
    };
  }, [placed]);

  // Moving: back to plain text when it is over, or at once if reduced motion
  // is switched on meanwhile.
  const moving = roll?.go === true;
  const cols = roll?.to.length ?? 0;
  useEffect(() => {
    if (!moving) return;
    const done = setTimeout(() => setRoll(null), COUNT_MS + STAGGER_MS + 40);
    const query = window.matchMedia?.(REDUCE);
    const onChange = (e: MediaQueryListEvent) => {
      if (e.matches) setRoll(null);
    };
    query?.addEventListener?.("change", onChange);
    return () => {
      clearTimeout(done);
      query?.removeEventListener?.("change", onChange);
    };
  }, [moving]);

  if (!roll) return <>{value}</>;
  const step = cols > 1 ? Math.min(20, STAGGER_MS / (cols - 1)) : 0;
  return (
    <>
      <span aria-hidden="true" data-roll className="inline-flex tabular-nums">
        {roll.to.map((target, i) => {
          const shown = roll.go ? target : roll.from[i];
          return (
            <span
              key={i}
              data-shown={shown}
              className="inline-flex flex-col overflow-hidden"
              style={{ height: "1lh" }}
            >
              <span
                className="flex shrink-0 flex-col"
                style={{
                  transform: `translateY(${-shown * 10}%)`,
                  transition: roll.go
                    ? `transform ${COUNT_MS}ms ${EASE} ${Math.round((cols - 1 - i) * step)}ms`
                    : "none",
                }}
              >
                {DIGITS.map((n) => (
                  <span key={n} className="block shrink-0" style={{ height: "1lh" }}>
                    {n}
                  </span>
                ))}
              </span>
            </span>
          );
        })}
      </span>
      <span className="sr-only">{value}</span>
    </>
  );
}
