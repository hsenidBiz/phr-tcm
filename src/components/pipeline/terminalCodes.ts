// Terminal colour codes in a build log. Scripts print them for a console;
// here they are clutter around the text, so they go and the colour is kept.

const ESC = String.fromCharCode(27);
const BEL = String.fromCharCode(7);

/** Any terminal sequence: a control one (its colour is read), a character
 * set, or a title or link. */
const SEQUENCE = new RegExp(
  `${ESC}(?:\\[([0-9;:?<=>]*)([@-~])|[()][0-9A-Z]|\\][^${BEL}${ESC}]*(?:${BEL}|${ESC}\\\\))`,
  "g",
);
/** A colour code whose escape character was lost on the way. "[30m]" and
 * "[30ms]" are a time in brackets, not a code. */
const BARE = /\[(\d{1,3}(?:;\d{1,3})*)(m)(?![a-z]{0,4}\])/g;
const COLOUR = /(?:^|;)(?:3[0-7]|9[0-7])(?:;|$)/;
const RESET = /^(?:0|39)$/;

/** Without the escape a code could be the text itself, so a line has to
 * turn a colour on and later off again before any of it is removed. */
function hasBareCodes(line: string): boolean {
  let on = false;
  for (const [, codes] of line.matchAll(BARE)) {
    if (COLOUR.test(codes)) on = true;
    else if (on && RESET.test(codes)) return true;
  }
  return false;
}

/** The app's colour for each terminal one; the greys keep the line's own. */
const TONES: Record<number, string> = {
  1: "text-danger",
  2: "text-success",
  3: "text-warning",
  4: "text-info",
  5: "text-accent",
  6: "text-info",
};

/** The colour after a code, given the one before it. */
function toneAfter(codes: string, before: string): string {
  let tone = before;
  const parts = codes.split(/[;:]/).map(Number);
  for (let i = 0; i < parts.length; i++) {
    const n = parts[i];
    if (n === 38 || n === 48) {
      // From the 256 or the full palette, whose numbers follow: no match
      // among the app's colours, and a background is not the text's.
      if (n === 38) tone = "";
      i += parts[i + 1] === 5 ? 2 : 4;
    } else if (n === 0 || n === 39) tone = "";
    else if ((n >= 30 && n <= 37) || (n >= 90 && n <= 97)) tone = TONES[n % 10] ?? "";
  }
  return tone;
}

/** A line without its terminal codes, and the colour they gave it when all
 * of its text had the same one. */
export function readTerminalLine(line: string): { text: string; tone: string } {
  const escaped = line.includes(ESC);
  if (!escaped && !hasBareCodes(line)) return { text: line, tone: "" };
  let text = "";
  let tone = "";
  let at = 0;
  const seen = new Set<string>();
  const take = (piece: string) => {
    text += piece;
    if (piece.trim() !== "") seen.add(tone);
  };
  for (const m of line.matchAll(escaped ? SEQUENCE : BARE)) {
    take(line.slice(at, m.index));
    if (m[2] === "m") tone = toneAfter(m[1], tone);
    at = m.index + m[0].length;
  }
  take(line.slice(at));
  return { text, tone: seen.size === 1 ? [...seen][0] : "" };
}
