import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { expect, test } from "vitest";

const ROOT = join(__dirname, "..", "..", "..", "src", "screens", "SkillPreviews");

function walk(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? walk(p) : /\.(ts|tsx)$/.test(n) ? [p] : [];
  });
}
const files = walk(ROOT).map((p) => ({ rel: relative(ROOT, p).split(String.fromCharCode(92)).join("/"), text: readFileSync(p, "utf8") }));

// A non-type import from the IPC layer, or from the screen that holds the real ask store (its pure model.ts helpers are fine).
const IPC = /^import (?!type\b)[^;]*from ["'][^"']*(bindings|@tauri-apps\/|lib\/ipc|TestCaseGenerator(?![/]model["']))/m;
const MARKUP = /dangerouslySetInnerHTML|innerHTML|outerHTML|<iframe|srcDoc|\beval\(|new Function|<object|<embed/;

test("no assistant markup is loaded", () => {
  expect(files.filter((f) => MARKUP.test(f.text)).map((f) => f.rel)).toEqual([]);
});

test("blocks import no IPC", () => {
  const scoped = files.filter((f) => f.rel.startsWith("blocks/") || f.rel === "PageRenderer.tsx" || f.rel === "SectionFrame.tsx");
  expect(scoped.length).toBeGreaterThan(0);
  expect(scoped.filter((f) => IPC.test(f.text)).map((f) => f.rel)).toEqual([]);
});

test("the only IPC is the screen's own", () => {
  const withIpc = files.filter((f) => IPC.test(f.text)).map((f) => f.rel);
  expect(withIpc.every((r) => ["index.tsx", "queries.ts"].includes(r))).toBe(true);
  expect(withIpc).toContain("queries.ts");
});
