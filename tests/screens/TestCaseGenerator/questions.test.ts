import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "vitest";
import { openCount, readQuestions, sectionOfRole, visibleCards } from "../../../src/screens/TestCaseGenerator/questions";

const fx = (n: string) =>
  readFileSync(resolve(__dirname, `../../../src-tauri/tests/fixtures/answers/${n}`), "utf8");
const PAGE = fx("questions-page.md");
const FILLED = fx("questions-page.filled.md");

test("cards come from the BA and Solution Engineer sections, never Closed", () => {
  const c = readQuestions(PAGE);
  expect(c.map((x) => [x.q, x.section])).toEqual([[1, "ba"], [2, "ba"], [4, "se"]]);
  expect(c[0]).toMatchObject({
    question: "Do half days count against the balance?",
    forWhom: "BA",
    status: "Open",
    raised: "2026-12-01",
    onDiagram: "Apply for leave, step 2",
    tables: [],
    answer: "",
    answered: false,
  });
  expect(c[0].sources).toEqual([
    { source: "UAC 1.2", says: "Leave is taken in whole days." },
    { source: "Solution 4.1", says: "The balance is stored in hours." },
  ]);
});

test("an edge case table and an earlier answer are read", () => {
  const q2 = readQuestions(PAGE)[1];
  expect(q2.sources).toEqual([]);
  expect(q2.tables).toEqual([
    {
      header: ["No.", "Edge case", "UACs"],
      rows: [
        ["EC3", "A request that starts on a public holiday", "UAC 1.3"],
        ["EC4", "A request longer than the balance", "UAC 1.2"],
      ],
    },
  ]);
  expect(q2).toMatchObject({
    answer: "Yes, both.\nEC3 only on weekdays.",
    answeredBy: "Kim Perera (BA)",
    answeredOn: "2026-12-05",
    answered: true,
  });
});

test("what Rust writes reads back as typed", () => {
  const [q1, , q4] = readQuestions(FILLED);
  expect(q1).toMatchObject({
    answer: "Half days count as 0.5.\n# Not a heading\nSee UAC 1.2.",
    answeredBy: "Avin Alwis (BA)",
    answeredOn: "2026-12-10",
    documentUpdated: "FRD 4",
    answered: true,
  });
  expect(q4).toMatchObject({
    answer: "Use the leave balance service.",
    documentUpdated: "",
    answered: true,
  });
});

test("a typed line that starts with a backslash reads back as typed (P7)", () => {
  const page =
    "## For the BA\n\n### Q1. A?\n\nAnswer: first\n\\\\# kept\n\\\\x\n\\| pipe\n\\Answered by: not a label\nplain \\# mid\n\nAnswered by: Me\n\nAnswered on: 2026-12-10\n\nDocument updated:\n";
  expect(readQuestions(page)[0].answer).toBe(
    "first\n\\# kept\n\\x\n| pipe\nAnswered by: not a label\nplain \\# mid",
  );
});

test("a label-looking line escaped in any case reads back as typed", () => {
  const page =
    "## For the BA\n\n### Q1. A?\n\nAnswer: first\n\\answer: x\n\\ANSWERED BY: y\n\\plain\n\nAnswered by: Me\n\nAnswered on: 2026-12-10\n\nDocument updated:\n";
  expect(readQuestions(page)[0].answer).toBe("first\nanswer: x\nANSWERED BY: y\n\\plain");
});

test("blank lines inside an answer collapse (P19)", () => {
  const page =
    "## For the BA\n\n### Q1. A?\n\nAnswer: one\n\n\ntwo\n\nAnswered by:\n\nAnswered on:\n\nDocument updated:\n";
  expect(readQuestions(page)[0].answer).toBe("one\ntwo");
});

test("CRLF reads the same", () =>
  expect(readQuestions(PAGE.replace(/\n/g, "\r\n"))).toEqual(readQuestions(PAGE)));
test("no open questions gives no cards", () =>
  expect(readQuestions("## For the BA\n\nNo open questions.\n")).toEqual([]));
test("nothing readable never throws", () => {
  expect(readQuestions("")).toEqual([]);
  expect(readQuestions("### Q1. Orphan\n")).toEqual([]);
});
test("BA cards come first even when the page lists the Solution Engineer first", () => {
  const swapped =
    "## For the Solution Engineer\n\n### Q4. A?\n\nAnswer:\n\nAnswered by:\n\nAnswered on:\n\nDocument updated:\n\n## For the BA\n\n### Q1. B?\n\nAnswer:\n\nAnswered by:\n\nAnswered on:\n\nDocument updated:\n";
  expect(readQuestions(swapped).map((x) => x.q)).toEqual([1, 4]);
});
test("filters follow the role: no role shows every section", () => {
  const c = readQuestions(PAGE);
  expect(visibleCards(c, null, "open").map((x) => x.q)).toEqual([1, 4]);
  expect(visibleCards(c, "ba", "open").map((x) => x.q)).toEqual([1]);
  expect(visibleCards(c, "ba", "answered").map((x) => x.q)).toEqual([2]);
  expect(visibleCards(c, "solution_engineer", "open").map((x) => x.q)).toEqual([4]);
  expect(visibleCards(readQuestions(FILLED), null, "open")).toEqual([]);
});
test("sectionOfRole maps the two roles and null", () => {
  expect(sectionOfRole("ba")).toBe("ba");
  expect(sectionOfRole("solution_engineer")).toBe("se");
  expect(sectionOfRole(null)).toBeNull();
});
test("openCount counts unanswered questions per role and for all", () => {
  const c = readQuestions(PAGE);
  expect(openCount(c, "ba")).toBe(1);
  expect(openCount(c, "solution_engineer")).toBe(1);
  expect(openCount(c, null)).toBe(2);
  expect(openCount(readQuestions(FILLED), null)).toBe(0);
});
