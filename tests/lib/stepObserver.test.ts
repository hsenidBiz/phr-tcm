/**
 * The step observer (src-tauri/src/browser/step_observer.js): the script that
 * watches what a page shows during a step. Joined here as the Rust side joins
 * it (a DRAIN flag, the shared message rule, the observer), and run in jsdom.
 *
 * The test that matters most is the secrecy one: the observer records text
 * the page shows and never a field's value or anything in a password or
 * editable area.
 */
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, expect, test } from "vitest";

const here = dirname(fileURLToPath(import.meta.url));
const browser = resolve(here, "../../src-tauri/src/browser");
const rules = readFileSync(resolve(browser, "message_rules.js"), "utf8");
const body = readFileSync(resolve(browser, "step_observer.js"), "utf8");
const join = (drain: boolean) => `(() => {\nconst DRAIN = ${drain};\n${rules}${body}\n})()`;

type Seen = { texts: string[]; messages: string[]; truncated: boolean };
const arm = (): boolean => new Function("return " + join(false))() as boolean;
const read = (): Seen => new Function("return " + join(true))() as Seen;

const flush = () => Promise.resolve();

beforeEach(() => {
  document.body.innerHTML = "";
  arm();
  read();
});

afterEach(() => {
  document.body.innerHTML = "";
});

const add = (html: string, into: Element = document.body) => {
  const holder = document.createElement("div");
  holder.innerHTML = html;
  while (holder.firstChild) into.appendChild(holder.firstChild);
};

test("text the page adds is recorded, and gone again does not matter", async () => {
  add(`<div id="t">Saved successfully</div>`);
  await flush();
  document.getElementById("t")!.remove();
  const got = read();
  expect(got.texts).toContain("Saved successfully");
  expect(got.truncated).toBe(false);
});

test("a changed text node is recorded", async () => {
  add(`<p id="c">Loading</p>`);
  read();
  document.getElementById("c")!.firstChild!.textContent = "Loaded 3 rows";
  expect(read().texts).toContain("Loaded 3 rows");
});

test("white space is collapsed and a read drains what it returns", () => {
  add(`<p>  Employee \n   saved </p>`);
  expect(read().texts).toContain("Employee saved");
  expect(read().texts).toEqual([]);
});

test("the whole text of an added element is recorded as well as its parts", () => {
  add(`<p>Employee <b>Ann</b> saved</p>`);
  const got = read();
  expect(got.texts).toEqual(expect.arrayContaining(["Employee", "Ann", "saved", "Employee Ann saved"]));
});

test("a message the page matches is recorded as a message, by the page read's rule", () => {
  add(`<div class="toast toast-success">Saved successfully</div>`);
  add(`<div role="alert">At least one component must be enabled.</div>`);
  add(`<p>Plain paragraph</p>`);
  const got = read();
  expect(got.messages).toEqual(["Saved successfully", "At least one component must be enabled."]);
  expect(got.texts).toContain("Plain paragraph");
});

test("a toast added to a stack that was already there is a message", () => {
  document.body.innerHTML = `<div class="toast-stack" id="s"></div>`;
  arm();
  read();
  add(`<span>Second toast</span>`, document.getElementById("s")!);
  expect(read().messages).toEqual(["Second toast"]);
});

test("a button's text is page text but not a message's", () => {
  add(`<div class="alert">Failed <button>Dismiss</button></div>`);
  const got = read();
  expect(got.messages).toEqual(["Failed"]);
  expect(got.texts).toContain("Dismiss");
});

test("a field's value is never recorded", () => {
  add(`<input id="u" value="hunter2-in-the-attribute"><textarea id="n">secret notes in a textarea</textarea>`);
  add(`<select><option>Secret option text</option></select>`);
  const field = document.getElementById("u") as HTMLInputElement;
  field.value = "typed-secret";
  (document.getElementById("n") as HTMLTextAreaElement).value = "typed notes";
  const got = JSON.stringify(read());
  for (const secret of ["hunter2", "typed-secret", "secret notes", "typed notes", "Secret option"]) {
    expect(got).not.toContain(secret);
  }
});

test("nothing inside a password field or an editable area is recorded", () => {
  add(`<div contenteditable="true" id="e"><p>Dear diary, my pin is 4921</p></div>`);
  add(`<div contenteditable><span>Another private line</span></div>`);
  add(`<input type="password" value="p4ss"><div><input type="PASSWORD" value="p4ss2"></div>`);
  const editable = document.getElementById("e")!;
  editable.appendChild(document.createTextNode("typed later 7788"));
  editable.firstElementChild!.firstChild!.textContent = "edited 1122";
  const got = JSON.stringify(read());
  for (const secret of ["4921", "private line", "p4ss", "7788", "1122"]) expect(got).not.toContain(secret);
});

test("contenteditable=false is page text again", () => {
  add(`<div contenteditable="false">Read only banner</div>`);
  expect(read().texts).toContain("Read only banner");
});

test("scripts, styles and hidden elements are not text the page shows", () => {
  add(`<script>var x = "script text";</script><style>.a { color: red }</style><div hidden>Hidden text</div><div style="display:none">Gone text</div>`);
  const got = JSON.stringify(read());
  for (const noise of ["script text", "color: red", "Hidden text", "Gone text"]) expect(got).not.toContain(noise);
});

test("arming twice installs one observer", () => {
  arm();
  arm();
  add(`<p>Once</p>`);
  expect(read().texts.filter((t) => t === "Once")).toHaveLength(1);
  expect(arm()).toBe(true);
});

test("an iframe of the same origin is watched too, and the record is read from it", () => {
  add(`<iframe title="Rules"></iframe>`);
  arm();
  read();
  const frame = document.querySelector("iframe") as HTMLIFrameElement;
  const inner = frame.contentDocument!;
  const el = inner.createElement("div");
  el.className = "toast";
  el.textContent = "From the frame";
  inner.body.appendChild(el);
  const got = read();
  expect(got.texts).toContain("From the frame");
  expect(got.messages).toContain("From the frame");
});

test("the record is bounded and says when it was cut", () => {
  for (let i = 0; i < 600; i++) {
    const p = document.createElement("p");
    p.textContent = `row ${i}`;
    document.body.appendChild(p);
  }
  const got = read();
  expect(got.texts.length).toBeLessThanOrEqual(500);
  expect(got.truncated).toBe(true);
});

test("a long text is cut to 300 characters", () => {
  add(`<p>${"x".repeat(700)}</p>`);
  const got = read();
  expect(Math.max(...got.texts.map((t) => t.length))).toBe(300);
});

test("the observer leaves no enumerable mark on the window", () => {
  expect(Object.keys(window)).not.toContain("__tcmSeen");
});
