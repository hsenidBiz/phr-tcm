import { expect, test } from "vitest";
import type { CaseTest, CoverageCase, InEnvironment } from "../../src/bindings";
import * as pw from "../../src/lib/pwCoverage";

const testOf = (here: InEnvironment | null, title = "a test"): CaseTest => ({ file: "specs/sl/a.spec.ts", title, here });
const kase = (over: Partial<CoverageCase> = {}): CoverageCase => ({
  id: 1,
  title: "A case",
  module: ["sl", "admin"],
  status: "Automated",
  blocked_reason: "",
  tests: [],
  here: null,
  out_of_date: false,
  ...over,
});
const labels = (c: CoverageCase) => pw.caseMarks(c).map((m) => m.label);

test("modules are grouped by name and counted", () => {
  const groups = pw.groupByModule([
    kase({ id: 1, module: ["sl", "b"] }),
    kase({ id: 2, module: ["sl", "a"], status: "NotAutomated" }),
    kase({ id: 3, module: ["sl", "a"], status: "ChangedSince" }),
    kase({ id: 4, module: [] }),
  ]);
  expect(groups.map((g) => g.name)).toEqual(["No module", "sl / a", "sl / b"]);
  expect(groups[1].counts).toEqual({ cases: 2, automated: 0, notAutomated: 1, changed: 1 });
});

test("the search takes a number, with or without #, or part of a title", () => {
  const all = [kase({ id: 6101, title: "Adds a shift" }), kase({ id: 7202, title: "Removes a holiday" })];
  const found = (query: string) => pw.filterCases(all, { query, noTestOnly: false }).map((c) => c.id);
  expect(found("#61")).toEqual([6101]);
  expect(found("202")).toEqual([7202]);
  expect(found("HOLI")).toEqual([7202]);
  expect(found("  ")).toEqual([6101, 7202]);
  expect(found("#")).toEqual([]);
});

test("no test means recorded as not automated and no test named, wherever it is", () => {
  const all = [
    kase({ id: 1, status: "NotAutomated" }),
    kase({ id: 2, status: "NotAutomated", tests: [testOf("Yes")] }),
    kase({ id: 3, status: "Automated", here: "Missing" }),
  ];
  expect(pw.filterCases(all, { query: "", noTestOnly: true }).map((c) => c.id)).toEqual([1]);
});

test("a search opens modules only until enough rows are out", () => {
  const module = (key: string, n: number) => ({ key, cases: Array.from({ length: n }, (_, i) => kase({ id: i })) });
  const open = pw.openedBySearch([1, 2, 3, 4, 5, 6].map((i) => module(`m${i}`, 80)));
  expect([...open]).toEqual(["m1", "m2", "m3", "m4"]);
});

test("a case that runs here does not say that all of its tests do", () => {
  expect(labels(kase({ here: "Yes", tests: [testOf("Yes")] }))).toEqual(["Runs here"]);
  expect(labels(kase({ here: "Yes", tests: [testOf("Yes"), testOf("OtherRelease", "b")] }))).toEqual(["Some tests run here"]);
});

test("missing is out of date for a recorded test, and only not listed for a case with none", () => {
  const gone = kase({ here: "Missing", out_of_date: true, tests: [testOf("Missing")] });
  expect(labels(gone)).toEqual([pw.OUT_OF_DATE]);
  expect(pw.caseWhy(gone)).toEqual([pw.NOT_FOUND]);
  const changed = kase({ status: "ChangedSince", here: "Missing", out_of_date: true });
  expect(pw.caseWhy(changed)).toEqual([pw.NOT_FOUND]);
  const none = kase({ status: "NotAutomated", here: "Missing" });
  expect(labels(none)).toEqual(["No test in this environment's list"]);
  expect(pw.caseWhy(none)).toEqual([]);
});

test("another test running here is said when a named one is gone", () => {
  const c = kase({ here: "Yes", out_of_date: true, tests: [testOf("Missing"), testOf("Yes", "b")] });
  expect(labels(c)).toEqual(["Some tests run here", pw.OUT_OF_DATE]);
  expect(pw.caseWhy(c)).toEqual(["The record names a test that is no longer there. Another test of this case runs here."]);
});

test("the other ways the record is out of date are each said as they are", () => {
  expect(pw.caseWhy(kase({ status: "NotAutomated", here: "Yes", out_of_date: true, tests: [testOf("Yes")] }))).toEqual([pw.NAMED_THOUGH_NOT_AUTOMATED]);
  expect(pw.caseWhy(kase({ here: "OtherRelease", out_of_date: true, tests: [testOf("Missing"), testOf("OtherRelease", "b")] }))).toEqual([pw.NAMED_GONE]);
});

test("a settings test says why it cannot be run, once", () => {
  const why = "Changes a setting or signs in by itself, so it cannot be run from here.";
  const c = kase({ here: "SettingsTest", tests: [testOf("SettingsTest")] });
  expect(labels(c)).toEqual(["Settings test"]);
  expect(pw.caseWhy(c)).toEqual([]);
  expect(pw.testMark(c, c.tests[0])?.why).toBe(why);
  expect(pw.caseWhy(kase({ here: "SettingsTest" }))).toEqual([why]);
});

test("why a case is blocked is hidden when the record is out of date about it", () => {
  const c = kase({ status: "NotAutomated", blocked_reason: "No data" });
  expect(pw.blockedReason(c)).toBe("No data");
  expect(pw.blockedReason({ ...c, out_of_date: true })).toBe("");
});
