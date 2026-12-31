// The one SVG layer under the cards: every connector, drawn once. An edge is
// one polyline; its label is SVG text (React text, never markup). Memoised on
// its inputs, so it redraws when the hover or the folds change, not on a pan.
// The route's running pulse is JourneyPulses, over the cards.
import { memo, useId } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { edgePoints, shiftY, type Band } from "./journeyModel";

type Props = {
  geometry: JourneyGeometry;
  bands: readonly Band[];
  hidden: ReadonlySet<string>;
  dimmed: ReadonlySet<string>;
  litEdges: ReadonlySet<number>;
  /** A step is selected: every edge off its route fades. */
  faded: boolean;
  width: number;
  height: number;
};

const finite = (n: number | null): n is number => n !== null && Number.isFinite(n);

function JourneyEdgesView({ geometry, bands, hidden, dimmed, litEdges, faded, width, height }: Props) {
  // useId has colons, which break url(#...): keep letters and digits only.
  const uid = `jr${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const arrow = `${uid}-arrow`;
  const arrowLit = `${uid}-arrow-lit`;
  const heads = (id: string, tone: string) => (
    <marker id={id} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse" className={tone}>
      <path d="M0 1 L10 5 L0 9 z" fill="currentColor" />
    </marker>
  );
  return (
    <svg aria-hidden data-journey-edges className="pointer-events-none absolute left-0 top-0 overflow-visible" width={width} height={height}>
      <defs>
        {heads(arrow, "text-muted")}
        {heads(arrowLit, "text-accent")}
      </defs>
      {geometry.edges.map((e, i) => {
        if (hidden.has(e.from) || hidden.has(e.to)) return null;
        const drawn = edgePoints(e, bands);
        if (!drawn) return null;
        const lit = litEdges.has(i);
        const dim = dimmed.has(e.from) && dimmed.has(e.to);
        const fade = faded && !lit;
        const points = drawn.map((p) => `${p.x},${p.y}`).join(" ");
        const label = e.label && finite(e.label.x) && finite(e.label.y) ? e.label : null;
        return (
          <g
            key={`${i}:${e.from}->${e.to}`}
            data-dim={dim ? "" : undefined}
            data-faded={fade ? "" : undefined}
            className="data-[dim]:opacity-30"
            style={fade ? { opacity: 0.25 } : undefined}
          >
            <polyline
              data-edge=""
              data-lit={lit ? "" : undefined}
              data-dim={dim ? "" : undefined}
              points={points}
              fill="none"
              stroke="currentColor"
              strokeWidth={lit ? 2 : 1.25}
              markerEnd={`url(#${lit ? arrowLit : arrow})`}
              className={lit ? "text-accent" : "text-muted"}
            />
            {label && (
              <text
                x={label.x as number}
                y={shiftY(label.y as number, bands)}
                textAnchor={label.anchor === "start" ? "start" : "middle"}
                fontSize={11}
                fill="currentColor"
                className="text-muted"
                style={{ paintOrder: "stroke", stroke: "var(--color-surface)", strokeWidth: 4, strokeLinejoin: "round" }}
              >
                {label.text}
              </text>
            )}
          </g>
        );
      })}
    </svg>
  );
}

const JourneyEdges = memo(JourneyEdgesView);
export default JourneyEdges;
