export type UacPart = { text: string; label: string | null };

const NUM = String.raw`\d+(?:\.\d+)*`;
const REF = new RegExp(String.raw`\bUAC\s?(${NUM})`, "iy");
const NEXT = new RegExp(String.raw`(?:\s*[,;/&]\s*|\s+and\s+)(${NUM})`, "iy");

/**
 * A table cell cut into plain text and UAC references, in order; the texts joined back give the cell.
 * "UAC 7.2, 7.3" is two references: a bare number straight after one takes its prefix.
 */
export function uacParts(cell: string): UacPart[] {
  const parts: UacPart[] = [];
  let plain = "";
  let at = 0;
  const flush = () => {
    if (plain) parts.push({ text: plain, label: null });
    plain = "";
  };
  while (at < cell.length) {
    REF.lastIndex = at;
    const first = REF.exec(cell);
    if (!first) {
      plain += cell[at++];
      continue;
    }
    flush();
    parts.push({ text: first[0], label: `UAC ${first[1]}` });
    at += first[0].length;
    for (;;) {
      NEXT.lastIndex = at;
      const more = NEXT.exec(cell);
      if (!more) break;
      const sep = more[0].slice(0, more[0].length - more[1].length);
      parts.push({ text: sep, label: null }, { text: more[1], label: `UAC ${more[1]}` });
      at += more[0].length;
    }
  }
  flush();
  return parts;
}
