// Terminal colour codes in a build log. Scripts print them for a console;
// here they are clutter around the text, so they go and the colour is kept.

const ESC = String.fromCharCode(27);

/** Any terminal control sequence, colour or not. */
const SEQUENCE = new RegExp(`${ESC}\\[([0-9;:?<=>]*)[ -/]*([@-~])`, "g");
/** A colour code whose escape character was lost on the way. */
const BARE = /\[(\d{0,3}(?:;\d{1,3})*)(m)/g;
const BARE_RESET = /\[0?m/;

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
  for (const part of codes.split(/[;:]/)) {
    const n = Number(part);
    // A colour from the 256 or the full palette: no match among the app's.
    if (n === 38) return "";
    if (n === 48) return tone;
    if (n === 0 || n === 39) tone = "";
    else if ((n >= 30 && n <= 37) || (n >= 90 && n <= 97)) tone = TONES[n % 10] ?? "";
  }
  return tone;
}

/** A line without its terminal codes, and the colour they gave it when all
 * of its text had the same one. */
export function readTerminalLine(line: string): { text: string; tone: string } {
  const escaped = line.includes(ESC);
  // Without the escape, "[30m" could be the text itself; a reset on the
  // same line says it is not.
  if (!escaped && !BARE_RESET.test(line)) return { text: line, tone: "" };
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
