import { useEffect, useState } from "react";
import { useReducedMotion } from "../decorShared";

/** A small robin perched on the snowman's right arm (the arm ends at
 * (44, 39) in the snowman's 80 x 80 box). Every 20-40 s it hops once and
 * turns to face the other way. Still under reduced motion. */

type Random = () => number;

const HOP_EVERY_S = [20, 40] as const;
/** As long as christmas-robin-hop in index.css, plus a little. */
export const HOP_MS = 550;

export default function Robin({ random }: { random: Random }) {
  const reduced = useReducedMotion();
  const [hopping, setHopping] = useState(false);
  const [facingLeft, setFacingLeft] = useState(false);

  useEffect(() => {
    if (reduced) return;
    let wait: ReturnType<typeof setTimeout> | undefined;
    let hold: ReturnType<typeof setTimeout> | undefined;
    const schedule = () => {
      const [lo, hi] = HOP_EVERY_S;
      wait = setTimeout(() => {
        setHopping(true);
        setFacingLeft((left) => !left);
        hold = setTimeout(() => {
          setHopping(false);
          schedule();
        }, HOP_MS);
      }, (lo + random() * (hi - lo)) * 1000);
    };
    schedule();
    return () => {
      clearTimeout(wait);
      clearTimeout(hold);
      setHopping(false);
    };
  }, [random, reduced]);

  return (
    <div className={`christmas-robin${hopping ? " is-hop" : ""}`} aria-hidden="true">
      <svg
        className={`christmas-robin-body${facingLeft ? " is-left" : ""}`}
        width="16"
        height="14"
        viewBox="0 0 16 14"
      >
        <path className="christmas-robin-tail" d="M3 8 L0.4 10.6 L4.6 10.4z" />
        <ellipse className="christmas-robin-back" cx="7.6" cy="8" rx="5.2" ry="4.2" />
        <circle className="christmas-robin-back" cx="11" cy="4.8" r="3" />
        <path className="christmas-robin-breast" d="M8.6 12 Q13.6 11 13.8 6.2 Q10.6 6.4 8.2 8.6 Q6.6 10.4 8.6 12z" />
        <path className="christmas-robin-beak" d="M13.8 4.4 L16 5.2 L13.8 5.9z" />
        <circle className="christmas-robin-eye" cx="11.8" cy="4.2" r="0.6" />
        <path className="christmas-robin-leg" d="M7 12 L7 13.6 M9.4 12 L9.4 13.6" />
      </svg>
    </div>
  );
}
