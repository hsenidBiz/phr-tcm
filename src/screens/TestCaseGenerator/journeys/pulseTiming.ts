// When each route edge's pulse runs. The pulse crosses every line, and every
// shape's outline between two lines, at one speed, so a run lasts its length
// over that speed. It reaches a step, travels round it to each line leaving
// (a leg), and that line starts when the latest of its legs ends, so the run
// flows step to step. Every run shares one period so all restart together.
export const PULSE_SPEED = 240;
/** Seconds the line rests between one run and the next. */
export const PULSE_PAUSE = 0.4;

export type PulseEdge = {
  index: number;
  from: string;
  to: string;
  /** On-screen length in pixels. */
  length: number;
  /** The `from` step's longest distance (in edges) from a route source. */
  depth: number;
};

export type PulseSlot = { start: number; duration: number };
/** The run round a step, from the end of edge `into` to the start of edge `out`. */
export type PulseLeg = PulseSlot & { into: number; out: number };

/** `legLength` is the on-screen length round the step between two edges; 0 is no leg at all. */
export function pulseTiming(
  edges: readonly PulseEdge[],
  legLength: (into: number, out: number) => number = () => 0,
): { timing: Map<number, PulseSlot>; legs: PulseLeg[]; period: number } {
  const timing = new Map<number, PulseSlot>();
  const legs: PulseLeg[] = [];
  const arrivals = new Map<string, { into: number; end: number }[]>();
  let longest = 0;
  // Shallower edges first, so every pulse into a step is placed before one leaves it.
  for (const edge of [...edges].sort((a, b) => a.depth - b.depth)) {
    let start = 0;
    for (const { into, end } of arrivals.get(edge.from) ?? []) {
      const leg = { into, out: edge.index, start: end, duration: legLength(into, edge.index) / PULSE_SPEED };
      legs.push(leg);
      start = Math.max(start, leg.start + leg.duration);
    }
    const duration = edge.length / PULSE_SPEED;
    const end = start + duration;
    timing.set(edge.index, { start, duration });
    // A self-link closes a cycle: it never holds up the step it leaves.
    if (edge.from !== edge.to) arrivals.set(edge.to, [...(arrivals.get(edge.to) ?? []), { into: edge.index, end }]);
    longest = Math.max(longest, end);
  }
  return { timing, legs, period: longest + PULSE_PAUSE };
}
