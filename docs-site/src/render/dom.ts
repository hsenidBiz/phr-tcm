// Tiny DOM helpers. Content text is only ever set as text - never parsed
// as HTML - so the inline markup below is the whole formatting language.

type AttrValue = string | number | boolean | null | undefined;
export type Child = Node | string | null | undefined | false;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Record<string, AttrValue> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === false || v === null || v === undefined) continue;
    if (k === "class") el.className = String(v);
    else el.setAttribute(k, v === true ? "" : String(v));
  }
  append(el, children);
  return el;
}

export function append(el: Node, children: Child[]) {
  for (const c of children) {
    if (c === null || c === undefined || c === false) continue;
    el.appendChild(typeof c === "string" ? document.createTextNode(c) : c);
  }
}

/** One piece of inline markup: where it starts and ends in the text, and
 * the key combo (`[[...]]`) or bold label (`**...**`) it holds. */
export type InlineSpan = { start: number; end: number; key?: string; bold?: string };

const LINE_BREAK = /[\n\r\u2028\u2029]/;

/** The `[[Ctrl+K]]` and `**Label**` pieces of `text`, left to right: a piece
 * opens at its marker, holds at least one character and no line break, and
 * closes at the first closing marker after that. Read with indexOf and two
 * remembered positions, so a long line of unclosed markers costs one pass
 * (a lazy pattern re-reads to the end of the line from every marker). */
export function inlineSpans(text: string): InlineSpan[] {
  const spans: InlineSpan[] = [];
  // The next closing marker of each kind, and the next line break, at or after
  // the position last asked about; -1 once there is none left.
  const next = { "]]": -2, "**": -2, br: -2 };
  const find = (what: "]]" | "**" | "br", from: number): number => {
    if (next[what] === -1) return -1;
    if (next[what] < from) {
      if (what === "br") {
        let i = from;
        while (i < text.length && !LINE_BREAK.test(text[i])) i++;
        next.br = i < text.length ? i : -1;
      } else {
        next[what] = text.indexOf(what, from);
      }
    }
    return next[what];
  };
  let i = 0;
  while (i < text.length) {
    const open = text.startsWith("[[", i) ? "[[" : text.startsWith("**", i) ? "**" : null;
    if (open) {
      const close = open === "[[" ? "]]" : "**";
      const end = find(close, i + 3);
      const br = find("br", i + 2);
      if (end >= 0 && (br < 0 || br >= end)) {
        const inner = text.slice(i + 2, end);
        spans.push(open === "[[" ? { start: i, end: end + 2, key: inner } : { start: i, end: end + 2, bold: inner });
        i = end + 2;
        continue;
      }
    }
    i++;
  }
  return spans;
}

/** Renders the content's inline markup: [[Ctrl+K]] as key caps, **Label** as a strong UI label. */
export function rich(text: string): DocumentFragment {
  const frag = document.createDocumentFragment();
  let last = 0;
  for (const span of inlineSpans(text)) {
    if (span.start > last) frag.appendChild(document.createTextNode(text.slice(last, span.start)));
    if (span.key !== undefined) frag.appendChild(keys(span.key));
    else frag.appendChild(h("strong", { class: "ui-label" }, span.bold ?? ""));
    last = span.end;
  }
  if (last < text.length) frag.appendChild(document.createTextNode(text.slice(last)));
  return frag;
}

/** "Ctrl+Shift+K" as a row of key caps. A trailing "+" is the plus key itself. */
export function keys(combo: string): HTMLElement {
  const parts = combo.endsWith("++")
    ? [...combo.slice(0, -2).split("+"), "+"]
    : combo.split("+");
  const wrap = h("span", { class: "keys" });
  parts
    .filter((p) => p.length > 0)
    .forEach((p, i) => {
      if (i > 0) wrap.appendChild(h("span", { class: "keys-plus", "aria-hidden": "true" }, "+"));
      wrap.appendChild(h("kbd", {}, p.trim()));
    });
  return wrap;
}

/** The same text with the inline markup removed - for search and labels. */
export function plain(text: string): string {
  let out = "";
  let last = 0;
  for (const span of inlineSpans(text)) {
    out += text.slice(last, span.start) + (span.key ?? span.bold ?? "");
    last = span.end;
  }
  return out + text.slice(last);
}

/** Constant, trusted SVG markup (never content) to a node. */
export function svg(markup: string): Node {
  const t = document.createElement("template");
  t.innerHTML = markup.trim();
  return t.content.firstChild as Node;
}

export function reducedMotion(): boolean {
  try {
    return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}
