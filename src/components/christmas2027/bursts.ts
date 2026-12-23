/** The two short shows in dots: the burst after a full upload and a New Year's
 * Eve firework. No DOM, and each ends by itself. */
import type { Tone } from "./sprites";

/** Draws one dot. */
export type Dot = (x: number, y: number, tone: Tone, alpha: number, size: number) => void;

const CELEBRATE_S = 1.5;
const PIECES = 18;
const DELAY_S = 0.25;
const TRAIL_S = 0.6;
const FIREWORK_S = 2.4;
const SPARKS = 16;
const RADIUS = 44;

export type Burst = {
  age: number;
  life: number;
  draw: (dot: Dot, age: number) => void;
};

const ease = (t: number) => 1 - (1 - t) ** 3;

/** Dots rising from (`x`, `floor`) and fading: snow white with some gold. */
export function celebration(random: () => number, x: number, floor: number): Burst {
  const pieces = Array.from({ length: PIECES }, (_, i) => ({
    dx: (random() * 2 - 1) * 90,
    dy: 70 + random() * 90,
    delay: random() * DELAY_S,
    tone: (i % 3 === 0 ? "y" : "w") as Tone,
  }));
  return {
    age: 0,
    life: CELEBRATE_S + DELAY_S,
    draw(dot, age) {
      for (const p of pieces) {
        const t = (age - p.delay) / CELEBRATE_S;
        if (t < 0 || t >= 1) continue;
        dot(x + p.dx * ease(t), floor - p.dy * ease(t), p.tone, 1 - t, p.tone === "y" ? 3.6 : 2.8);
      }
    },
  };
}

/** A trail up to (`x`, `y`), then a ring of dots that falls and fades. */
export function firework(random: () => number, x: number, y: number): Burst {
  const tone = (["r", "y", "b", "G"] as const)[Math.floor(random() * 4) % 4];
  return {
    age: 0,
    life: FIREWORK_S,
    draw(dot, age) {
      if (age < TRAIL_S) {
        const head = y + 60 * (1 - age / TRAIL_S);
        for (let i = 0; i < 4; i++) dot(x, head + i * 6, tone, 0.9 - i * 0.22, 2.6);
        return;
      }
      const t = (age - TRAIL_S) / (FIREWORK_S - TRAIL_S);
      for (let i = 0; i < SPARKS; i++) {
        const angle = (i / SPARKS) * Math.PI * 2;
        const reach = RADIUS * ease(t);
        dot(x + Math.cos(angle) * reach, y + Math.sin(angle) * reach + 30 * t * t, i % 3 ? tone : "w", 1 - t, 3);
      }
    },
  };
}
