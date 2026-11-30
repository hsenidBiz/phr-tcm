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
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const here = dirname(fileURLToPath(import.meta.url));
const browser = resolve(here, "../../src-tauri/src/browser");
const rules = readFileSync(resolve(browser, "message_rules.js"), "utf8");
const body = readFileSync(resolve(browser, "step_observer.js"), "utf8");
const join = (drain: boolean, stop = false) =>
  `(() => {\nconst DRAIN = ${drain};\nconst STOP = ${stop};\n${rules}${body}\n})()`;

type Seen = { texts: string[]; messages: string[]; truncated: boolean };
const arm = (): boolean => new Function("return " + join(false))() as boolean;
const read = (): Seen => new Function("return " + join(true))() as Seen;
const stop = (): boolean => new Function("return " + join(false, true))() as boolean;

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

test("the label of a submit, button or reset input is page text, and a change to it is seen", () => {
  add(`<input type="submit" id="go" value="Save & Continue"><input type="button" value="Next"><input type="reset" value="Clear">`);
  expect(read().texts).toEqual(expect.arrayContaining(["Save & Continue", "Next", "Clear"]));
  const go = document.getElementById("go") as HTMLInputElement;
  go.value = "Saving & Continuing...";
  expect(read().texts).toContain("Saving & Continuing...");
  go.setAttribute("value", "Done");
  expect(read().texts).toContain("Done");
});

test("every other input's value stays unrecorded, however it changes", () => {
  add(`<input id="t" type="text" value="a"><input id="h" type="hidden" value="tok3n"><input id="c" type="checkbox" value="on">`);
  for (const id of ["t", "h", "c"]) document.getElementById(id)!.setAttribute("value", "changed-" + id);
  const got = JSON.stringify(read());
  expect(got).not.toContain("changed-");
  expect(got).not.toContain("tok3n");
});

test("an editable or password input's label-looking value is not recorded", () => {
  add(`<div contenteditable="true"><input type="submit" value="Secret label"></div><input type="password" value="x">`);
  expect(JSON.stringify(read())).not.toContain("Secret label");
});

test("a text change that is not itself a message does not make a form a message", () => {
  document.body.innerHTML = `<form class="needs-validation"><label>Name <input id="n"></label><span id="counter">0 of 50</span></form>`;
  arm();
  read();
  document.getElementById("counter")!.firstChild!.textContent = "12 of 50";
  const got = read();
  expect(got.texts).toContain("12 of 50");
  expect(got.messages).toEqual([]);
});

test("a message inside a form is still a message, and only its own words", () => {
  document.body.innerHTML = `<form class="needs-validation"><input id="n"><div class="invalid-feedback" id="f"></div></form>`;
  arm();
  read();
  add(`<span>Name is required</span>`, document.getElementById("f")!);
  expect(read().messages).toEqual(["Name is required"]);
});

test("an added form is not a message but a message in it is", () => {
  add(`<form class="validation-form"><label>Qty <input></label><p class="alert">Out of stock</p></form>`);
  expect(read().messages).toEqual(["Out of stock"]);
});

test("a change inside a hidden element, or a hidden child of a shown one, is not text the page shows", () => {
  add(`<div id="h" style="display:none"><p id="p">hidden before</p></div><div id="s"><span style="display:none">hidden child</span>shown</div>`);
  read();
  document.getElementById("p")!.firstChild!.textContent = "hidden after";
  const got = JSON.stringify(read());
  expect(got).not.toContain("hidden after");
  add(`<div><span style="display:none">tucked away</span>visible words</div>`);
  const added = JSON.stringify(read());
  expect(added).not.toContain("tucked away");
  expect(added).toContain("visible words");
});

test("the record is flushed to the binding when the document goes", () => {
  const flushed = vi.fn();
  (window as unknown as Record<string, unknown>).__tcmSeenFlush = flushed;
  add(`<div class="toast">Saving & Continuing...</div>`);
  window.dispatchEvent(new Event("pagehide"));
  expect(flushed).toHaveBeenCalledTimes(1);
  const payload = JSON.parse(flushed.mock.calls[0][0] as string) as Seen;
  expect(payload.texts).toContain("Saving & Continuing...");
  expect(payload.messages).toContain("Saving & Continuing...");
  // What was flushed is not read twice.
  expect(read().texts).toEqual([]);
  // A document with nothing to say does not call it.
  window.dispatchEvent(new Event("pagehide"));
  expect(flushed).toHaveBeenCalledTimes(1);
  delete (window as unknown as Record<string, unknown>).__tcmSeenFlush;
});

test("stopping disconnects the observers and leaves nothing on the window", () => {
  expect(stop()).toBe(true);
  add(`<p>After the step</p>`);
  expect(read().texts).toEqual([]);
  // A later step arms again.
  arm();
  add(`<p>Next step</p>`);
  expect(read().texts).toContain("Next step");
});

test("stopping forgets what the step still held and removes its pagehide flush", () => {
  const flushed = vi.fn();
  (window as unknown as Record<string, unknown>).__tcmSeenFlush = flushed;
  add(`<div class="toast">Step A's last toast</div>`);
  stop();
  // The next watched step arms the same document again, and the page unloads.
  arm();
  add(`<p>Step B text</p>`);
  window.dispatchEvent(new Event("pagehide"));
  expect(flushed).toHaveBeenCalledTimes(1);
  const payload = JSON.parse(flushed.mock.calls[0][0] as string) as Seen;
  expect(JSON.stringify(payload)).not.toContain("Step A");
  expect(payload.texts).toContain("Step B text");
  expect(JSON.stringify(read())).not.toContain("Step A");
  delete (window as unknown as Record<string, unknown>).__tcmSeenFlush;
});

test("the observer leaves no enumerable mark on the window", () => {
  expect(Object.keys(window)).not.toContain("__tcmSeen");
});

test("an ASP.NET-style validator with visibility hidden, re-added during the step, is not a message", () => {
  add(`<span class="field-validation-error" style="visibility:hidden">Required</span>`);
  const got = read();
  expect(got.messages).toEqual([]);
  expect(got.texts).not.toContain("Required");
});

test("opacity 0 stays recorded, so a toast that fades in is caught", () => {
  add(`<div class="toast" style="opacity:0">Saved successfully</div>`);
  expect(read().messages).toEqual(["Saved successfully"]);
});
