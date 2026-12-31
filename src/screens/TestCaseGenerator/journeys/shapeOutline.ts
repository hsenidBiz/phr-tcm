// The way round a step's drawn outline, for the pulse to travel from the line
// that reaches the shape to the line that leaves it. Pure geometry, in the
// canvas's own pixels (y down, so walking the outline below is clockwise).
import type { JourneyShape } from "./journeyKinds";

export type Pt = { x: number; y: number };
export type Box = { x: number; y: number; w: number; h: number };

/** The card's `rounded-md` corner (--radius-md, 0.375rem). */
const BOX_RADIUS = 6;
/** Straight segments per quarter circle. */
const ARC_STEPS = 8;
const EPS = 1e-9;

export function pathLength(points: readonly Pt[]): number {
  let length = 0;
  for (let i = 1; i < points.length; i++) length += Math.hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y);
  return length;
}

/** The outline as a closed polygon, its points in clockwise order. */
function corners(shape: JourneyShape, { x, y, w, h }: Box): Pt[] {
  if (shape === "diamond") {
    return [
      { x: x + w / 2, y },
      { x: x + w, y: y + h / 2 },
      { x: x + w / 2, y: y + h },
      { x, y: y + h / 2 },
    ];
  }
  const r = Math.min(shape === "pill" ? Infinity : BOX_RADIUS, w / 2, h / 2);
  // Top right, bottom right, bottom left, top left: each a quarter turn on from the last.
  const centres = [
    { x: x + w - r, y: y + r },
    { x: x + w - r, y: y + h - r },
    { x: x + r, y: y + h - r },
    { x: x + r, y: y + r },
  ];
  return centres.flatMap((c, quarter) =>
    Array.from({ length: ARC_STEPS + 1 }, (_, i) => {
      const angle = (quarter - 1 + i / ARC_STEPS) * (Math.PI / 2);
      return { x: c.x + r * Math.cos(angle), y: c.y + r * Math.sin(angle) };
    }),
  );
}

/**
 * The shorter way round the shape from `from` to `to`, a tie going clockwise.
 * It starts and ends exactly there, joining the outline at the nearest point to
 * each. A shape with no size gives the two ends alone.
 */
export function outlinePath(shape: JourneyShape, box: Box, from: Pt, to: Pt): Pt[] {
  if (![box.x, box.y, box.w, box.h].every(Number.isFinite) || box.w <= 0 || box.h <= 0) return [from, to];
  const ring = corners(shape, box);
  // Each point's distance along the outline, clockwise from the first.
  const along: number[] = [];
  let total = 0;
  ring.forEach((p, i) => {
    along.push(total);
    total += pathLength([p, ring[(i + 1) % ring.length]]);
  });

  const nearest = (p: Pt) => {
    let best = { point: ring[0], at: 0, away: Infinity };
    ring.forEach((a, i) => {
      const b = ring[(i + 1) % ring.length];
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const square = dx * dx + dy * dy;
      const t = square === 0 ? 0 : Math.min(1, Math.max(0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / square));
      const point = { x: a.x + t * dx, y: a.y + t * dy };
      const away = Math.hypot(p.x - point.x, p.y - point.y);
      if (away < best.away - EPS) best = { point, at: along[i] + t * Math.sqrt(square), away };
    });
    return best;
  };
  const start = nearest(from);
  const end = nearest(to);

  const ahead = (a: number, b: number) => (b - a + total) % total;
  const clockwise = ahead(start.at, end.at) <= total / 2 + 1e-6;
  const offset = (at: number) => (clockwise ? ahead(start.at, at) : ahead(at, start.at));
  const span = offset(end.at);
  const between = ring
    .map((point, i) => ({ point, offset: offset(along[i]) }))
    .filter((v) => v.offset > EPS && v.offset < span - EPS)
    .sort((a, b) => a.offset - b.offset)
    .map((v) => v.point);

  const same = (a: Pt, b: Pt) => Math.hypot(a.x - b.x, a.y - b.y) < 1e-6;
  const path = [from];
  for (const p of [start.point, ...between, end.point]) if (!same(p, path[path.length - 1])) path.push(p);
  // The end is exactly `to`, not the outline's nearly equal point.
  if (path.length > 1 && same(path[path.length - 1], to)) path.pop();
  path.push(to);
  return path;
}
