/** A small seeded generator, so the drawn scene is the same on every run. */
export function seeded(seed = 1): () => number {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** A canvas stand-in that records what was filled. */
export function fakeContext() {
  const rects: { x: number; y: number; s: number; colour: string; alpha: number }[] = [];
  const g = {
    fillStyle: "",
    globalAlpha: 1,
    fillRect(x: number, y: number, s: number) {
      rects.push({ x: x + s / 2, y: y + s / 2, s, colour: String(g.fillStyle), alpha: g.globalAlpha });
    },
    setTransform() {},
    clearRect() {
      rects.length = 0;
    },
  };
  return { g: g as unknown as CanvasRenderingContext2D, rects };
}
