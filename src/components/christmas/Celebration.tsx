import { useEffect, useState } from "react";
import { onCelebrate } from "../../lib/celebrate";
import { useReducedMotion } from "../decorShared";

/** After an upload where every test case went up, a short burst (about 1.5 s)
 * of snowflakes and small stars rises from the bottom-centre of the content
 * column and fades. It listens to lib/celebrate; nothing at all under reduced
 * motion. Decoration only: aria-hidden, takes no click. */

type Random = () => number;

/** As long as christmas-celebrate-rise in index.css, plus a little. */
export const CELEBRATE_MS = 1600;
const PIECES = 18;

type Burst = { id: number; pieces: { dx: number; dy: number; star: boolean; delay: number }[] };

export default function Celebration({ random }: { random: Random }) {
  const reduced = useReducedMotion();
  const [bursts, setBursts] = useState<Burst[]>([]);

  useEffect(() => {
    if (reduced) return;
    const timers = new Set<ReturnType<typeof setTimeout>>();
    let id = 0;
    const off = onCelebrate(() => {
      const burst: Burst = {
        id: ++id,
        pieces: Array.from({ length: PIECES }, (_, i) => ({
          dx: Math.round((random() * 2 - 1) * 90),
          dy: Math.round(70 + random() * 90),
          star: i % 3 === 0,
          delay: Math.round(random() * 250),
        })),
      };
      setBursts((all) => [...all, burst]);
      const t = setTimeout(() => {
        timers.delete(t);
        setBursts((all) => all.filter((b) => b.id !== burst.id));
      }, CELEBRATE_MS);
      timers.add(t);
    });
    return () => {
      off();
      timers.forEach(clearTimeout);
      timers.clear();
      setBursts([]);
    };
  }, [random, reduced]);

  if (reduced || bursts.length === 0) return null;
  return (
    <div className="christmas-celebrate" aria-hidden="true">
      {bursts.map((b) =>
        b.pieces.map((p, i) => (
          <span
            key={`${b.id}-${i}`}
            className={`christmas-confetti${p.star ? " christmas-confetti-star" : ""}`}
            style={
              {
                "--dx": `${p.dx}px`,
                "--dy": `${-p.dy}px`,
                animationDelay: `${p.delay}ms`,
              } as React.CSSProperties
            }
          />
        )),
      )}
    </div>
  );
}
