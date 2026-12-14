// The one SVG layer under the boxes: every connector, each memoised on its own
// lit / faded state so a hover redraws only the lines that changed.
import { memo } from "react";
import type { MapLine } from "./mindMapModel";
import { lineTone } from "./mindMapTones";

type LineProps = { line: MapLine; lit: boolean; faded: boolean };

function LineView({ line, lit, faded }: LineProps) {
  const rounded = line.kind === "branch";
  return (
    <polyline
      data-line={line.id}
      data-lit={lit ? "" : undefined}
      data-faded={faded ? "" : undefined}
      points={line.points.map(([x, y]) => `${x},${y}`).join(" ")}
      fill="none"
      stroke="currentColor"
      strokeWidth={(rounded ? 1.6 : 1.8) + (lit ? 0.8 : 0)}
      strokeLinejoin="round"
      strokeLinecap={rounded ? "round" : "butt"}
      opacity={faded ? 0.2 : 1}
      className={lineTone(line.kind, lit)}
    />
  );
}
const Line = memo(LineView);

type Props = {
  lines: readonly MapLine[];
  /** Ids lit by the hover, or null when nothing is hovered. */
  lit: ReadonlySet<string> | null;
  width: number;
  height: number;
};

export default function MindMapLines({ lines, lit, width, height }: Props) {
  // Lit lines last, so overlapping polylines never stack darker under a lit one.
  const ordered = lit === null ? lines : [...lines.filter((l) => !lit.has(l.id)), ...lines.filter((l) => lit.has(l.id))];
  return (
    <svg aria-hidden data-mindmap-lines className="pointer-events-none absolute left-0 top-0 overflow-visible" width={width} height={height}>
      {ordered.map((l) => {
        const on = lit?.has(l.id) ?? false;
        return <Line key={l.id} line={l} lit={on} faded={lit !== null && !on} />;
      })}
    </svg>
  );
}
