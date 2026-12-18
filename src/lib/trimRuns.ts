/**
 * Trims a run of characters off the end (or start) of a string in one pass.
 * `s.replace(/x+$/, "")` retries from every `x` of a long run before it gives
 * up, which is quadratic on a long input; these walk the string once.
 */
export function trimEndWhile(s: string, drop: (ch: string) => boolean): string {
  let end = s.length;
  while (end > 0 && drop(s[end - 1])) end--;
  return end === s.length ? s : s.slice(0, end);
}

export function trimStartWhile(s: string, drop: (ch: string) => boolean): string {
  let start = 0;
  while (start < s.length && drop(s[start])) start++;
  return start === 0 ? s : s.slice(start);
}

const WHITESPACE = /\s/;

/** Whether `ch` is whitespace, the same set `\s` and `trim()` use. */
export const isSpace = (ch: string): boolean => WHITESPACE.test(ch);

/** A folder path as typed, without surrounding space or trailing slashes and spaces. */
export function trimSlashes(path: string): string {
  return trimEndWhile(path.trim(), (c) => c === "/" || isSpace(c));
}
