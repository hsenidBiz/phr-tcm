// One script action as a plain sentence, for the Script window's readable
// view (and the demo's run lines).
//
// A sentence is a list of parts: words, and the CSS of an element that has
// nothing better to be called by. The CSS part is kept apart so the view
// can set it in a quieter monospace style and put the full selector in a
// tooltip; `sentenceText` flattens a sentence for anything that wants a
// string.
//
// No sentence names a host or a query string: an address reads as its path,
// and a request keeps only its `handler` name, as the run log does - the
// same for an address inside a text the script checks. No sentence shows a
// password: a fill into a password field, or of the account's password
// placeholder, reads "the account's password".
//
// The describer is total. The JSON box can hold anything that parses, so an
// action or a locator that is not the shape it should be reads as
// `UNREADABLE` rather than throwing - the Script window must never blank
// out over a script it cannot read.

import type { Action, LocatorStep, Target } from "../../bindings";
import { isSpace } from "../../lib/trimRuns";

/** Words, or a selector shown as it stands. Either can carry the full
 * selector as a `title`, for an element named from its CSS. */
export type Part = { kind: "words"; text: string; title?: string } | { kind: "css"; text: string; title: string };
export type Sentence = Part[];

const words = (text: string): Part => ({ kind: "words", text });

/** The placeholders a sign-in recipe's fill fills in for the account
 * (`autorun::recipe`): never typed as they stand, and the password never
 * shown. */
const PASSWORD_PLACEHOLDER = "{{password}}";
const USERNAME_PLACEHOLDER = "{{username}}";

/** The line for an action that is not the shape an action should be. */
export const UNREADABLE = "Could not read this action - press Edit script to see it";

/** Thrown by the field readers below; `describeAction` turns it into
 * `UNREADABLE`. */
class Unreadable extends Error {}

const str = (v: unknown): string => {
  if (typeof v !== "string") throw new Unreadable();
  return v;
};
const optStr = (v: unknown): string | undefined => (v == null ? undefined : str(v));
const num = (v: unknown): number => {
  if (typeof v !== "number" || !Number.isFinite(v)) throw new Unreadable();
  return v;
};
const optNum = (v: unknown): number | undefined => (v == null ? undefined : num(v));
const strList = (v: unknown): string[] => {
  if (!Array.isArray(v)) throw new Unreadable();
  return v.map(str);
};
const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** A sentence as one string, the CSS parts as their own text. */
export function sentenceText(s: Sentence): string {
  return s.map((p) => p.text).join("");
}

/** Seconds from milliseconds: whole when it is, else one decimal place. */
function seconds(ms: number): string {
  const s = ms / 1000;
  return Number.isInteger(s) ? String(s) : s.toFixed(1);
}

const upTo = (ms: unknown): string => {
  const n = optNum(ms);
  return n === undefined ? "" : ` (up to ${seconds(n)} s)`;
};

/** The host at the start of an address: after a scheme's `//`, after a bare
 * `//`, a `www.` name, or a dotted name (or localhost) followed by `/`. */
const HOST = /^(?:[a-z][a-z0-9+.-]*:)?\/\/[^/?#]*|^www\.[^/?#]*|^(?:localhost|(?:[a-z0-9-]+\.)+[a-z]{2,})(?::\d+)?(?=\/)/i;

/** Whether a piece of text is an address: it starts with a scheme, `//` or
 * `www.`, or with a host followed by `/`. */
export function looksLikeAddress(text: string): boolean {
  const t = text.trim();
  return /^(?:[a-z][a-z0-9+.-]*:\/\/|\/\/|www\.)/i.test(t) || HOST.test(t);
}

/** An address split into its path (no host, no fragment) and its
 * `handler` query value, if it has one. */
function splitAddress(address: string): { path: string; handler: string | null } {
  let rest = address.trim();
  const host = HOST.exec(rest);
  if (host) rest = rest.slice(host[0].length);
  const [beforeHash] = rest.split("#");
  const [path, query = ""] = beforeHash.split("?");
  return { path, handler: new URLSearchParams(query).get("handler") };
}

/** An address or a part of one as a path only: no host, no fragment, and
 * no query string - except, with `keepHandler`, a `handler` name, which is
 * what tells two Razor Pages requests to the same page apart. */
export function pathOnly(address: string, keepHandler = false): string {
  const { path, handler } = splitAddress(address);
  const shown = path || "/";
  return keepHandler && handler ? `${shown}?handler=${handler}` : shown;
}

/** A text the script checks, with every address in it cut to its path. */
export function withoutHosts(text: string): string {
  return text
    .split(/(\s+)/)
    .map((piece) => (looksLikeAddress(piece) ? pathOnly(piece) : piece))
    .join("");
}

/** What each role is called in a sentence. A role not here reads as itself. */
const ROLE_NOUN: Record<string, string> = {
  button: "button",
  link: "link",
  textbox: "field",
  searchbox: "search field",
  spinbutton: "field",
  combobox: "dropdown",
  listbox: "list",
  option: "option",
  checkbox: "checkbox",
  radio: "option",
  switch: "switch",
  tab: "tab",
  tabpanel: "tab panel",
  dialog: "dialog",
  alertdialog: "dialog",
  heading: "heading",
  menu: "menu",
  menuitem: "menu item",
  row: "row",
  cell: "cell",
  gridcell: "cell",
  columnheader: "column header",
  table: "table",
  grid: "table",
  img: "image",
  region: "section",
  article: "card",
  group: "group",
  iframe: "frame",
  navigation: "menu",
};

/** What a CSS selector's last element is, when its tag says so. */
const TAG_NOUN: Record<string, string> = {
  button: "button",
  a: "link",
  input: "field",
  textarea: "field",
  select: "dropdown",
  iframe: "frame",
  frame: "frame",
  table: "table",
  img: "image",
  dialog: "dialog",
  h1: "heading",
  h2: "heading",
  h3: "heading",
  h4: "heading",
};

const ORDINAL = ["first", "second", "third", "fourth", "fifth"];
const ordinal = (nth: number): string => ORDINAL[nth] ?? `number ${nth + 1}`;

/** The last compound of a selector: what it finally points at. */
export function lastCompound(css: string): string {
  const parts = splitCompounds(css.trim());
  return parts[parts.length - 1] ?? css;
}

/** A selector cut at each combinator (`>`, `+`, `~`, with the space around
 * it) and at each run of space that is not inside a `[...]`. One pass, with
 * "is the next bracket a closing one" worked out from the back first. */
function splitCompounds(css: string): string[] {
  // insideBracket[i]: from i on, a `]` comes before any `[`.
  const insideBracket: boolean[] = new Array(css.length + 1).fill(false);
  for (let i = css.length - 1; i >= 0; i--) {
    insideBracket[i] = css[i] === "]" ? true : css[i] === "[" ? false : insideBracket[i + 1];
  }
  const parts: string[] = [];
  let from = 0;
  let i = 0;
  while (i < css.length) {
    if (isSpace(css[i]) || ">+~".includes(css[i])) {
      let end = i;
      while (end < css.length && isSpace(css[end])) end++;
      const combinator = end < css.length && ">+~".includes(css[end]);
      if (combinator) {
        end++;
        while (end < css.length && isSpace(css[end])) end++;
        parts.push(css.slice(from, i));
        from = i = end;
        continue;
      }
      if (end > i && !insideBracket[end]) {
        parts.push(css.slice(from, i));
        from = i = end;
        continue;
      }
      i = end > i ? end : i + 1;
      continue;
    }
    i++;
  }
  parts.push(css.slice(from));
  return parts;
}

/** The name a CSS selector gives its element, when it gives one in words:
 * an aria-label, a placeholder or a title, on the element it ends at. */
function cssName(css: string): { noun: string; name: string } | null {
  const last = lastCompound(css);
  const attr = /\[(aria-label|placeholder|title)\s*[*^$~|]?=\s*["']([^"']+)["']\s*i?\]/i.exec(last);
  if (!attr) return null;
  const tag = /^[a-z][a-z0-9]*/i.exec(last)?.[0].toLowerCase();
  const noun =
    (tag && TAG_NOUN[tag]) ??
    (/^placeholder$/i.test(attr[1]) ? "field" : /\[role=["']?([a-z]+)/i.exec(last)?.[1] ?? "element");
  return { noun: ROLE_NOUN[noun] ?? noun, name: attr[2] };
}

/** One locator step in words; `Unreadable` when it is not a locator. */
function describeStep(raw: unknown): Sentence {
  if (!isRecord(raw)) throw new Unreadable();
  const step = raw as LocatorStep;
  const holding = optStr(step.has_text);
  const found = describeFound(step);
  return holding ? [...found, words(` holding "${holding}"`)] : found;
}

/** What a step finds by, before the text it must hold. */
function describeFound(step: LocatorStep): Sentence {
  const nth = optNum(step.nth);
  const pick = nth === undefined ? "" : `${ordinal(nth)} `;
  const role = optStr(step.role);
  const name = optStr(step.name);
  const text = optStr(step.text);
  const css = optStr(step.css);
  if (role) {
    const noun = ROLE_NOUN[role] ?? role;
    return [words(name ? `the ${pick}"${name}" ${noun}` : `the ${pick}${noun}`)];
  }
  if (text) return [words(`the ${pick}text "${text}"`)];
  if (css) return describeCss(css, pick);
  throw new Unreadable();
}

/** A CSS selector: by the name it gives, else as the selector itself. */
function describeCss(css: string, pick = ""): Sentence {
  const named = cssName(css);
  if (named) return [{ kind: "words", text: `the ${pick}"${named.name}" ${named.noun}`, title: css }];
  const tag = /^[a-z]+/i.exec(lastCompound(css))?.[0].toLowerCase();
  const noun = tag === "iframe" || tag === "frame" ? "frame" : "element";
  return [words(`the ${pick}${noun} `), { kind: "css", text: css, title: css }];
}

/** What an action points at, in words; `Unreadable` when it is not a
 * selector. A chain reads from the element out: "the "Save" button inside
 * the "Add rating" dialog inside the "Editor" frame". */
function targetWords(target: unknown): Sentence {
  if (typeof target === "string") {
    if (!target.trim()) throw new Unreadable();
    return describeCss(target);
  }
  if (Array.isArray(target)) {
    if (target.length === 0) throw new Unreadable();
    const out: Sentence = [];
    [...target].reverse().forEach((step, i) => {
      if (i > 0) out.push(words(" inside "));
      out.push(...describeStep(step));
    });
    return out;
  }
  return describeStep(target);
}

/** What an action points at, in words. Total: a selector that is not one
 * reads "an element it could not read". */
export function describeTarget(target: Target | null | undefined): Sentence {
  try {
    return targetWords(target);
  } catch {
    return [words("an element it could not read")];
  }
}

/** Whether a fill goes into a password field (the target already read). */
function isPasswordField(target: unknown): boolean {
  const steps: unknown[] = Array.isArray(target) ? target : [target];
  const last = steps[steps.length - 1];
  const said = typeof last === "string" ? last : isRecord(last) ? [last.name, last.css, last.text].join(" ") : "";
  return /password/i.test(said);
}

const quoted = (list: readonly string[]) => list.map((s) => `"${s}"`).join(", ");

/** What an `expect_position` relation reads as. */
const RELATIONS: Record<string, string | undefined> = {
  left_of: "left of",
  right_of: "right of",
  above: "above",
  below: "below",
  inside: "inside",
  in_top_left: "in the top-left of",
  in_top_right: "in the top-right of",
  in_bottom_left: "in the bottom-left of",
  in_bottom_right: "in the bottom-right of",
  centred_in: "centred in",
  centred_vertically_in: "centred vertically in",
  left_aligned_with: "left-aligned with",
  right_aligned_with: "right-aligned with",
  top_aligned_with: "top-aligned with",
};

/** A colour family as the outcome says it: lower case, `gray` as `grey`. */
const colourName = (v: string): string => {
  const s = v.trim().toLowerCase();
  return s === "gray" ? "grey" : s;
};

/** The details an `expect_download` reads in the file, as a clause each. */
function downloadDetails(a: Extract<Action, { kind: "expect_download" }>): string {
  const parts: string[] = [];
  const sheet = optStr(a.sheet);
  if (sheet) parts.push(`on the sheet "${sheet}"`);
  const sheetCount = optNum(a.sheet_count);
  if (sheetCount !== undefined) parts.push(`with ${sheetCount} ${sheetCount === 1 ? "sheet" : "sheets"}`);
  if (a.headers != null) {
    if (!isRecord(a.headers)) throw new Unreadable();
    if (a.headers.exact != null) parts.push(`with the headers ${quoted(strList(a.headers.exact))}`);
    else if (a.headers.contains != null) parts.push(`with headers that include ${quoted(strList(a.headers.contains))}`);
  }
  if (a.cells != null) {
    if (!Array.isArray(a.cells)) throw new Unreadable();
    for (const c of a.cells as unknown[]) {
      if (!isRecord(c)) throw new Unreadable();
      parts.push(`with cell ${str(c.ref)} ${c.match === "contains" ? "containing" : "reading"} "${str(c.text)}"`);
    }
  }
  if (a.contains_text != null) {
    const texts = strList(a.contains_text);
    if (texts.length) parts.push(`containing ${quoted(texts)}`);
  }
  if (a.pdf != null) parts.push(...pdfDetails(a.pdf));
  return parts.length ? `, ${parts.join(", ")}` : "";
}

/** How an `expect_sorted` reads its column: `, as numbers`, `, as dates`,
 * `, as dates (dd/MM/yyyy)`, `, as text`, or nothing when left out. */
function sortedAs(as: unknown): string {
  if (as == null) return "";
  if (isRecord(as)) return `, as dates (${str(as.date)})`;
  switch (str(as)) {
    case "number":
      return ", as numbers";
    case "date":
      return ", as dates";
    case "text":
      return ", as text";
    default:
      throw new Unreadable();
  }
}

/** One phrase or a list of them, as the `pdf` block takes them. */
const phrases = (v: unknown): string[] => (typeof v === "string" ? [v] : strList(v));

/** An `expect_download`'s `pdf` block, as a clause per check:
 * `with the text "Total"`, `3 pages`, `"Total" on the last page`. */
function pdfDetails(pdf: unknown): string[] {
  if (!isRecord(pdf)) throw new Unreadable();
  const parts: string[] = [];
  if (pdf.contains != null) parts.push(`with the text ${quoted(phrases(pdf.contains))}`);
  if (pdf.pages != null) {
    if (!isRecord(pdf.pages)) throw new Unreadable();
    const given = [
      ["", optNum(pdf.pages.equals)],
      ["at least ", optNum(pdf.pages.at_least)],
      ["at most ", optNum(pdf.pages.at_most)],
    ].filter(([, n]) => n !== undefined) as [string, number][];
    if (given.length !== 1) throw new Unreadable();
    const [how, n] = given[0];
    parts.push(`${how}${n} ${n === 1 ? "page" : "pages"}`);
  }
  if (pdf.on_page != null) {
    if (!Array.isArray(pdf.on_page)) throw new Unreadable();
    for (const o of pdf.on_page as unknown[]) {
      if (!isRecord(o)) throw new Unreadable();
      const page = num(o.page);
      parts.push(`${quoted(phrases(o.contains))} on ${page === -1 ? "the last page" : `page ${page}`}`);
    }
  }
  return parts;
}

/** An `expect_tab`'s address text: `, at an address containing "<path>"`,
 * with any host or query cut away, or nothing when none is set. */
function tabAddress(contains: unknown): string {
  const text = typeof contains === "string" ? contains.trim() : "";
  if (!text) return "";
  // A query alone (`id=7&token=abc`) can carry a token, and names no
  // place a person would recognise: the sentence leaves it out.
  if (text.includes("=") && !splitAddress(text).path.includes("/")) return "";
  const shown = looksLikeAddress(text) || text.includes("/") || text.includes("?") ? pathOnly(text) : text;
  return `, at an address containing "${shown}"`;
}

/** `check_url`'s part of an address: a path, a handler, or neither (a
 * query only), never a host or the rest of a query string. */
function urlPart(contains: string, timeout: unknown): Sentence {
  const { path, handler } = splitAddress(contains);
  const shown = handler ? `${path}?handler=${handler}` : path;
  return shown
    ? [words(`Check the address contains "${shown}"${upTo(timeout)}`)]
    : [words(`Check the address has the expected query${upTo(timeout)}`)];
}

/** A row's wanted cells: `Status "Active" and Name "Ann"`. */
function cellWords(cells: unknown): string {
  if (!isRecord(cells)) throw new Unreadable();
  const said = Object.entries(cells).map(([column, text]) => `${column.trim()} "${str(text)}"`);
  if (said.length === 0) throw new Unreadable();
  return said.length === 1 ? said[0] : `${said.slice(0, -1).join(", ")} and ${said[said.length - 1]}`;
}

/** One action as a sentence. A `when_visible` is its heading only ("If ...
 * appears within 2 s:"); the actions under it are the caller's to list.
 * Total: anything that is not an action this app knows, in the shape it
 * should be, reads as `UNREADABLE`. */
export function describeAction(a: Action): Sentence {
  try {
    if (!isRecord(a) || typeof a.kind !== "string") throw new Unreadable();
    return describeKnown(a);
  } catch {
    return [words(UNREADABLE)];
  }
}

/** `describeAction` for a value already known to be an object with a kind.
 * Throws `Unreadable` for a field that is missing or the wrong type. */
function describeKnown(a: Action): Sentence {
  const describeTarget = targetWords;
  switch (a.kind) {
    case "navigate":
      return [words(`Go to ${pathOnly(str(a.url))}`)];
    case "click":
      return [words("Click "), ...describeTarget(a.selector)];
    case "hover":
      return [words("Hover over "), ...describeTarget(a.selector)];
    case "scroll": {
      if (a.selector != null) return [words("Scroll "), ...describeTarget(a.selector), words(" into view")];
      const to = str(a.to);
      if (to !== "top" && to !== "bottom") throw new Unreadable();
      if (a.within != null) return [words(`Scroll to the ${to} of `), ...describeTarget(a.within)];
      return [words(`Scroll to the ${to} of the page`)];
    }
    case "fill": {
      const into = describeTarget(a.selector);
      str(a.value);
      if (a.value === PASSWORD_PLACEHOLDER || isPasswordField(a.selector))
        return [words("Type the account's password into "), ...into];
      if (a.value === USERNAME_PLACEHOLDER) return [words("Type the account's username into "), ...into];
      if (a.value === "") return [words("Clear "), ...into];
      return [words(`Type "${a.value}" into `), ...into];
    }
    case "select_option": {
      const label = optStr(a.label);
      const value = optStr(a.value);
      // One of the two, never both or neither.
      if ((label === undefined) === (value === undefined)) throw new Unreadable();
      const chosen = label !== undefined ? `"${label}"` : `the option with the value "${value}"`;
      return [words(`Choose ${chosen} in `), ...describeTarget(a.selector)];
    }
    case "wait_for":
      return [words("Wait for "), ...describeTarget(a.selector), words(` to appear${upTo(a.timeout_ms)}`)];
    case "check_text":
      return [words(`Check the page shows "${withoutHosts(str(a.value))}"`)];
    case "check_url": {
      const equals = optStr(a.equals);
      const sameAs = optStr(a.same_as);
      // The path only, and the name: never a host or a query string.
      if (equals !== undefined) return [words(`Check the address is "${pathOnly(equals)}"${upTo(a.timeout_ms)}`)];
      if (sameAs !== undefined) {
        return [words(`Check the address is still the one noted as "${sameAs}"${upTo(a.timeout_ms)}`)];
      }
      return urlPart(str(a.contains), a.timeout_ms);
    }
    case "remember_url":
      return [words(`Note the address as "${str(a.as)}"`)];
    case "remember_text":
      return [words("Note the text of "), ...describeTarget(a.selector), words(` as "${str(a.as)}"`)];
    case "expect_visible":
      return [words("Check "), ...describeTarget(a.selector), words(` is showing${upTo(a.timeout_ms)}`)];
    case "expect_hidden":
      return [words("Check "), ...describeTarget(a.selector), words(` is not showing${upTo(a.timeout_ms)}`)];
    case "expect_text": {
      const equals = optStr(a.equals);
      const matches = optStr(a.matches);
      const sameAs = optStr(a.same_as);
      if ([equals, matches, sameAs].filter((v) => v !== undefined).length !== 1) throw new Unreadable();
      const said =
        sameAs !== undefined
          ? ` is still what was noted as "${sameAs}"`
          : matches !== undefined
            ? ` matches /${withoutHosts(matches)}/`
            : ` reads "${withoutHosts(equals as string)}"`;
      return [words("Check "), ...describeTarget(a.selector), words(`${said}${upTo(a.timeout_ms)}`)];
    }
    case "expect_text_moved": {
      const sameAs = optStr(a.same_as);
      const by = optNum(a.by);
      if (sameAs === undefined || by === undefined || by === 0) throw new Unreadable();
      const said = ` shows the number noted as "${sameAs}" ${by < 0 ? "minus" : "plus"} ${Math.abs(by)}`;
      return [words("Check "), ...describeTarget(a.selector), words(`${said}${upTo(a.timeout_ms)}`)];
    }
    case "expect_contains_text":
      return [words("Check "), ...describeTarget(a.selector), words(` contains "${str(a.value)}"${upTo(a.timeout_ms)}`)];
    case "expect_count": {
      const given = [
        ["equals", optNum(a.equals)],
        ["at_least", optNum(a.at_least)],
        ["at_most", optNum(a.at_most)],
      ].filter(([, n]) => n !== undefined) as [string, number][];
      if (given.length !== 1) throw new Unreadable();
      const [how, n] = given[0];
      const said =
        how === "equals"
          ? n === 0
            ? " is nowhere on the page"
            : n === 1
              ? " shows once"
              : ` shows ${n} times`
          : how === "at_least"
            ? ` shows at least ${n} ${n === 1 ? "time" : "times"}`
            : n === 0
              ? " is nowhere on the page"
              : ` shows at most ${n} ${n === 1 ? "time" : "times"}`;
      return [words("Check "), ...describeTarget(a.selector), words(`${said}${upTo(a.timeout_ms)}`)];
    }
    case "expect_attribute":
      if (a.absent === true)
        return [words("Check "), ...describeTarget(a.selector), words(` has no ${str(a.name)}${upTo(a.timeout_ms)}`)];
      if (optStr(a.matches) !== undefined)
        return [
          words("Check "),
          ...describeTarget(a.selector),
          words(` has ${str(a.name)} matching /${withoutHosts(optStr(a.matches) as string)}/${upTo(a.timeout_ms)}`),
        ];
      return [
        words("Check "),
        ...describeTarget(a.selector),
        words(` has ${str(a.name)} set to "${withoutHosts(str(a.equals))}"${upTo(a.timeout_ms)}`),
      ];
    case "expect_style": {
      const property = str(a.property).trim();
      const given = [
        ["has", optStr(a.equals), ""],
        ["has", optStr(a.contains), " containing"],
        ["does not have", optStr(a.not_equals), ""],
        ["has", optStr(a.colour), " colour"],
      ].filter(([, v]) => v !== undefined) as [string, string, string][];
      if (given.length !== 1 || property === "") throw new Unreadable();
      const [has, value, how] = given[0];
      if (how === " colour") {
        return [
          words("Check "),
          ...describeTarget(a.selector),
          words(` has ${property} that is ${colourName(value)}${upTo(a.timeout_ms)}`),
        ];
      }
      return [
        words("Check "),
        ...describeTarget(a.selector),
        words(` ${has} ${property}${how} "${withoutHosts(value)}"${upTo(a.timeout_ms)}`),
      ];
    }
    case "expect_enabled":
      return [words("Check "), ...describeTarget(a.selector), words(` can be used${upTo(a.timeout_ms)}`)];
    case "expect_disabled":
      return [words("Check "), ...describeTarget(a.selector), words(` is disabled${upTo(a.timeout_ms)}`)];
    case "expect_checked":
      return [
        words("Check "),
        ...describeTarget(a.selector),
        words(` is ${a.checked === false ? "not ticked" : "ticked"}${upTo(a.timeout_ms)}`),
      ];
    case "expect_no_change": {
      const within = optNum(a.within_ms);
      const watched = within === undefined ? "" : ` (watched for ${seconds(within)} s)`;
      return [
        words("Click "),
        ...describeTarget(a.selector),
        words(" anyway and check nothing happens"),
        ...(a.region == null ? [] : [words(" to "), ...describeTarget(a.region)]),
        words(watched),
      ];
    }
    case "sign_in":
      return [words(`Sign in as ${str(a.account)}`)];
    case "upload":
      return [words(`Upload the test file "${str(a.file)}" through `), ...describeTarget(a.selector)];
    case "expect_response": {
      const method = optStr(a.method);
      const json = a.json != null ? " with the expected data" : "";
      const notBefore = optNum(a.not_before_ms);
      const within = optNum(a.started_within_ms);
      const timing =
        (notBefore != null ? `, starting at least ${notBefore} ms after the action before it` : "") +
        (within != null ? `, starting within ${within} ms of the action before it` : "") +
        (a.same_document === true ? ", with no page reload" : "");
      return [
        words(
          `Check the ${method ? `${method.toUpperCase()} ` : ""}request to ${pathOnly(str(a.url_contains), true)} answers ${optNum(a.status) ?? 200}${json}${timing}`,
        ),
      ];
    }
    case "api_request": {
      if (a.query != null && !isRecord(a.query)) throw new Unreadable();
      if (a.expect != null && !isRecord(a.expect)) throw new Unreadable();
      const handlerName = optStr(a.query?.handler);
      const handler = handlerName ? `?handler=${handlerName}` : "";
      const json = a.expect?.json != null ? " with the expected data" : "";
      return [
        words(`Ask the site for ${pathOnly(str(a.path))}${handler} and check it answers ${optNum(a.expect?.status) ?? 200}${json}`),
      ];
    }
    case "when_visible":
      return [words("If "), ...describeTarget(a.selector), words(` appears within ${seconds(optNum(a.within_ms) ?? 2000)} s:`)];
    case "when_hidden":
      return [words("If "), ...describeTarget(a.selector), words(` is not on the page after ${seconds(optNum(a.within_ms) ?? 2000)} s:`)];
    case "repeat_while_visible": {
      const except = Array.isArray(a.except) ? a.except.map(str) : [];
      const keep = except.length > 0 ? `, except rows reading ${except.map((e) => `"${e}"`).join(", ")}` : "";
      return [
        words("While "),
        ...describeTarget(a.selector),
        words(` shows${keep}, at most ${num(a.max)} times:`),
      ];
    }
    case "use_component":
      return [words(`Run the component "${str(a.component)}"`)];
    case "reload":
      return [words("Reload the page")];
    case "expire_session":
      return [words("End the session")];
    case "return_to_area": {
      const area = optStr(a.area)?.trim();
      return [words(area ? `Go to the "${area}" area` : "Return to the case's area")];
    }
    case "press_key": {
      const times = optNum(a.times);
      return [words(`Press ${str(a.key).trim()}${times !== undefined && times > 1 ? ` ${times} times` : ""}`)];
    }
    case "expect_dialog": {
      const text = optStr(a.text);
      const contains = optStr(a.contains);
      const said = text !== undefined ? ` saying "${text}"` : contains !== undefined ? ` containing "${contains}"` : "";
      const answer = str(a.answer);
      const promptText = optStr(a.prompt_text);
      let then: string;
      if (answer === "dismiss") then = " and press Cancel";
      else if (answer !== "accept") throw new Unreadable();
      else then = promptText !== undefined ? `, type "${promptText}" and press OK` : " and press OK";
      return [words(`Expect a dialog${said}${then}${upTo(a.within_ms)}`)];
    }
    case "expect_row":
    case "expect_no_row": {
      const which = a.kind === "expect_row" ? "a row" : "no row";
      return [words("Check "), ...describeTarget(a.table), words(` has ${which} with ${cellWords(a.cells)}${upTo(a.timeout_ms)}`)];
    }
    case "expect_sorted": {
      const order = str(a.order);
      if (order !== "ascending" && order !== "descending") throw new Unreadable();
      return [
        words("Check "),
        ...describeTarget(a.table),
        words(` is sorted by ${str(a.column).trim()}, ${order}${sortedAs(a.as)}${upTo(a.timeout_ms)}`),
      ];
    }
    case "expect_row_count": {
      const given = [
        ["", optNum(a.equals)],
        ["at least ", optNum(a.at_least)],
        ["at most ", optNum(a.at_most)],
      ].filter(([, n]) => n !== undefined) as [string, number][];
      if (given.length !== 1) throw new Unreadable();
      const [how, n] = given[0];
      return [words("Check "), ...describeTarget(a.table), words(` has ${how}${n} ${n === 1 ? "row" : "rows"}${upTo(a.timeout_ms)}`)];
    }
    case "expect_each": {
      const visible = a.visible === true;
      const notEmpty = a.not_empty === true;
      const equals = optStr(a.equals);
      const contains = optStr(a.contains);
      const matches = optStr(a.matches);
      const given = [visible, equals !== undefined, contains !== undefined, matches !== undefined, notEmpty].filter(Boolean);
      if (given.length !== 1) throw new Unreadable();
      const name = optStr(a.attribute)?.trim();
      const withName = name !== undefined && name !== "";
      let verb: string;
      if (visible) verb = "is showing";
      else if (equals !== undefined)
        verb = withName ? `has ${name} set to "${withoutHosts(equals)}"` : `reads "${withoutHosts(equals)}"`;
      else if (contains !== undefined)
        verb = withName ? `has ${name} containing "${withoutHosts(contains)}"` : `contains "${withoutHosts(contains)}"`;
      else if (matches !== undefined)
        verb = withName ? `has ${name} matching /${withoutHosts(matches)}/` : `matches /${withoutHosts(matches)}/`;
      else verb = withName ? `has a ${name}` : "is not empty";
      const min = optNum(a.min);
      const atLeast = min !== undefined && min > 1 ? ` (at least ${min})` : "";
      const tail = `${verb}${atLeast}${upTo(a.timeout_ms)}`;
      if (a.child == null) return [words("Check each match of "), ...describeTarget(a.selector), words(`: it ${tail}`)];
      return [
        words("Check each match of "),
        ...describeTarget(a.selector),
        words(": "),
        ...describeTarget(a.child),
        words(` in it ${tail}`),
      ];
    }
    case "expect_order": {
      const texts = strList(a.texts);
      if (texts.length < 2) throw new Unreadable();
      return [
        words("Check "),
        ...describeTarget(a.selector),
        words(` lists ${quoted(texts.map(withoutHosts))} in that order${upTo(a.timeout_ms)}`),
      ];
    }
    case "expect_position": {
      const where = RELATIONS[str(a.relation)];
      if (where === undefined) throw new Unreadable();
      return [
        words("Check "),
        ...describeTarget(a.selector),
        words(` is ${where} `),
        ...describeTarget(a.relative_to),
        words(upTo(a.timeout_ms)),
      ];
    }
    case "page_until": {
      // `until` is ONE target (a list of locators is a chain); `until_all` is
      // a list of targets. Exactly one is given.
      const one = a.until !== undefined && a.until !== null;
      const all = a.until_all !== undefined && a.until_all !== null;
      if (one === all) throw new Unreadable();
      const wanted = one ? [a.until] : Array.isArray(a.until_all) ? (a.until_all as unknown[]) : [];
      if (wanted.length === 0) throw new Unreadable();
      const out: Sentence = [words("Click "), ...describeTarget(a.next), words(" page by page until ")];
      wanted.forEach((u, i) => {
        if (i > 0) out.push(words(" and "));
        out.push(...describeTarget(u as Target));
      });
      out.push(words(` show, at most ${num(a.max_pages)} pages`));
      return out;
    }
    case "drag": {
      const position = optStr(a.position) ?? "onto";
      if (!["before", "after", "onto"].includes(position)) throw new Unreadable();
      return [words("Drag "), ...describeTarget(a.from), words(` ${position} `), ...describeTarget(a.to)];
    }
    case "expect_focused":
      return [words("Check "), ...describeTarget(a.selector), words(` has the focus${upTo(a.timeout_ms)}`)];
    case "expect_download": {
      const named = str(a.name).includes("*") ? `named like "${a.name}"` : `named "${a.name}"`;
      return [words(`Check a file ${named} downloads${upTo(a.within_ms)}${downloadDetails(a)}`)];
    }
    case "expect_text_seen": {
      const how = a.contains === true ? "text containing" : "the text";
      const said = words(`Check the page showed ${how} "${str(a.value)}" during the step`);
      if (a.selector != null) return [said, words(" or shows it in "), ...describeTarget(a.selector), words(upTo(a.timeout_ms))];
      return [said, words(upTo(a.timeout_ms))];
    }
    case "expect_no_message": {
      // A quiet period after the step's last action, not a timeout.
      const more = optNum(a.within_ms);
      return [words(`Check the page showed no message during the step${more === undefined ? "" : ` and for ${seconds(more)} s more`}`)];
    }
    case "expect_tab":
      return [words(`Wait for a new tab and call it "${str(a.name)}"${tabAddress(a.url_contains)}`)];
    case "open_tab":
      return [words(`Open a new tab "${str(a.name)}" at ${pathOnly(str(a.url))}`)];
    case "switch_tab":
      return [words(`Switch to the "${str(a.name)}" tab`)];
    case "close_tab":
      return [words(`Close the "${str(a.name)}" tab`)];
    case "expect_tab_closed":
      return [words(`Check the "${str(a.name)}" tab closes`)];
    // What the check wants, never the SQL; the wording of `report::action_words`.
    case "expect_database":
      return [words(`Check the database: ${databaseWants(a)}`)];
    default: {
      // A new action kind fails the type check here until it is described;
      // one the app does not know (a typo in the JSON) is unreadable.
      const unknown: never = a;
      throw new Unreadable(String((unknown as { kind?: unknown }).kind));
    }
  }
}

const rowsWord = (n: number) => (n === 1 ? "1 row" : `${n} rows`);

/** What a database check wants, in the words of the run report
 * (`db_check::describe`). The editor shows saved script text, which already
 * holds the value, so a secret-looking column is not hidden here. */
function databaseWants(a: Extract<Action, { kind: "expect_database" }>): string {
  if (typeof a.exists === "boolean") return a.exists ? "a row" : "no row";
  if (typeof a.count === "number") return rowsWord(a.count);
  if (typeof a.at_least === "number") return `at least ${rowsWord(a.at_least)}`;
  if (typeof a.at_most === "number") return `at most ${rowsWord(a.at_most)}`;
  const name = optStr(a.column) ?? "";
  if (typeof a.equals === "string") return `${name} is '${a.equals}'`;
  if (typeof a.matches === "string") return `${name} matches '${a.matches}'`;
  return name || "a row";
}
