/** The Christmas 2027 snow, with no DOM: flakes snapped to an 8 px grid, a
 * gust now and then, drifts that build along the bottom and scatter when the
 * pointer passes over them. */

export const CELL = 8;
export const MAX_ROWS = 10;
const BRUSH = 4;
/** Loose dots (swept or shaken off) never pass this, however they are made. */
const MAX_PUFFS = 400;
const MAX_STEP_S = 0.1;

export type Flake = { x: number; y: number; speed: number; tone: number; sway: number };
export type Puff = { x: number; y: number; vx: number; vy: number; life: number };

export class SnowField {
  private w = 0;
  private h = 0;
  private cols = 0;
  private drift: number[] = [];
  private caps: number[] = [];
  private falling: Flake[] = [];
  private loose: Puff[] = [];
  private blow = 0;
  private gustTo = 0;
  private gustLeft = 0;
  private nextGust: number;
  private time = 0;
  private readonly phase: number;

  constructor(private readonly random: () => number = Math.random) {
    this.nextGust = this.between(8, 20);
    this.phase = random() * 100;
  }

  /** Rows of snow in each column. */
  get pile(): number[] {
    return this.drift;
  }
  get cap(): readonly number[] {
    return this.caps;
  }
  get flakes(): readonly Flake[] {
    return this.falling;
  }
  get puffs(): readonly Puff[] {
    return this.loose;
  }
  get wind(): number {
    return this.blow;
  }

  private between(a: number, b: number): number {
    return a + this.random() * (b - a);
  }

  private flake(y: number): Flake {
    const depth = this.random();
    return {
      x: this.random() * this.w,
      y,
      speed: 16 + depth * 26,
      tone: depth < 0.6 ? 0 : depth < 0.88 ? 1 : 2,
      sway: this.random() * 6.28,
    };
  }

  /** A zero size (a minimised window) is only noted, so the drifts wait. */
  resize(w: number, h: number): void {
    this.w = w;
    this.h = h;
    if (w <= 0 || h <= 0) return;
    const cols = Math.ceil(w / CELL) + 1;
    // Uneven drifts: each column has its own full height, from slow waves.
    this.caps = Array.from({ length: cols }, (_, c) => {
      const x = c * CELL;
      const p = this.phase;
      const v =
        0.45 + 0.3 * Math.sin(x / 310 + p) + 0.17 * Math.sin(x / 127 + p * 2.3) + 0.08 * Math.sin(x / 47 + p * 5);
      return Math.max(2, Math.min(MAX_ROWS, Math.round(2 + v * (MAX_ROWS - 2))));
    });
    this.drift = Array.from({ length: cols }, (_, c) => Math.min(this.drift[c] ?? 0, this.caps[c]));
    this.cols = cols;
    const want = Math.max(60, Math.min(340, Math.round((w * h) / 4800)));
    while (this.falling.length < want) this.falling.push(this.flake(this.random() * h));
    this.falling.length = want;
    for (const f of this.falling) f.x %= w;
  }

  private gust(): void {
    this.gustTo = this.between(70, 150) * (this.random() < 0.5 ? -1 : 1);
    this.gustLeft = this.between(2.5, 5);
  }

  /** The wind alone, for when no snow is shown: nothing falls or lands. */
  blowOn(seconds: number): void {
    const dt = Math.max(0, Math.min(MAX_STEP_S, seconds));
    this.time += dt;
    if (this.gustLeft > 0) {
      this.gustLeft -= dt;
      if (this.gustLeft <= 0) {
        this.gustTo = 0;
        this.nextGust = this.between(20, 60);
      }
    } else if ((this.nextGust -= dt) <= 0) {
      this.gust();
    }
    this.blow += (this.gustTo - this.blow) * Math.min(1, dt * 1.2);
  }

  step(seconds: number): void {
    const dt = Math.max(0, Math.min(MAX_STEP_S, seconds));
    this.blowOn(dt);
    if (this.w <= 0 || this.h <= 0) return;
    for (let i = 0; i < this.falling.length; i++) {
      const f = this.falling[i];
      f.x += (Math.sin(this.time * 0.6 + f.sway) * 5 + this.blow * (0.5 + f.speed / 42)) * dt;
      f.y += f.speed * dt;
      f.x = ((f.x % this.w) + this.w) % this.w;
      // Rounding can turn a tiny negative into the width itself.
      if (f.x >= this.w) f.x = 0;
      const c = Math.floor(f.x / CELL);
      if (f.y >= this.h - this.drift[c] * CELL) {
        this.land(c);
        this.falling[i] = this.flake(-CELL * this.random() * 4);
      }
    }
    this.loose = this.loose.filter((p) => {
      p.vy += 160 * dt;
      p.x += (p.vx + this.blow) * dt;
      p.y += p.vy * dt;
      p.life -= dt;
      return p.life > 0 && p.y < this.h;
    });
  }

  private land(column: number): void {
    let c = column;
    // A flake on a steep edge rolls to the lower side.
    for (let i = 0; i < 6; i++) {
      const l = c > 0 ? this.drift[c - 1] : 99;
      const r = c < this.cols - 1 ? this.drift[c + 1] : 99;
      if (this.drift[c] - Math.min(l, r) < 2) break;
      c += l < r || (l === r && this.random() < 0.5) ? -1 : 1;
    }
    if (this.drift[c] < this.caps[c]) this.drift[c]++;
  }

  /** The pointer went from one point to another. */
  sweep(x0: number, y0: number, x1: number, y1: number): void {
    if (this.w <= 0 || this.h <= 0) return;
    const n = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / (CELL * 2)));
    for (let i = 1; i <= n; i++) this.brush(x0 + ((x1 - x0) * i) / n, y0 + ((y1 - y0) * i) / n, x1 - x0);
  }

  private brush(x: number, y: number, dx: number): void {
    const mid = Math.round(x / CELL);
    const row = (this.h - y) / CELL;
    if (row > MAX_ROWS + BRUSH) return;
    for (let c = Math.max(0, mid - BRUSH); c <= Math.min(this.cols - 1, mid + BRUSH); c++) {
      const reach = Math.sqrt(BRUSH * BRUSH - (c - mid) ** 2);
      const left = Math.max(0, Math.floor(row - reach));
      for (let r = left; r < this.drift[c]; r++) {
        this.puff({
          x: c * CELL,
          y: this.h - (r + 0.5) * CELL,
          vx: Math.sign(dx) * this.between(10, 70) + (c - mid) * 9,
          vy: -this.between(30, 110),
          life: this.between(0.5, 1.2),
        });
      }
      this.drift[c] = Math.min(this.drift[c], left);
    }
  }

  private puff(p: Puff): void {
    if (this.loose.length < MAX_PUFFS) this.loose.push(p);
  }

  /** One dot of snow shaken off something above the drifts. */
  shed(x: number, y: number): void {
    this.puff({ x, y, vx: this.between(-35, 35), vy: -this.between(5, 50), life: this.between(0.5, 1.3) });
  }

  /** The drifts and loose dots go at once; the flakes keep falling. */
  clear(): void {
    this.drift = this.drift.map(() => 0);
    this.loose = [];
  }

  draw(g: CanvasRenderingContext2D, colour: string): void {
    g.fillStyle = colour;
    const at = (v: number) => Math.round(v / CELL) * CELL;
    const dot = (x: number, y: number, s: number) => g.fillRect(x - s / 2, y - s / 2, s, s);
    for (let t = 0; t < 3; t++) {
      g.globalAlpha = [0.35, 0.55, 0.8][t];
      const s = [1.3, 2, 2.6][t];
      for (const f of this.falling) if (f.tone === t) dot(at(f.x), at(f.y), s);
    }
    for (const big of [false, true]) {
      g.globalAlpha = big ? 0.6 : 0.4;
      const s = big ? 2.6 : 1.5;
      for (let c = 0; c < this.cols; c++) {
        for (let r = 0; r < this.drift[c]; r++) {
          if (((c + r) % 2 === 0) === big) dot(c * CELL, this.h - (r + 0.5) * CELL, s);
        }
      }
    }
    for (const p of this.loose) {
      g.globalAlpha = Math.min(0.7, p.life);
      dot(p.x, p.y, 2);
    }
    g.globalAlpha = 1;
  }
}
