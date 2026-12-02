import { useEffect, useState } from "react";
import { useReducedMotion } from "../decorShared";

/** Small tapered icicles hanging from the fairy-light wire, between the bulbs
 * (they share the lights' box in ChristmasDecor, so they use the same wire
 * curve). Now and then one sheds a drop that falls and fades. The icicles
 * are still under reduced motion and no drop is ever scheduled. */

type Random = () => number;

const COUNT = 13;
const DROP_EVERY_S = [15, 30] as const;
/** As long as christmas-drop-fall in index.css, plus a little. */
export const DROP_MS = 1300;
// Uneven lengths, 4-12 px, in a fixed order so the row never reshuffles.
const LENGTHS = [7, 11, 5, 9, 12, 4, 8, 10, 6, 12, 5, 9, 7] as const;

// The wire drops from y = 2 to 7 across the bar (index.css draws the same
// curve); an icicle at fraction t hangs from it. Bulbs sit at (i + 0.5) / 14,
// so icicles at (i + 1) / 14 fall between them.
const wireY = (t: number) => 2 + 20 * t * (1 - t);
const SPOTS = Array.from({ length: COUNT }, (_, i) => {
  const t = (i + 1) / (COUNT + 1);
  return { left: `${(t * 100).toFixed(2)}%`, top: wireY(t) - 0.5, height: LENGTHS[i] };
});

export default function Icicles({ random }: { random: Random }) {
  const reduced = useReducedMotion();
  const [drop, setDrop] = useState<{ id: number; at: number } | null>(null);

  useEffect(() => {
    if (reduced) return;
    let wait: ReturnType<typeof setTimeout> | undefined;
    let hold: ReturnType<typeof setTimeout> | undefined;
    let id = 0;
    const schedule = () => {
      const [lo, hi] = DROP_EVERY_S;
      wait = setTimeout(() => {
        setDrop({ id: ++id, at: Math.min(COUNT - 1, Math.floor(random() * COUNT)) });
        hold = setTimeout(() => {
          setDrop(null);
          schedule();
        }, DROP_MS);
      }, (lo + random() * (hi - lo)) * 1000);
    };
    schedule();
    return () => {
      clearTimeout(wait);
      clearTimeout(hold);
      setDrop(null);
    };
  }, [random, reduced]);

  return (
    <>
      {SPOTS.map((s) => (
        <span key={s.left} className="christmas-icicle" style={{ left: s.left, top: `${s.top}px`, height: `${s.height}px` }} />
      ))}
      {drop && (
        <span
          key={drop.id}
          className="christmas-drop"
          style={{ left: SPOTS[drop.at].left, top: `${SPOTS[drop.at].top + SPOTS[drop.at].height}px` }}
        />
      )}
    </>
  );
}
