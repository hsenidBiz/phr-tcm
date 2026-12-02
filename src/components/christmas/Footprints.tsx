import { useEffect, useRef, useState } from "react";

/** A trail of small paired prints in the snow along the bottom of the content
 * column, from the snowman toward the tree, fading as they go. Static. Hidden
 * (is-narrow) when the column is under 520 px wide, so the prints never
 * crowd the two corners. */

export const MIN_COLUMN_PX = 520;
const PAIRS = 9;

// Each step is a pair of small ovals (left foot a little ahead of right),
// walking left to right in a 0 0 100 10 box.
const PRINTS = Array.from({ length: PAIRS }, (_, i) => {
  const x = 4 + i * 11;
  return { x, opacity: (0.7 - (i / PAIRS) * 0.55).toFixed(2) };
});

export default function Footprints() {
  const root = useRef<SVGSVGElement>(null);
  const [narrow, setNarrow] = useState(false);

  useEffect(() => {
    const column = root.current?.parentElement;
    if (!column || typeof ResizeObserver === "undefined") return;
    const measure = () => {
      const width = column.clientWidth;
      // An unmeasured column (0) stays visible rather than flickering away.
      setNarrow(width > 0 && width < MIN_COLUMN_PX);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(column);
    return () => observer.disconnect();
  }, []);

  return (
    <svg
      ref={root}
      className={`christmas-footprints${narrow ? " is-narrow" : ""}`}
      aria-hidden="true"
      height="10"
      viewBox="0 0 100 10"
      preserveAspectRatio="none"
    >
      {PRINTS.map((p) => (
        <g key={p.x} className="christmas-print" style={{ opacity: p.opacity }}>
          <ellipse cx={p.x + 2.2} cy="3" rx="1.7" ry="0.9" />
          <ellipse cx={p.x} cy="7" rx="1.7" ry="0.9" />
        </g>
      ))}
    </svg>
  );
}
