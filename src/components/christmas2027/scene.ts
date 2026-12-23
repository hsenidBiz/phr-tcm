/** The Christmas 2027 scene, with no DOM: lights along the top, a cabin with
 * smoke that leans with the wind, a parked sleigh that stands on the drift
 * under it, a tree, and snow that settles on the tree and the roof. */
import { celebration, firework, type Burst, type Dot } from "./bursts";
import { CELL } from "./snowField";
import { SLEIGH, STAR, TREE, TREE_EDGE, TREE_LIGHTS, TREE_ROWS, type Tone } from "./sprites";

/** Scenery dots sit on a finer grid than the snow. */
const D = 4;
/** Narrower content than this has no room beside the tree: tree only. */
const CABIN_MIN_WIDTH = 420;
const MAX_STEP_S = 0.1;
/** Seconds for a bare tree or roof to be fully dusted again. */
const SETTLE_S = 70;
// The top lights keep off the title bar's ends: the badge on the left of the
// content, the window buttons on the right. Too short a string is left out.
const LIGHTS_FROM_LEFT = 40;
// The title bar starts at the window's edge, so a collapsed rail cannot bring the string onto its title and badges.
const LIGHTS_MIN_START = 300;
const LIGHTS_FROM_RIGHT = 150;
const LIGHTS_MIN_SPAN = 80;

export type ScenePalette = Record<Tone, string>;

export type SceneFrame = {
  wind: number;
  /** The snow field's rows per column. */
  pile: readonly number[];
  w: number;
  h: number;
  /** The content column's left edge in canvas pixels. */
  left: number;
  snowOn: boolean;
};

export class Scene {
  private t = 0;
  private treeSnow = 0;
  private roofSnow = 0;
  private smoke: { x: number; y: number; a: number }[] = [];
  private nextSmoke = 0;
  private rest = 0;
  private w = 0;
  private h = 0;
  private left = 0;
  private shows: Burst[] = [];
  /** How much snow each tree edge cell needs before it shows. */
  private readonly treeNeed: number[];

  constructor(private readonly random: () => number = Math.random) {
    this.treeNeed = TREE_EDGE.map(() => random());
  }

  /** How far the sleigh stands above the ground. */
  get sleighRest(): number {
    return this.rest;
  }
  /** How many bursts are still showing. */
  get bursts(): number {
    return this.shows.length;
  }

  private get hasCabin(): boolean {
    return this.w - this.left >= CABIN_MIN_WIDTH;
  }
  private tree() {
    return { x: this.w - 96, y: this.h - (TREE_ROWS + 4) * D };
  }
  private cabin() {
    return { x: this.left + 32, y: this.h - 21 * D };
  }
  private sleigh() {
    return { x: this.cabin().x + 31 * D, y: this.h - SLEIGH.length * 3 - this.rest + 4 };
  }

  /** The cabin's box, all zero when there is no cabin. */
  cabinBox(): { x: number; y: number; w: number; h: number } {
    if (!this.hasCabin) return { x: 0, y: 0, w: 0, h: 0 };
    return { ...this.cabin(), w: 27 * D, h: 21 * D };
  }

  step(seconds: number, frame: SceneFrame): void {
    const dt = Math.max(0, Math.min(MAX_STEP_S, seconds));
    const { wind, pile, snowOn } = frame;
    this.w = frame.w;
    this.h = frame.h;
    this.left = frame.left;
    this.t += dt;
    this.treeSnow = snowOn ? Math.min(1, this.treeSnow + dt / SETTLE_S) : 0;
    this.roofSnow = snowOn ? Math.min(1, this.roofSnow + dt / SETTLE_S) : 0;

    if (dt > 0 && this.hasCabin && (this.nextSmoke -= dt) <= 0) {
      this.nextSmoke = 0.5;
      const c = this.cabin();
      this.smoke.push({ x: c.x + 21 * D, y: c.y + D, a: 0.5 });
    }
    for (const p of this.smoke) {
      p.y -= 13 * dt;
      p.x += (wind * 0.4 + Math.sin(this.t + p.y / 14) * 7) * dt;
      p.a -= 0.09 * dt;
    }
    this.smoke = this.smoke.filter((p) => p.a > 0);

    // Parked beside the cabin, standing on whatever snow is under it.
    const from = Math.max(0, Math.floor(this.sleigh().x / CELL));
    const under = snowOn ? pile.slice(from, from + 11) : [];
    const depth = under.length ? (under.reduce((a, b) => a + b, 0) / under.length) * CELL : 0;
    this.rest += (depth - this.rest) * Math.min(1, dt * 2);

    for (const s of this.shows) s.age += dt;
    this.shows = this.shows.filter((s) => s.age < s.life);
  }

  /** The pointer is at (x, y): what it touches drops its snow, once. */
  hover(x: number, y: number, shed: (x: number, y: number) => void): void {
    const t = this.tree();
    if (this.treeSnow > 0.1 && Math.abs(x - t.x) < 60 && y > t.y) {
      TREE_EDGE.forEach(([dx, r], i) => {
        if (this.treeNeed[i] < this.treeSnow) shed(t.x + dx * D, t.y + r * D);
      });
      this.treeSnow = 0;
    }
    const c = this.cabin();
    if (this.hasCabin && this.roofSnow > 0.1 && x > c.x && x < c.x + 27 * D && y > c.y && y < c.y + 13 * D) {
      for (let i = 0; i < 27; i++) shed(c.x + i * D, c.y + (Math.abs(i - 13) * 0.62 + 3) * D);
      this.roofSnow = 0;
    }
  }

  /** About 1.5 s of dots rising from the bottom centre of the content. */
  celebrate(): void {
    this.shows.push(celebration(this.random, this.left + (this.w - this.left) / 2, this.h));
  }

  /** One firework, opening 40-90 px from the top. */
  firework(): void {
    this.shows.push(firework(this.random, this.w * (0.08 + this.random() * 0.84), 40 + this.random() * 50));
  }

  draw(g: CanvasRenderingContext2D, palette: ScenePalette): void {
    const dot: Dot = (x, y, tone, alpha, size) => {
      g.globalAlpha = alpha;
      g.fillStyle = palette[tone];
      g.fillRect(x - size / 2, y - size / 2, size, size);
    };
    this.drawTopLights(dot);
    if (this.hasCabin) this.drawCabin(dot);
    this.drawTree(dot);
    if (this.hasCabin) this.drawSleigh(dot);
    for (const s of this.shows) s.draw(dot, s.age);
    g.globalAlpha = 1;
  }

  private drawTopLights(dot: Dot): void {
    const start = Math.max(this.left + LIGHTS_FROM_LEFT, LIGHTS_MIN_START);
    const end = this.w - LIGHTS_FROM_RIGHT;
    if (end - start < LIGHTS_MIN_SPAN) return;
    for (let x = start, i = 0; x <= end; x += 8, i++) {
      const y = 6 + 9 * Math.abs(Math.sin(((x - start) / 168) * Math.PI));
      dot(x, y, "g", 0.5, 1.8);
      if (i % 5 !== 2) continue;
      const on = 0.5 + 0.5 * Math.sin(this.t * 1.3 + i * 1.9);
      const tone = (["r", "y", "b"] as const)[Math.floor(i / 5) % 3];
      dot(x, y + 6, tone, 0.18 * on, 11);
      dot(x, y + 6, tone, 0.45 + 0.5 * on, 4.5);
    }
  }

  private drawCabin(dot: Dot): void {
    const c = this.cabin();
    // Roof, then chimney.
    for (let r = 0; r < 13; r++) {
      for (let i = 0; i < 27; i++) {
        const top = Math.floor(Math.abs(i - 13) * 0.62) + 3;
        if (r >= top && r < top + 3) {
          dot(c.x + i * D, c.y + r * D, r === top && ((i * 7) % 10) / 10 < this.roofSnow ? "w" : "s", 0.9, 2.8);
        }
      }
    }
    for (let r = 2; r < 7; r++) {
      for (let i = 20; i < 23; i++) {
        if (r < Math.floor(Math.abs(i - 13) * 0.62) + 3) dot(c.x + i * D, c.y + r * D, "n", 0.9, 2.8);
      }
    }
    // Walls, two flickering windows and the door.
    const glow = 0.75 + 0.15 * Math.sin(this.t * 2.1) + 0.08 * Math.sin(this.t * 7.3);
    for (let r = 7; r < 21; r++) {
      for (let i = 3; i < 24; i++) {
        if (r < Math.floor(Math.abs(i - 13) * 0.62) + 6) continue;
        const window = r > 11 && r < 16 && ((i > 4 && i < 9) || (i > 17 && i < 22));
        const door = r > 12 && i > 10 && i < 16;
        if (window) dot(c.x + i * D, c.y + r * D, "y", glow, 3.2);
        else dot(c.x + i * D, c.y + r * D, door ? "s" : r % 3 ? "n" : "N", door ? 0.8 : 0.65, 2.8);
      }
    }
    for (const p of this.smoke) dot(Math.round(p.x / D) * D, Math.round(p.y / D) * D, "w", p.a, 2.4);
  }

  private drawTree(dot: Dot): void {
    const t = this.tree();
    for (let r = TREE_ROWS; r < TREE_ROWS + 4; r++) {
      for (let i = -1; i <= 1; i++) dot(t.x + i * D, t.y + r * D, "n", 0.9, 2.8);
    }
    for (const [i, r, tone] of TREE) dot(t.x + i * D, t.y + r * D, tone, tone === "G" ? 0.85 : 0.7, 2.8);
    TREE_EDGE.forEach(([i, r], n) => {
      if (this.treeNeed[n] < this.treeSnow) dot(t.x + i * D, t.y + r * D, "w", 0.9, 2.8);
    });
    TREE_LIGHTS.forEach(([i, r, tone], n) => {
      const on = 0.5 + 0.5 * Math.sin(this.t * 1.6 + n * 2.4);
      dot(t.x + i * D, t.y + r * D, tone, 0.2 * on, 13);
      dot(t.x + i * D, t.y + r * D, tone, 0.6 + 0.4 * on, 4.4);
    });
    for (const [i, r] of STAR) dot(t.x + i * D, t.y + r * D, "y", 1, 3.2);
  }

  private drawSleigh(dot: Dot): void {
    const s = this.sleigh();
    SLEIGH.forEach((line, r) => {
      for (let i = 0; i < line.length; i++) {
        if (line[i] !== ".") dot(s.x + i * 3, s.y + r * 3, line[i] as Tone, 0.6, 2.2);
      }
    });
  }
}
