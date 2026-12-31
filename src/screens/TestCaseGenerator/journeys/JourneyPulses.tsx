// The selected route's running pulse: along each line, then round the outline
// of the step it reaches to the next line. Its own SVG layer, drawn over the
// cards so an outline's edge never half hides it. Memoised, like the
// connectors, so a pan redraws nothing.
import { memo } from "react";
import type { CSSProperties } from "react";
import type { JourneyGeometry } from "../../../bindings";
import { JOURNEY_KINDS } from "./journeyKinds";
import { edgePoints, shiftY, type Band } from "./journeyModel";
import { PULSE_SPEED, pulseTiming, type PulseSlot } from "./pulseTiming";
import { outlinePath, pathLength, type Pt } from "./shapeOutline";

/** The lit stretch of the pulse, in pixels (the css keyframes use the same 18). */
const PULSE_LENGTH = 18;

type Props = {
  geometry: JourneyGeometry;
  bands: readonly Band[];
  hidden: ReadonlySet<string>;
  /** The selected step's route edges, each with its depth along the route. */
  pulseEdges: ReadonlyMap<number, number>;
  width: number;
  height: number;
};

const svgPoints = (points: readonly Pt[]) => points.map((p) => `${p.x},${p.y}`).join(" ");
const finite = (n: number | null): n is number => n !== null && Number.isFinite(n);

/** One stretch the pulse runs: a line, or the way round a step. */
type Run = PulseSlot & { key: string; leg: boolean; points: string; length: number };

function JourneyPulsesView({ geometry, bands, hidden, pulseEdges, width, height }: Props) {
  const lines = new Map<number, Pt[]>();
  for (const i of pulseEdges.keys()) {
    const e = geometry.edges[i];
    if (!e || hidden.has(e.from) || hidden.has(e.to)) continue;
    const points = edgePoints(e, bands);
    if (points) lines.set(i, points);
  }
  if (lines.size === 0) return null;

  const nodes = new Map(geometry.nodes.map((n) => [n.id, n]));
  const rounds = new Map<string, Pt[]>();
  const roundLength = (into: number, out: number) => {
    const n = nodes.get(geometry.edges[out].from);
    if (!n || !finite(n.x) || !finite(n.y) || !finite(n.w) || !finite(n.h)) return 0;
    const arriving = lines.get(into)!;
    const box = { x: n.x, y: shiftY(n.y, bands), w: n.w, h: n.h };
    const path = outlinePath(JOURNEY_KINDS[n.kind].shape, box, arriving[arriving.length - 1], lines.get(out)![0]);
    rounds.set(`${into}:${out}`, path);
    return pathLength(path);
  };
  const edges = [...lines].map(([i, points]) => ({
    index: i,
    from: geometry.edges[i].from,
    to: geometry.edges[i].to,
    length: pathLength(points),
    depth: pulseEdges.get(i)!,
  }));
  const { timing, legs, period } = pulseTiming(edges, roundLength);
  const runs: Run[] = [
    ...edges.map((e) => ({ key: `${e.index}`, leg: false, points: svgPoints(lines.get(e.index)!), length: e.length, ...timing.get(e.index)! })),
    ...legs
      .filter((l) => l.duration > 0)
      .map((l) => ({
        key: `${l.into}:${l.out}`,
        leg: true,
        points: svgPoints(rounds.get(`${l.into}:${l.out}`)!),
        length: l.duration * PULSE_SPEED,
        start: l.start,
        duration: l.duration,
      })),
  ];
  // Keyed by what is shown and where, so the layer remounts as one and every run starts together.
  const layerKey = `${runs.map((r) => `${r.key}:${r.points}`).join("|")}@${period.toFixed(3)}`;
  return (
    <svg aria-hidden data-journey-pulses className="pointer-events-none absolute left-0 top-0 overflow-visible" width={width} height={height}>
      <g key={layerKey}>
        {runs.flatMap((r) =>
          ["journey-pulse", "journey-pulse-head"].map((cls) => (
            <polyline
              key={`${r.key}:${cls}`}
              data-pulse=""
              data-pulse-leg={r.leg ? "" : undefined}
              className={cls}
              points={r.points}
              fill="none"
              style={
                {
                  "--start": r.start,
                  "--dur": r.duration,
                  "--period": period,
                  animationDuration: `${period}s`,
                  // One dash, and a gap longer than any distance it travels, so no second copy ever shows on the line.
                  strokeDasharray: `${cls === "journey-pulse" ? PULSE_LENGTH : 0.0001} ${(PULSE_SPEED * period + r.length + 2 * PULSE_LENGTH).toFixed(1)}`,
                } as CSSProperties
              }
            />
          )),
        )}
      </g>
    </svg>
  );
}

const JourneyPulses = memo(JourneyPulsesView);
export default JourneyPulses;
