import { useEffect, useRef } from "react";
import { onCelebrate } from "../../lib/celebrate";
import { useSnowOff } from "../../lib/snow";
import CountdownTag from "../christmas/CountdownTag";
import { isNewYearsEve } from "../christmas/Fireworks";
import { HitContext, useDecorPresses, useReducedMotion, useThemeIs } from "../decorShared";
import { Scene, type ScenePalette } from "./scene";
import { SnowField } from "./snowField";

/** The Christmas 2027 theme's scenery: one canvas over the whole window with
 * the dot-drawn snow (scene.ts, snowField.ts), the days-to-Christmas words
 * when the cabin is pressed, a burst after a full upload and fireworks on New
 * Year's Eve. Decoration: aria-hidden, takes no click, never in a docs
 * capture, and nothing is scheduled while the window is hidden. The Snow
 * switch takes away the snow and keeps the scene; reduced motion draws one
 * still picture per resize. */

type Random = () => number;

const FRAME_MS = 1000 / 30;
const FIRST_FIREWORK_S = 10;
const BETWEEN_FIREWORKS_S = [40, 60] as const;
const realNow = () => new Date();

function readColours(): { scene: ScenePalette; snow: string } {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string) => style.getPropertyValue(`--dots-${name}`).trim();
  return {
    scene: {
      g: read("pine"),
      G: read("pine-light"),
      y: read("gold"),
      r: read("red"),
      b: read("blue"),
      w: read("snow"),
      n: read("wood"),
      N: read("wood-light"),
      s: read("santa"),
    },
    snow: read("snow"),
  };
}

export default function DotScenery({ random = Math.random, now = realNow }: { random?: Random; now?: () => Date }) {
  const on = useThemeIs("christmas-2027");
  const register = useDecorPresses(on);
  if (!on) return null;
  return (
    <HitContext.Provider value={register}>
      <Canvas random={random} now={now} />
    </HitContext.Provider>
  );
}

/** Mounted only while the theme is on, so leaving it stops everything. `random`
 * and `now` must be stable. */
function Canvas({ random, now }: { random: Random; now: () => Date }) {
  const reduced = useReducedMotion();
  const snowOff = useSnowOff();
  const root = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const cabin = useRef<HTMLDivElement>(null);
  const anchor = useRef<HTMLDivElement>(null);
  const off = useRef(snowOff);
  off.current = snowOff;
  const redraw = useRef(() => {});

  useEffect(() => {
    const el = canvas.current!;
    // The layer itself takes no room, so its parent is the content column.
    const column = root.current!.parentElement!;
    const g = el.getContext("2d");
    const field = new SnowField(random);
    const scene = new Scene(random);
    const colours = readColours();
    let w = -1;
    let h = -1;
    let left = 0;
    let ratio = 1;
    let request = 0;
    let previous: number | null = null;
    let pointer: { x: number; y: number } | null = null;
    let untilFirework = FIRST_FIREWORK_S;

    const placeCabin = () => {
      const box = scene.cabinBox();
      // Off screen rather than hidden: a hidden box reads as (0, 0).
      const x = box.w ? box.x : -9999;
      Object.assign(cabin.current!.style, {
        left: `${x}px`,
        top: `${box.y}px`,
        width: `${box.w}px`,
        height: `${box.h}px`,
      });
      Object.assign(anchor.current!.style, { left: `${x + box.w / 2}px`, top: `${box.y}px` });
    };

    const tick = (dt: number) => {
      const snowOn = !reduced && !off.current;
      if (!reduced) {
        // With the snow off only the wind goes on: the smoke leans with it.
        if (snowOn) field.step(dt);
        else field.blowOn(dt);
        // Read each frame, so a window left open over midnight follows.
        if (!isNewYearsEve(now())) {
          untilFirework = FIRST_FIREWORK_S;
        } else if ((untilFirework -= dt) <= 0) {
          scene.firework();
          const [lo, hi] = BETWEEN_FIREWORKS_S;
          untilFirework = lo + random() * (hi - lo);
        }
      }
      scene.step(reduced ? 0 : dt, { wind: field.wind, pile: field.pile, w, h, left, snowOn });
      if (!g) return;
      g.setTransform(ratio, 0, 0, ratio, 0, 0);
      g.clearRect(0, 0, w, h);
      scene.draw(g, colours.scene);
      if (snowOn) field.draw(g, colours.snow);
    };

    // Called on every step of the rail's open and close: only a new window
    // size is worth a new canvas and new drifts.
    const fit = () => {
      const [nextW, nextH, nextRatio] = [window.innerWidth, window.innerHeight, window.devicePixelRatio || 1];
      left = Math.max(0, column.getBoundingClientRect().left);
      if (nextW !== w || nextH !== h || nextRatio !== ratio) {
        [w, h, ratio] = [nextW, nextH, nextRatio];
        el.width = Math.round(w * ratio);
        el.height = Math.round(h * ratio);
        field.resize(w, h);
      }
      tick(0);
      placeCabin();
    };

    const frame = (time: number) => {
      request = requestAnimationFrame(frame);
      if (previous === null) {
        previous = time;
        return;
      }
      const gap = time - previous;
      if (gap < FRAME_MS - 4) return;
      previous = time;
      tick(Math.min(gap, 100) / 1000);
    };
    const stop = () => {
      cancelAnimationFrame(request);
      request = 0;
      previous = null;
      pointer = null;
    };
    const start = () => {
      if (g && !reduced && !document.hidden && !request) request = requestAnimationFrame(frame);
    };
    const onVisibility = () => (document.hidden ? stop() : start());

    const onMove = (e: PointerEvent) => {
      const next = { x: e.clientX, y: e.clientY };
      if (!off.current) {
        if (pointer) field.sweep(pointer.x, pointer.y, next.x, next.y);
        scene.hover(next.x, next.y, (x, y) => field.shed(x, y));
      }
      pointer = next;
    };
    const onLeave = () => {
      pointer = null;
    };

    fit();
    window.addEventListener("resize", fit);
    // The rail can change the column's edge without the window changing.
    const observer = new ResizeObserver(fit);
    observer.observe(column);
    let unsubscribe = () => {};
    if (!reduced) {
      document.addEventListener("visibilitychange", onVisibility);
      window.addEventListener("pointermove", onMove, { passive: true });
      document.addEventListener("pointerleave", onLeave);
      unsubscribe = onCelebrate(() => {
        // Nobody is looking at a hidden window, and the moment does not wait.
        if (!document.hidden) scene.celebrate();
      });
    }
    redraw.current = () => {
      if (off.current) field.clear();
      tick(0);
    };
    start();

    return () => {
      stop();
      redraw.current = () => {};
      unsubscribe();
      observer.disconnect();
      window.removeEventListener("resize", fit);
      window.removeEventListener("pointermove", onMove);
      document.removeEventListener("pointerleave", onLeave);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [random, now, reduced]);

  // The switch shows at once, not at the next frame.
  useEffect(() => redraw.current(), [snowOff]);

  return (
    <div ref={root} className="dots-decor" aria-hidden="true">
      <canvas ref={canvas} className="dots-canvas" aria-hidden="true" />
      <div ref={cabin} className="dots-cabin" />
      <div ref={anchor} className="dots-tag-anchor">
        <CountdownTag now={now} target={cabin} />
      </div>
    </div>
  );
}
