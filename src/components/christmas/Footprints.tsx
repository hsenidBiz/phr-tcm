import { useLayoutEffect, useRef, useState } from "react";

/** A trail of small paired prints in the snow along the bottom of the content
 * column, from the snowman toward the tree, fading as they go. Static. Hidden
 * (is-narrow) when the column is under 520 px wide, so the prints never
 * crowd the two corners. */

export const MIN_COLUMN_PX = 520;
const PAIRS = 9;

// Each step is a pair of small ovals (left foot a little ahead of right) at a
// fixed pixel size; only the pairs' positions spread across the column, as
// percentages, so a wide column never stretches a print.
const PRINTS = Array.from({ length: PAIRS }, (_, i) => ({
  x: (2 + i * (96 / PAIRS)).toFixed(1) + "%",
  opacity: (0.7 - (i / PAIRS) * 0.55).toFixed(2),
}));

export default function Footprints() {
  const root = useRef<SVGSVGElement>(null);
  const [narrow, setNarrow] = useState(false);

  // Layout effect: the first measure lands before paint, so a narrow column
  // never shows the prints for a frame.
  useLayoutEffect(() => {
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
      width="100%"
      height="10"
    >
      {PRINTS.map((p) => (
        <svg key={p.x} x={p.x} y="0" width="8" height="10" overflow="visible" style={{ opacity: p.opacity }}>
          <ellipse cx="5" cy="3" rx="2.4" ry="1.4" />
          <ellipse cx="1.5" cy="7" rx="2.4" ry="1.4" />
        </svg>
      ))}
    </svg>
  );
}
