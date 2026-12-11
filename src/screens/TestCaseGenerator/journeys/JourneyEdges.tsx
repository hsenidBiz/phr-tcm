// The one SVG layer under the cards: every connector, drawn once. An edge is
// one polyline; its label is SVG text (React text, never markup). Memoised on
// its inputs, so it redraws when the hover or the folds change, not on a pan.
import { memo, useId } from "react";
import type { CSSProperties } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { shiftY, type Band } from "./journeyModel";

type Props = {
  geometry: JourneyGeometry;
  bands: readonly Band[];
  hidden: ReadonlySet<string>;
  dimmed: ReadonlySet<string>;
  litEdges: ReadonlySet<number>;
  /** A step is selected: every edge off its route fades. */
  faded: boolean;
  /** The selected step's route edges, each with its depth along the route. */
  pulseEdges: ReadonlyMap<number, number>;
  width: number;
  height: number;
};

const finite = (n: number | null): n is number => n !== null && Number.isFinite(n);

function JourneyEdgesView({ geometry, bands, hidden, dimmed, litEdges, faded, pulseEdges, width, height }: Props) {
  // useId has colons, which break url(#...): keep letters and digits only.
  const uid = `jr${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const arrow = `${uid}-arrow`;
  const arrowLit = `${uid}-arrow-lit`;
  const heads = (id: string, tone: string) => (
    <marker id={id} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse" className={tone}>
      <path d="M0 1 L10 5 L0 9 z" fill="currentColor" />
    </marker>
  );
  // One stretch runs the route once per cycle: each edge has its own slot of it.
  let slots = 1;
  for (const d of pulseEdges.values()) slots = Math.max(slots, d + 1);
  // Other copies of the stretch sit past the line's end, whatever the slot.
  const dash = `0.18 ${(1.2 * slots).toFixed(3)}`;
  // The pulses are their own layer, keyed by what they show, so they remount as one and every slot starts together.
  const pulses: { i: number; depth: number; points: string }[] = [];
  geometry.edges.forEach((e, i) => {
    const depth = pulseEdges.get(i);
    if (depth === undefined || hidden.has(e.from) || hidden.has(e.to)) return;
    if (e.points.length < 2 || !e.points.every((p) => finite(p.x) && finite(p.y))) return;
    pulses.push({ i, depth, points: e.points.map((p) => `${p.x},${shiftY(p.y as number, bands)}`).join(" ") });
  });
  const pulseKey = pulses.map((p) => `${p.i}:${p.depth}`).join(",");
  return (
    <svg aria-hidden data-journey-edges className="pointer-events-none absolute left-0 top-0 overflow-visible" width={width} height={height}>
      <defs>
        {heads(arrow, "text-faint")}
        {heads(arrowLit, "text-accent")}
      </defs>
      {geometry.edges.map((e, i) => {
        if (hidden.has(e.from) || hidden.has(e.to)) return null;
        if (e.points.length < 2 || !e.points.every((p) => finite(p.x) && finite(p.y))) return null;
        const lit = litEdges.has(i);
        const dim = dimmed.has(e.from) && dimmed.has(e.to);
        const fade = faded && !lit;
        const points = e.points.map((p) => `${p.x},${shiftY(p.y as number, bands)}`).join(" ");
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
              className={lit ? "text-accent" : "text-faint"}
            />
            {label && (
              <text
                x={label.x as number}
                y={shiftY(label.y as number, bands)}
                textAnchor={label.anchor === "start" ? "start" : "middle"}
                fontSize={11}
                fill="currentColor"
                className="text-muted"
                style={{ paintOrder: "stroke", stroke: "var(--color-surface)", strokeWidth: 3 }}
              >
                {label.text}
              </text>
            )}
          </g>
        );
      })}
      <g key={pulseKey}>
        {pulses.flatMap((p) =>
          ["journey-pulse", "journey-pulse-head"].map((cls) => (
            <polyline
              key={`${p.i}:${cls}`}
              data-pulse=""
              className={cls}
              points={p.points}
              pathLength={1}
              fill="none"
              style={
                {
                  "--d": p.depth,
                  "--n": slots,
                  strokeDasharray: cls === "journey-pulse" ? dash : `0.0001 ${(1.2 * slots).toFixed(3)}`,
                } as CSSProperties
              }
            />
          )),
        )}
      </g>
    </svg>
  );
}

const JourneyEdges = memo(JourneyEdgesView);
export default JourneyEdges;
