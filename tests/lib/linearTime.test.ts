// The SonarQube S8786 round: each pattern that could backtrack quadratically on
// a long run was rewritten as one pass. Each rewrite is held to two things -
// the same answer as the pattern it replaced on ordinary input (the old
// pattern is kept here, as the reference), and a 100,000-character hostile
// input in well under a second.

import { expect, test } from "vitest";
import { inlineSpans, plain } from "../../docs-site/src/render/dom";
import { parseSetName } from "../../src/screens/AutoRun/plan";
import { fileNameFor } from "../../src/screens/AutoRun/RecordingsCard";
import { deskNumber } from "../../src/screens/AutoRun/AssistantScene";
import { lastCompound } from "../../src/screens/AutoRun/describeAction";
import { classifyNotes } from "../../src/screens/CrystalReports/notes";
import { dropTrailingSeparators } from "../../src/lib/grouping";
import { parseEasing } from "../../src/lib/cubicBezier";
import { cssLengthPx } from "../../src/lib/cssLength";
import { oneLine } from "../../src/lib/testerNotes";
import { casesDir, samePath } from "../../src/lib/workingDir";
import { qualityWarnings } from "../../src/lib/validate";
import { isSpace, trimEndWhile, trimSlashes, trimStartWhile } from "../../src/lib/trimRuns";
import { suggestFolder } from "../../src/screens/Playwright/folderSuggest";
import type { TestCase } from "../../src/bindings";

const BIG = 100_000;
/** Runs `work` and fails if it takes a second or more, thrown or not. */
function fast<T>(work: () => T): T {
  const t0 = performance.now();
  try {
    return work();
  } finally {
    // Also when `work` throws: a refusal must be fast too.
    expect(performance.now() - t0).toBeLessThan(1000);
  }
}

/** A small deterministic generator, so a failure names the same input again. */
function rng(seed: number) {
  let s = seed;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 2 ** 32;
  };
}
function strings(seed: number, alphabet: string[], count: number, maxLen: number): string[] {
  const r = rng(seed);
  return Array.from({ length: count }, () => {
    const n = Math.floor(r() * maxLen);
    let s = "";
    for (let i = 0; i < n; i++) s += alphabet[Math.floor(r() * alphabet.length)];
    return s;
  });
}

test("trimEndWhile and trimStartWhile trim a run, and a long one fast", () => {
  expect(trimEndWhile("abc...", (c) => c === ".")).toBe("abc");
  expect(trimEndWhile("abc", (c) => c === ".")).toBe("abc");
  expect(trimStartWhile("--a-", (c) => c === "-")).toBe("a-");
  expect(isSpace("\u00a0")).toBe(true);
  expect(fast(() => trimEndWhile("a" + ".".repeat(BIG) + "b", (c) => c === ".")).length).toBe(BIG + 2);
  expect(fast(() => trimEndWhile(".".repeat(BIG), (c) => c === ".")).length).toBe(0);
});

test("trimSlashes drops trailing slashes and spaces, in any mix", () => {
  expect(trimSlashes("  a/b/ / ")).toBe("a/b");
  expect(trimSlashes("a b")).toBe("a b");
  expect(fast(() => trimSlashes("a" + "/ ".repeat(BIG / 2) + "b")).length).toBe(BIG + 2);
});

test("a recording's file name drops the dots and spaces a name cannot end on", () => {
  expect(fileNameFor("My run. ..")).toBe("My run.mp4");
  expect(fileNameFor("...")).toBe("recording.mp4");
  expect(fileNameFor("con")).toBe("recording.mp4");
  expect(fast(() => fileNameFor("a" + ". ".repeat(BIG / 2) + "b"))).toMatch(/^a\. \. /);
});

test("a vague expected result is still caught with its full stop, and a long run of full stops is fast", () => {
  const tc = (expected: string): TestCase => ({
    title: "Total shown",
    steps: [{ action: "Open the page", expected }],
    tags: "",
    automation_status: "Planned",
    module_value: "",
    preconditions: "",
    update_id: null,
  });
  expect(qualityWarnings(tc("Works.")).join()).toMatch(/says nothing to check/);
  expect(qualityWarnings(tc("The total reads 5"))).toEqual([]);
  expect(fast(() => qualityWarnings(tc(".".repeat(BIG) + "x")))).toEqual([]);
});

test("the assistant's number is the digits at the end of its label", () => {
  expect(deskNumber("Assistant 2")).toBe("2");
  expect(deskNumber("Assistant 12")).toBe("12");
  expect(deskNumber("Assistant")).toBeNull();
  expect(deskNumber("7 helpers")).toBeNull();
  expect(fast(() => deskNumber("1".repeat(BIG) + "x"))).toBeNull();
});

test("an unknown-name note names a field only when it is {Table.field}", () => {
  const notes = classifyNotes([
    "formula error: unknown name: {Command.emp_display_number}",
    "formula error: unknown name: {Year}",
    "formula error: unknown name: {A.b",
    "formula error: unknown name: {A{.b}",
    "formula error: unknown name: {Command.emp_display_number}",
    "other",
  ]);
  expect(notes.fields.map((f) => f.raw)).toEqual(["{Command.emp_display_number}"]);
  expect(notes.other).toEqual([
    "formula error: unknown name: {Year}",
    "formula error: unknown name: {A.b",
    "formula error: unknown name: {A{.b}",
    "other",
  ]);
  const hostile = "formula error: unknown name: " + "{".repeat(BIG);
  expect(fast(() => classifyNotes([hostile])).other).toEqual([hostile]);
});

test("a name loses the separators it ends on, with the space before each", () => {
  expect(dropTrailingSeparators("Report -")).toBe("Report");
  expect(dropTrailingSeparators("Report - :")).toBe("Report");
  expect(dropTrailingSeparators("Report >>")).toBe("Report");
  expect(dropTrailingSeparators("Report >>>")).toBe("Report >>>");
  expect(dropTrailingSeparators("Report - ")).toBe("Report - ");
  expect(dropTrailingSeparators("-")).toBe("-");
  expect(dropTrailingSeparators("a-b")).toBe("a-b");
  expect(fast(() => dropTrailingSeparators("a" + " -".repeat(BIG / 2) + "b")).length).toBe(BIG + 2);
  expect(fast(() => dropTrailingSeparators("a" + " -".repeat(BIG / 2)))).toBe("a");
});

test("dropTrailingSeparators agrees with the pattern it replaced", () => {
  const old = /(\s+(?:-|–|—|:|\||>|>>|\/))+$/;
  for (const s of strings(11, ["a", " ", "-", ":", ">", "|", "/", "–", "\t"], 3000, 12)) {
    expect(dropTrailingSeparators(s), JSON.stringify(s)).toBe(s.replace(old, ""));
  }
});

test("cubic-bezier easings are read as before", () => {
  expect(parseEasing("cubic-bezier(0.2, 0, 0, 1)")(0)).toBe(0);
  expect(parseEasing("  cubic-bezier( .2 ,0,0,1 )  ")(1)).toBeCloseTo(1, 5);
  expect(parseEasing("linear")(0.5)).toBe(0.5);
  for (const bad of ["cubic-bezier(1,2,3)", "cubic-bezier(1,2,3,4))", "cubic-bezier(,2,3,4)", "cubic-bezier(1,2,3,)", "ease"]) {
    expect(() => parseEasing(bad), bad).toThrow(/not a cubic-bezier/);
  }
  expect(() => fast(() => parseEasing("cubic-bezier(" + ",".repeat(BIG)))).toThrow(/not a cubic-bezier/);
  expect(() => fast(() => parseEasing("cubic-bezier(" + "1".repeat(BIG)))).toThrow(/not a cubic-bezier/);
});

test("parseEasing accepts and refuses what the pattern did", () => {
  const old = /^\s*cubic-bezier\(\s*([^,]+),\s*([^,]+),\s*([^,]+),\s*([^)]+)\)\s*$/;
  for (const s of strings(5, ["cubic-bezier(", "1", ".5", ",", ")", " ", "a"], 4000, 8).map((t) => "cubic-bezier(" + t)) {
    const expected = old.test(s);
    let accepted = true;
    try {
      parseEasing(s);
    } catch {
      accepted = false;
    }
    expect(accepted, JSON.stringify(s)).toBe(expected);
  }
});

test("a CSS length is read as before, and a long digit run is fast", () => {
  const read = (v: string) => {
    document.documentElement.style.setProperty("--len", v);
    return cssLengthPx("--len", -1);
  };
  expect(read("12px")).toBe(12);
  expect(read("-0.5px")).toBe(-0.5);
  expect(read(".5px")).toBe(0.5);
  expect(read("5.px")).toBe(-1);
  expect(read("5")).toBe(-1);
  expect(fast(() => read("1".repeat(BIG) + "x"))).toBe(-1);
});

test("one-line text turns each line break into a slash and keeps other space", () => {
  expect(oneLine("a\nb")).toBe("a / b");
  expect(oneLine("a  \r\n\n  b c")).toBe("a / b c");
  expect(oneLine("  a b  ")).toBe("a b");
  expect(oneLine("a \t b")).toBe("a \t b");
  expect(fast(() => oneLine("a" + " ".repeat(BIG) + "b")).length).toBe(BIG + 2);
  expect(fast(() => oneLine("a" + " ".repeat(BIG) + "\n"))).toBe("a /");
});

test("oneLine agrees with the pattern it replaced", () => {
  const old = (v: string) => v.replace(/\s*\n+\s*/g, " / ").trim();
  for (const s of strings(21, ["a", " ", "\n", "\r", "\t", "\u2028"], 3000, 14)) {
    expect(oneLine(s), JSON.stringify(s)).toBe(old(s));
  }
});

test("the last compound of a selector, and a long hostile one fast", () => {
  expect(lastCompound("div.a > button[aria-label='x y']")).toBe("button[aria-label='x y']");
  expect(lastCompound("ul li a")).toBe("a");
  expect(lastCompound("input[placeholder='a b c']")).toBe("input[placeholder='a b c']");
  expect(lastCompound("a ~ b + c")).toBe("c");
  expect(fast(() => lastCompound("a" + " ".repeat(BIG) + "[b"))).toBe("[b");
  expect(fast(() => lastCompound("[" + "a ".repeat(BIG / 2)).length)).toBeGreaterThan(0);
});

test("lastCompound agrees with the pattern it replaced", () => {
  const old = (css: string) => {
    const parts = css.trim().split(/\s*[>+~]\s*|\s+(?![^[]*\])/);
    return parts[parts.length - 1] ?? css;
  };
  for (const s of strings(33, ["a", " ", ">", "+", "~", "[", "]", "=", "\t"], 5000, 14)) {
    expect(lastCompound(s), JSON.stringify(s)).toBe(old(s));
  }
});

test("a set's name splits into chips and leftover words, and a long run of space is fast", () => {
  expect(parseSetName("000015 stage intermediate_competency of cycle 11892")).toEqual({
    chips: ["Employee 000015", "Cycle 11892", "Stage intermediate_competency"],
    rest: "",
  });
  expect(parseSetName("review stage then cycle 7 notes")).toEqual({
    chips: ["Cycle 7", "Stage then"],
    rest: "review notes",
  });
  expect(parseSetName("plain name")).toBeNull();
  expect(fast(() => parseSetName(" ".repeat(BIG) + "x"))).toBeNull();
  expect(fast(() => parseSetName("a".repeat(BIG)))).toBeNull();
  expect(fast(() => parseSetName(" of".repeat(BIG / 3) + " cycle 4"))?.chips).toEqual(["Cycle 4"]);
});

test("parseSetName agrees with the patterns it replaced", () => {
  const NOT_A_STAGE = new Set(["of", "the", "a", "an", "in", "to", "for"]);
  void NOT_A_STAGE;
  // The reference: the cycle and word-before-stage patterns as they were.
  const oldCycle = (t: string) => /(\s+of)?(?:^|\s+)cycle\s+(\d+)\b/i.exec(t);
  const oldBefore = (t: string) => /([\w-]+)\s+stage\b/i.exec(t);
  const alphabet = ["cycle", "stage", "of", " ", "  ", "1", "23", "x", "-", "\t", "Of", "CYCLE"];
  for (const s of strings(77, alphabet, 6000, 9)) {
    const parsed = parseSetName(s);
    const c = oldCycle(s);
    if (parsed) {
      // The leftover words lose a leading or trailing "of" run, as before.
      expect(parsed.rest, JSON.stringify(s)).not.toMatch(/^(of )+|( of)+$/i);
    }
    // A cycle chip appears exactly when the old pattern found one, with its number.
    const cycleChip = parsed?.chips.find((x) => x.startsWith("Cycle "));
    expect(cycleChip ?? null, JSON.stringify(s)).toBe(c ? "Cycle " + c[2] : null);
    // And the word before "stage" is the old pattern's, when no "stage <word>" claims the chip.
    if (parsed && !/\bstage\s+[\w-]+/i.test(s)) {
      const b = oldBefore(s);
      const stageChip = parsed.chips.find((x) => x.startsWith("Stage ")) ?? null;
      expect(stageChip, JSON.stringify(s)).toBe(b ? "Stage " + b[1] : null);
    }
  }
});

test("inline markup is found as before, and unclosed markers are one pass", () => {
  expect(plain("Press [[Ctrl+K]] to **Save** it")).toBe("Press Ctrl+K to Save it");
  expect(inlineSpans("a [[k]] b **c**").map((s) => [s.start, s.end, s.key ?? s.bold])).toEqual([
    [2, 7, "k"],
    [10, 15, "c"],
  ]);
  expect(plain("[[]]")).toBe("[[]]");
  expect(plain("[[a\nb]]")).toBe("[[a\nb]]");
  expect(fast(() => inlineSpans("[[".repeat(BIG / 2))).length).toBe(0);
  expect(fast(() => inlineSpans("**".repeat(BIG / 2))).length).toBeGreaterThan(0);
  expect(fast(() => plain("[[a\n".repeat(BIG / 4) + "]]")).length).toBeGreaterThan(0);
});

test("plain agrees with the pattern it replaced", () => {
  const INLINE = /\[\[(.+?)\]\]|\*\*(.+?)\*\*/g;
  const old = (t: string) => t.replace(INLINE, (_m, k: string | undefined, b: string | undefined) => k ?? b ?? "");
  for (const s of strings(99, ["[[", "]]", "**", "*", "[", "]", "a", " ", "\n"], 6000, 12)) {
    expect(plain(s), JSON.stringify(s)).toBe(old(s));
  }
});

test("two spellings of one folder, and the cases folder, ignore trailing slashes", () => {
  expect(samePath("C:/repo/", "c:\\REPO")).toBe(true);
  expect(casesDir("C:\\repo\\\\")).toBe("C:\\repo\\.test-cases");
  expect(casesDir("C:/repo/")).toBe("C:/repo\\.test-cases");
  expect(fast(() => casesDir("a" + "/".repeat(BIG)))).toBe("a\\.test-cases");
  expect(fast(() => samePath("a" + "\\".repeat(BIG), "a"))).toBe(true);
});

test("a folder suggestion ignores trailing slashes on the area, and a long run is fast", () => {
  const featurePaths = ["web/login", "web/payroll/"];
  expect(suggestFolder("Payroll run", "web/", featurePaths)).toBe("web/payroll");
  expect(suggestFolder("Payroll run", "web///", featurePaths)).toBe("web/payroll");
  expect(fast(() => suggestFolder("x", "web" + "/".repeat(BIG), featurePaths))).toBeNull();
});
