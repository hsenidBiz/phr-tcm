// The new repo's coverage, as the Coverage view shows it: the modules and
// their counts, the search and the "no test" filter, which modules open while
// searching, and what each case and test may truthfully be said to be. Pure.
//
// `here` of a case goes by its number, `here` of a test by that test alone:
// a case that runs here can still have tests that do not.

import type { CaseStatus, CaseTest, CoverageCase } from "../bindings";

/** The cases a module shows before "Show all". */
export const PAGE = 50;
/** The rows a search opens by itself; modules past that stay folded. */
export const SEARCH_ROWS = 200;

export type CoverageFilter = { query: string; noTestOnly: boolean };
export type Counts = { cases: number; automated: number; notAutomated: number; changed: number };
export type ModuleGroup = { key: string; name: string; counts: Counts; cases: CoverageCase[] };
export type Mark = { tone: "success" | "warning" | "info" | "muted"; label: string };

export const STATUS_LABEL: Record<CaseStatus, string> = {
  Automated: "Automated",
  NotAutomated: "Not automated",
  ChangedSince: "Case changed since",
};

export const SETTINGS_WHY = "Changes a setting or signs in by itself, so it cannot be run from here";
export const OUT_OF_DATE = "Record out of date";
export const NOT_HERE = "No test in this environment's list";
export const NOT_FOUND = "The test was not found in the repo.";
export const NAMED_GONE_OTHER_RUNS = "The record names a test that is no longer there. Another test of this case runs here.";
export const NAMED_GONE = "The record names a test that is no longer there.";
export const NAMED_NOT_HERE = "The record names a test that is not in this environment's list.";
export const NAMED_THOUGH_NOT_AUTOMATED = "The record says this case is not automated, but a test names it.";

export function countCases(cases: CoverageCase[]): Counts {
  const counts = { cases: cases.length, automated: 0, notAutomated: 0, changed: 0 };
  for (const c of cases) {
    if (c.status === "Automated") counts.automated += 1;
    else if (c.status === "NotAutomated") counts.notAutomated += 1;
    else counts.changed += 1;
  }
  return counts;
}

/** The record's cases by module, by name; each with all its cases. */
export function groupByModule(cases: CoverageCase[]): ModuleGroup[] {
  const at = new Map<string, CoverageCase[]>();
  for (const c of cases) {
    const key = c.module.join("/");
    const of = at.get(key);
    if (of) of.push(c);
    else at.set(key, [c]);
  }
  return [...at]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([key, of]) => ({ key, name: key ? key.split("/").join(" / ") : "No module", counts: countCases(of), cases: of }));
}

export const isFiltering = (f: CoverageFilter) => f.noTestOnly || f.query.trim() !== "";

/** Neither the record nor the list has a test for it. */
const noTest = (c: CoverageCase) => c.status === "NotAutomated" && c.tests.length === 0;

/** The cases whose number or title holds the search, and that pass the filter. */
export function filterCases(cases: CoverageCase[], f: CoverageFilter): CoverageCase[] {
  if (!isFiltering(f)) return cases;
  const text = f.query.trim().toLowerCase();
  const number = text.replace(/^#/, "");
  return cases.filter(
    (c) => (!f.noTestOnly || noTest(c)) && (text === "" || (number !== "" && String(c.id).includes(number)) || c.title.toLowerCase().includes(text)),
  );
}

/** The modules a search opens: in order, until `SEARCH_ROWS` rows are out. */
export function openedBySearch(modules: { key: string; cases: CoverageCase[] }[]): Set<string> {
  const open = new Set<string>();
  let rows = 0;
  for (const m of modules) {
    if (rows >= SEARCH_ROWS) break;
    open.add(m.key);
    rows += Math.min(m.cases.length, PAGE);
  }
  return open;
}

/** Where the case is, in the chosen environment; nothing without one. */
export function caseMarks(c: CoverageCase): Mark[] {
  if (c.here === null) return [];
  const marks: Mark[] = [];
  if (c.here === "Yes") marks.push({ tone: "success", label: c.tests.every((t) => t.here === "Yes") ? "Runs here" : "Some tests run here" });
  else if (c.here === "OtherRelease") marks.push({ tone: "info", label: "Other release" });
  else if (c.here === "SettingsTest") marks.push({ tone: "info", label: "Settings test" });
  else if (c.status === "NotAutomated") marks.push({ tone: "muted", label: NOT_HERE });
  if (c.out_of_date) marks.push({ tone: "warning", label: OUT_OF_DATE });
  return marks;
}

/** What to say under the case, when its marks are not enough. */
export function caseWhy(c: CoverageCase): string[] {
  const why: string[] = [];
  // Said on the test's own row when one is listed.
  if (c.here === "SettingsTest" && !c.tests.some((t) => t.here === "SettingsTest")) why.push(`${SETTINGS_WHY}.`);
  if (!c.out_of_date) return why;
  const gone = c.tests.some((t) => t.here === "Missing");
  if (c.here === "Yes" && gone) why.push(NAMED_GONE_OTHER_RUNS);
  else if (c.status === "NotAutomated") why.push(gone ? NAMED_NOT_HERE : NAMED_THOUGH_NOT_AUTOMATED);
  else if (c.here === "Missing") why.push(NOT_FOUND);
  else if (gone) why.push(NAMED_GONE);
  return why;
}

/** Where this one test is; nothing without an environment. */
export function testMark(c: CoverageCase, t: CaseTest): (Mark & { why?: string }) | null {
  switch (t.here) {
    case null:
      return null;
    case "Yes":
      return { tone: "success", label: "Runs here" };
    case "OtherRelease":
      return { tone: "info", label: "Other release" };
    case "SettingsTest":
      return { tone: "info", label: "Settings test", why: `${SETTINGS_WHY}.` };
    case "Missing":
      return c.status === "NotAutomated" ? { tone: "muted", label: "Not in this environment's list" } : { tone: "warning", label: OUT_OF_DATE, why: NOT_FOUND };
  }
}

/** Why the record has no test, unless the record is out of date about it. */
export const blockedReason = (c: CoverageCase) => (c.status === "NotAutomated" && !c.out_of_date ? c.blocked_reason : "");
