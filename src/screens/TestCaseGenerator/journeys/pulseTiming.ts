// When each route edge's pulse runs. The pulse crosses every line at one
// speed, so an edge lasts its length over that speed; it leaves a step when
// the latest pulse arriving there ends, so the run flows step to step. Every
// edge shares one period so all pulses restart together.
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

export function pulseTiming(edges: readonly PulseEdge[]): { timing: Map<number, PulseSlot>; period: number } {
  const timing = new Map<number, PulseSlot>();
  const arrival = new Map<string, number>();
  let longest = 0;
  // Shallower edges first, so every pulse into a step is placed before one leaves it.
  for (const edge of [...edges].sort((a, b) => a.depth - b.depth)) {
    const start = arrival.get(edge.from) ?? 0;
    const duration = edge.length / PULSE_SPEED;
    const end = start + duration;
    timing.set(edge.index, { start, duration });
    // A self-link closes a cycle: it never holds up the step it leaves.
    if (edge.from !== edge.to) arrival.set(edge.to, Math.max(arrival.get(edge.to) ?? 0, end));
    longest = Math.max(longest, end);
  }
  return { timing, period: longest + PULSE_PAUSE };
}
