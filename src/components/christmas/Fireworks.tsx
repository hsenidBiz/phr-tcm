import { useEffect, useState } from "react";
import { useReducedMotion } from "../decorShared";

/** On 31 December (the person's local date) a firework bursts in the top area
 * of the window: the first about 10 s after the app opens, then every 40-60 s.
 * A trail rises, then a ring of sparks in the bauble tones falls and fades.
 * Nothing at all under reduced motion. */

type Random = () => number;

/** True on 31 December, local time. */
export function isNewYearsEve(date: Date): boolean {
  return date.getMonth() === 11 && date.getDate() === 31;
}

const FIRST_S = 10;
const BETWEEN_S = [40, 60] as const;
/** As long as the trail plus christmas-spark-fall in index.css, plus a little. */
export const BURST_MS = 2400;
const SPARKS = 12;
const RADIUS = 44;
const CHECK_MS = 60_000;
const realNow = () => new Date();

type Burst = { id: number; left: number; top: number; tone: number };

export default function Fireworks({ random, now = realNow }: { random: Random; now?: () => Date }) {
  const reduced = useReducedMotion();
  const [bursts, setBursts] = useState<Burst[]>([]);
  const [active, setActive] = useState(() => isNewYearsEve(now()));

  // Re-read the date once a minute and on focus (as CountdownTag does), so an
  // app opened on 30 December starts the fireworks on 31 December. `now` must
  // be stable (module-level or memoised).
  useEffect(() => {
    if (reduced) return;
    const sync = () => setActive(isNewYearsEve(now()));
    sync();
    const timer = setInterval(sync, CHECK_MS);
    window.addEventListener("focus", sync);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", sync);
    };
  }, [now, reduced]);

  useEffect(() => {
    if (reduced || !active) return;
    const timers = new Set<ReturnType<typeof setTimeout>>();
    const later = (fn: () => void, ms: number) => {
      const t = setTimeout(() => {
        timers.delete(t);
        fn();
      }, ms);
      timers.add(t);
    };
    let id = 0;
    const fire = () => {
      // The date can roll over while the app stays open: stop at midnight.
      if (!isNewYearsEve(now())) return;
      const burst = { id: ++id, left: 8 + random() * 84, top: 40 + random() * 50, tone: Math.floor(random() * 4) };
      setBursts((all) => [...all, burst]);
      later(() => setBursts((all) => all.filter((b) => b.id !== burst.id)), BURST_MS);
      later(fire, (BETWEEN_S[0] + random() * (BETWEEN_S[1] - BETWEEN_S[0])) * 1000);
    };
    later(fire, FIRST_S * 1000);
    return () => {
      timers.forEach(clearTimeout);
      timers.clear();
      setBursts([]);
    };
  }, [random, reduced, active, now]);

  if (reduced || !active) return null;
  return (
    <div className="christmas-fireworks">
      {bursts.map((b) => (
        <div
          key={b.id}
          className={`christmas-burst christmas-tone-${b.tone}`}
          style={{ left: `${b.left.toFixed(1)}%`, top: `${b.top.toFixed(0)}px` }}
        >
          <span className="christmas-trail" />
          {Array.from({ length: SPARKS }, (_, i) => {
            const angle = (i / SPARKS) * Math.PI * 2;
            return (
              <span
                key={i}
                className={`christmas-spark${i % 3 === 0 ? " christmas-spark-alt" : ""}`}
                style={
                  {
                    "--dx": `${(Math.cos(angle) * RADIUS).toFixed(1)}px`,
                    "--dy": `${(Math.sin(angle) * RADIUS).toFixed(1)}px`,
                  } as React.CSSProperties
                }
              />
            );
          })}
        </div>
      ))}
    </div>
  );
}
