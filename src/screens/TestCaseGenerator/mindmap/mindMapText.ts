// Small wordings of the native mind map.

/** The drawer's `uac_text`: `UAC 1.2`, `UAC 1.10` read `UAC 1.2 · 1.10`; labels with no shared first word join as written. */
export function uacText(labels: readonly string[]): string {
  const words = labels.map((u) => {
    const at = u.indexOf(" ");
    return at < 0 ? [u] : [u.slice(0, at), u.slice(at + 1)];
  });
  if (words.length > 1 && words.every((w) => w.length === 2 && w[0] === words[0][0])) {
    return `${words[0][0]} ${words.map((w) => w[1]).join(" · ")}`;
  }
  return labels.join(" · ");
}

export function casesLine(n: number): string {
  return n === 1 ? "1 test case" : `${n} test cases`;
}
