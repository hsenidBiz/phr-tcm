/** The still shapes of the Christmas 2027 scene, in grid cells. A tone letter
 * names a colour in the scene's palette, never a colour itself. */

export type Tone = "g" | "G" | "y" | "r" | "b" | "w" | "n" | "N" | "s";

/** The sleigh and its one reindeer, 3 px a cell; "." is empty. */
export const SLEIGH: readonly string[] = [
  "......rr................N.N.",
  ".....rrw.................NN.",
  "..yy.www................nnnr",
  "s.yyrrrrr.....yyyyyyyyy.nn..",
  "ss.srrrrs..yyy....nnnnnnn...",
  "sssssssss.y.......nnnnnn....",
  ".sssssss..........n....n....",
  "..w...w...........n....n....",
  "wwwwwwwwww..................",
];

// Three tiers, each widening downwards: first row, last row, half width.
const TIERS = [
  [0, 9, 6],
  [6, 18, 10],
  [14, 29, 14],
] as const;
export const TREE_ROWS = 30;

const half = (row: number) =>
  Math.max(...TIERS.map(([a, b, w]) => (row >= a && row <= b ? Math.round(((row - a) / (b - a)) * w) : -1)));

export type Cell = readonly [dx: number, row: number, tone: Tone];

/** The tree's needles, checkered in two greens. */
export const TREE: Cell[] = [];
/** The cells with sky above them, where snow can settle. */
export const TREE_EDGE: (readonly [dx: number, row: number])[] = [];

for (let r = 0; r < TREE_ROWS; r++) {
  for (let c = -half(r); c <= half(r); c++) {
    TREE.push([c, r, (c + r) % 2 ? "g" : "G"]);
    if (r === 0 || Math.abs(c) > half(r - 1)) TREE_EDGE.push([c, r]);
  }
}

export const TREE_LIGHTS: readonly Cell[] = [
  [-2, 5, "r"], [2, 8, "y"], [-4, 11, "b"], [1, 13, "r"], [6, 15, "y"], [-6, 17, "y"], [0, 19, "b"],
  [5, 21, "r"], [-8, 23, "r"], [-2, 24, "y"], [9, 25, "b"], [3, 27, "y"], [-11, 28, "b"], [12, 28, "r"],
];

export const STAR: readonly (readonly [dx: number, row: number])[] = [
  [0, -3], [0, -2], [-1, -2], [1, -2], [-2, -2], [2, -2], [0, -1], [-1, -1], [1, -1],
];
