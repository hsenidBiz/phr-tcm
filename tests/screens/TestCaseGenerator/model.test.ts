// tests/screens/TestCaseGenerator/model.test.ts
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, test } from "vitest";
import {
  commandLine, edgeCases, LOCAL_ONLY, LOCAL_ONLY_SENTENCE, namesLine, sentence, svgSize, wikiMarkdown, journeyCharts, questionRows, readDesign, readPublishPlan, stageLabel, stripLocalImages, toCaseRow,
} from "../../../src/screens/TestCaseGenerator/model";

test("each state reads as a plain word with its tone", () => {
  expect(stageLabel("pending")).toEqual({ text: "Not started", tone: "muted" });
  expect(stageLabel("stale")).toEqual({ text: "Out of date", tone: "warning" });
  expect(stageLabel("stale", true)).toEqual({ text: "Partly uploaded", tone: "warning" });
  expect(stageLabel("done", true)).toEqual({ text: "Done", tone: "success" });
  expect(stageLabel("odd")).toEqual({ text: "odd", tone: "muted" });
});

test("command lines follow the command's hint and the --dir rule", () => {
  expect(commandLine("setup", { featurePath: "/HR/Leave", wiki: "HR.wiki" }))
    .toBe('/tcm:generate-test-cases setup "/HR/Leave" --wiki "HR.wiki"');
  expect(commandLine("setup", { featurePath: "/HR/Leave" })).toBeNull();
  expect(commandLine("setup", { feature: "leave" })).toBe("/tcm:generate-test-cases setup --dir leave");
  expect(commandLine("analysis", { feature: "leave" })).toBe("/tcm:generate-test-cases analysis --dir leave");
  expect(commandLine("upload", { feature: "leave", pbiId: 42 })).toBe("/tcm:generate-test-cases upload 42 --dir leave");
  expect(commandLine("upload", { feature: "leave", pbiId: null })).toBeNull();
  expect(commandLine("setup", {})).toBeNull();
});

test("journey charts come in drawing order", () => {
  expect(journeyCharts(["test-analysis/journeys-2.svg", "test-analysis/journeys.json", "test-analysis/journeys-10.svg", "test-analysis/journeys-1.svg"]))
    .toEqual(["test-analysis/journeys-1.svg", "test-analysis/journeys-2.svg", "test-analysis/journeys-10.svg"]);
  expect(journeyCharts(["test-analysis/journeys.svg"])).toEqual(["test-analysis/journeys.svg"]);
});

const ANALYSIS = `### Apply for leave
1. Open the form (UAC 1.1)
#### Edge cases
| No. | Edge case | UACs | Derived or stated |
|---|---|---|---|
| EC1 | No leave balance left. | UAC 1.2 | Stated |
### Cancel leave
#### Edge cases
| No. | Edge case | UACs | Derived or stated |
|---|---|---|---|
| EC2 | Cancelled after approval. | UAC 2.1 | Derived |`;

test("edge cases are read from every journey's table", () => {
  expect(edgeCases(ANALYSIS)).toEqual([
    { no: "EC1", journey: "Apply for leave", text: "No leave balance left.", uacs: "UAC 1.2", kind: "Stated" },
    { no: "EC2", journey: "Cancel leave", text: "Cancelled after approval.", uacs: "UAC 2.1", kind: "Derived" },
  ]);
  expect(edgeCases("no tables here")).toEqual([]);
});

test("the questions summary is read row by row", () => {
  const md = `## Summary\n\n| No. | Question | For | Status |\n|---|---|---|---|\n| Q1 | Is half a day allowed? | BA | Open |\n\n## For the BA\n| Q9 | not in summary | BA | Open |`;
  expect(questionRows(md)).toEqual([{ no: "Q1", question: "Is half a day allowed?", owner: "BA", status: "Open" }]);
});

test("local image links are dropped, web ones kept", () => {
  expect(stripLocalImages("A\n![User journeys](journeys.svg)\nB ![x](https://example.com/a.png)"))
    .toBe("A\n\nB ![x](https://example.com/a.png)");
});

const DESIGN = JSON.stringify({
  title: "Test design: Leave",
  common_preconditions: ["Leave module is on."],
  topics: [{ label: "Apply", children: [{ label: "Form", cases: [
    { id: "TC01", type: "positive", priority: 2, title: "Form opens", technique: "Requirement check",
      preconditions: ["Signed in as an employee."], steps: [{ do: "Open Leave.", expect: "The form opens." }], ado: 1234 },
  ] }] }],
});

test("design cases are found at any depth, with their topic path", () => {
  const r = readDesign(DESIGN);
  if (!r.ok) throw new Error(r.error);
  expect(r.commonPreconditions).toEqual(["Leave module is on."]);
  expect(r.cases).toEqual([expect.objectContaining({ id: "TC01", topic: "Apply / Form", ado: 1234, priority: 2 })]);
});

test("a broken test-cases.json is a sentence, not a crash", () => {
  const r = readDesign("{ nope");
  expect(r.ok).toBe(false);
  if (!r.ok) expect(r.error).toMatch(/^test-cases\.json could not be read: /);
});

test("a design case becomes a View Test Cases row", () => {
  const r = readDesign(DESIGN);
  if (!r.ok) throw new Error(r.error);
  const row = toCaseRow(r.cases[0], r.commonPreconditions);
  expect(row.idLabel).toBe("TC01 · #1234");
  expect(row.meta).toBe("P2 · positive · 1 step");
  expect(row.full.id).toBe(1234);
  expect(row.full.steps).toEqual([{ action: "Open Leave.", expected: "The form opens." }]);
  expect(row.full.preconditions).toBe("- Leave module is on.\n- Signed in as an employee.");
});

const DRY = {
  dry_run: true, stage: "analysis",
  parent_page: { path: "/HR/Leave/Test Analysis", action: "create" },
  attachments: [{ file: "test-analysis/journeys.svg", name: "journeys-1a2b.svg", action: "upload", n: 1 }],
  pages: [
    { file: "test-analysis/test-analysis.md", path: "/HR/Leave/Test Analysis/Test analysis", action: "create", new_text: "# A\nB", old_text: null, diff_omitted: null },
    { file: "test-analysis/questions-and-answers.md", path: "/HR/Leave/Test Analysis/Questions and answers", action: "update", new_text: null, old_text: null, diff_omitted: "too large to show the changes" },
  ],
  links_left_as_they_are: [], comment: { task: 77, title: "Analyse leave", type: "Task", text: "Test analysis published." },
  changed: true, wiki: { project: "HR", wiki: "HR.wiki", parent_page: "/HR/Leave/Test Analysis" },
};

test("the publish dry run is read page by page", () => {
  const v = readPublishPlan(DRY);
  expect(v?.parent).toEqual({ path: "/HR/Leave/Test Analysis", action: "create" });
  expect(v?.pages[0]).toEqual({ file: "test-analysis/test-analysis.md", path: "/HR/Leave/Test Analysis/Test analysis", action: "create", newText: "# A\nB", oldText: null, omitted: null, answersRemoved: [] });
  expect(v?.pages[1].omitted).toBe("too large to show the changes");
  expect(v?.attachments).toEqual([{ file: "test-analysis/journeys.svg", name: "journeys-1a2b.svg", action: "upload" }]);
  expect(v?.comment).toEqual({ task: 77, title: "Analyse leave", type: "Task", text: "Test analysis published." });
});

test("the dry run's notes are read, and absent ones are none", () => {
  expect(readPublishPlan({ ...DRY, notes: ["n1"] })?.notes).toEqual(["n1"]);
  expect(readPublishPlan(DRY)?.notes).toEqual([]);
  expect(readPublishPlan({ ...DRY, notes: [1] })).toBeNull();
  expect(readPublishPlan({ ...DRY, notes: "n1" })).toBeNull();
});

test("a payload that is not the dry run reads as null", () => {
  expect(readPublishPlan(null)).toBeNull();
  expect(readPublishPlan({ pages: "x" })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ path: 3, action: "create" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ path: "/p", action: "remove" }] })).toBeNull();
});

test("deeply nested topics are read without throwing", () => {
  const n = 10000;
  const json = `{"topics":` + `[{"label":"t","children":`.repeat(n) + "[]" + "}]".repeat(n) + "}";
  const r = readDesign(json);
  expect(typeof r.ok).toBe("boolean");
  const deep = JSON.stringify({ topics: [{ label: "a", cases: [{ id: "TC01" }], children: [{ label: "b", cases: [{ id: "TC02" }] }] }] });
  const d = readDesign(deep);
  if (!d.ok) throw new Error(d.error);
  expect(d.cases.map((c) => c.topic)).toEqual(["a", "a / b"]);
});

test("a design file whose root is not an object is a sentence", () => {
  for (const raw of ["null", "[]", "5", '"s"']) {
    const r = readDesign(raw);
    expect(r.ok).toBe(false);
  }
});

test("degenerate markdown is stripped in bounded time", () => {
  for (const bad of ["![".repeat(500000), "![a](".repeat(170000)]) {
    const t0 = performance.now();
    stripLocalImages(bad);
    expect(performance.now() - t0).toBeLessThan(500);
  }
});

test("a design case with several steps says steps, one says step", () => {
  const c = { id: "TC", title: "", type: "", priority: null, technique: "", topic: "", preconditions: [], steps: [{ do: "a", expect: "b" }, { do: "c", expect: "d" }], ado: null };
  expect(toCaseRow(c, []).meta).toBe("2 steps");
});

test("a created or updated page with nothing to show is not a plan", () => {
  const page = { file: "f", path: "/p", action: "create", new_text: null, old_text: null, diff_omitted: null };
  expect(readPublishPlan({ ...DRY, pages: [page] })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, action: "update" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, action: "unchanged" }] })).not.toBeNull();
});

test("a malformed attachment or comment makes the whole plan unreadable", () => {
  expect(readPublishPlan({ ...DRY, attachments: [{ file: "f", name: "n", action: "remove" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, attachments: [{ file: "f" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, attachments: "x" })).toBeNull();
  expect(readPublishPlan({ ...DRY, comment: "Test analysis published." })).toBeNull();
  expect(readPublishPlan({ ...DRY, comment: { task: "77", text: "x" } })).toBeNull();
  expect(readPublishPlan({ ...DRY, comment: null })?.comment).toBeNull();
  const { comment: _c, ...noComment } = DRY as Record<string, unknown>;
  expect(readPublishPlan(noComment)?.comment).toBeNull();
});

test("a local-only setup line ends in --no-upload", () => {
  expect(commandLine("setup", { featurePath: "/HR/Leave", wiki: "HR.wiki", localOnly: true }))
    .toBe('/tcm:generate-test-cases setup "/HR/Leave" --wiki "HR.wiki" --no-upload');
  expect(commandLine("setup", { feature: "leave", localOnly: true })).toBe("/tcm:generate-test-cases setup --dir leave --no-upload");
  expect(commandLine("setup", { feature: "leave", localOnly: false })).toBe("/tcm:generate-test-cases setup --dir leave");
});

test("the names line shows not set for a missing name", () => {
  expect(namesLine({ module: "My Documents", feature: null })).toBe("Module: My Documents · Feature: not set");
  expect(LOCAL_ONLY_SENTENCE).toBe("The workspace is local only. Run setup --upload to turn uploads on");
});

test("a picture under attachments stays, any other local picture goes, and the size suffix is removed", () => {
  expect(stripLocalImages("![a](attachments/screen%201.png =400x)", true)).toBe("![a](attachments/screen%201.png)");
  expect(stripLocalImages("![a](attachments/x.png =x200) ![b](other/x.png) ![c](attachments/../x.png)", true)).toBe("![a](attachments/x.png)  ");
  expect(stripLocalImages("![w](https://e.com/a.png =10x10)")).toBe("![w](https://e.com/a.png)");
});

test("without a picture loader an attachments image is stripped too", () => {
  expect(stripLocalImages("a ![p](attachments/x.png) b")).toBe("a  b");
});

test("a numeric case id reads as the text Rust uses for it", () => {
  const r = readDesign(JSON.stringify({ topics: [{ label: "T", cases: [{ id: 5, title: "x", steps: [] }, { id: "TC02", title: "y", steps: [] }] }] }));
  expect(r.ok && r.cases.map((c) => c.id)).toEqual(["5", "TC02"]);
});

test("LOCAL_ONLY is the sentence the Rust registry gives", () => {
  const rs = readFileSync(resolve(process.cwd(), "src-tauri/src/skills/workspace/registry.rs"), "utf8");
  expect(rs).toContain(`pub const LOCAL_ONLY: &str = ${JSON.stringify(LOCAL_ONLY)};`);
});

test("sentence capitalises the first character only", () => {
  expect(sentence("the test analysis is not written yet: run analysis first")).toBe("The test analysis is not written yet: run analysis first");
  expect(sentence("Already")).toBe("Already");
  expect(sentence("")).toBe("");
});

test("wikiMarkdown gives a bold or italic heading its missing space", () => {
  expect(wikiMarkdown("#**Employee Attributes**")).toBe("# **Employee Attributes**");
  expect(wikiMarkdown("###**UAC 1.1 – Access Employee Attributes**")).toBe("### **UAC 1.1 – Access Employee Attributes**");
  expect(wikiMarkdown("##_Note_")).toBe("## _Note_");
  expect(wikiMarkdown("###***Both***")).toBe("### ***Both***");
  // Still not a heading: a work item, or a bare marker run.
  expect(wikiMarkdown("#138110")).toBe("#138110");
  expect(wikiMarkdown("#**")).toBe("#**");
  expect(wikiMarkdown("#**42**")).toBe("# **42**");
  expect(wikiMarkdown("###**1.1 Description**")).toBe("### **1.1 Description**");
});

test("wikiMarkdown gives a heading its missing space", () => {
  expect(wikiMarkdown("#Employee Attributes")).toBe("# Employee Attributes");
  expect(wikiMarkdown("###Description")).toBe("### Description");
  expect(wikiMarkdown("######Six")).toBe("###### Six");
  expect(wikiMarkdown("###UAC 1.1 – Save")).toBe("### UAC 1.1 – Save");
  expect(wikiMarkdown("#École")).toBe("# École");
  expect(wikiMarkdown("   ##Indented")).toBe("   ## Indented");
});

test("wikiMarkdown leaves everything that is not a missing-space heading", () => {
  for (const line of ["#138110", "# Already", "#", "####### seven", "#######seven", "    #Code", "text #Tag", "#_x", "#-x"]) {
    expect(wikiMarkdown(line)).toBe(line);
  }
});

test("wikiMarkdown leaves fenced code alone and keeps line endings", () => {
  expect(wikiMarkdown("#One\n```\n#Two\n```\n#Three")).toBe("# One\n```\n#Two\n```\n# Three");
  expect(wikiMarkdown("~~~\n#Two\n~~~\n#Three")).toBe("~~~\n#Two\n~~~\n# Three");
  expect(wikiMarkdown("#A\r\n###B\r\nline\r\n")).toBe("# A\r\n### B\r\nline\r\n");
});

test("svgSize reads width and height, else the viewBox", () => {
  expect(svgSize('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 20" width="1200" height="640"><g/></svg>')).toEqual({ w: 1200, h: 640 });
  expect(svgSize('<svg width="300px" height="150.5">')).toEqual({ w: 300, h: 150.5 });
  expect(svgSize('<svg viewBox="0 0 800 400"><g/></svg>')).toEqual({ w: 800, h: 400 });
  expect(svgSize('<svg viewBox="0,0,800,400">')).toEqual({ w: 800, h: 400 });
  expect(svgSize('<svg width="abc" viewBox="0 0 50 60">')).toEqual({ w: 50, h: 60 });
});

test("svgSize is null for garbage, zero or negative sizes", () => {
  expect(svgSize("not an svg")).toBeNull();
  expect(svgSize("<svg/>")).toBeNull();
  expect(svgSize('<svg width="0" height="10">')).toBeNull();
  expect(svgSize('<svg width="-5" height="10">')).toBeNull();
  expect(svgSize('<svg viewBox="0 0 0 10">')).toBeNull();
  expect(svgSize('<svg viewBox="0 0 x y">')).toBeNull();
  expect(svgSize('<svg viewBox="1 2 3">')).toBeNull();
});

test("svgSize is bounded and finds the root after a comment or prolog", () => {
  expect(svgSize('<svg width="1e21" height="10">')).toBeNull();
  expect(svgSize('<svg width="40000" height="10">')).toBeNull();
  expect(svgSize('<svg width="32767" height="10">')).toEqual({ w: 32767, h: 10 });
  expect(svgSize('<svg viewBox="0 0 0x10 20">')).toBeNull();
  expect(svgSize('<!-- <svg width="9" height="9"> --><svg width="100" height="50">')).toEqual({ w: 100, h: 50 });
  expect(svgSize('<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "<svg width=7 height=7>">]><svg width="100" height="50">')).toEqual({ w: 100, h: 50 });
});

test("wikiMarkdown: an inline triple-backtick is not a fence, an unclosed fence runs on, a longer closer closes", () => {
  expect(wikiMarkdown("```inline```\n#After")).toBe("```inline```\n# After");
  expect(wikiMarkdown("```\n#Code\n#More")).toBe("```\n#Code\n#More");
  expect(wikiMarkdown("```\n#Code\n````\n#After")).toBe("```\n#Code\n````\n# After");
  expect(wikiMarkdown("````\n#Code\n```\n#Still\n````\n#After")).toBe("````\n#Code\n```\n#Still\n````\n# After");
  expect(wikiMarkdown("~~~js`x\n#Code\n~~~")).toBe("~~~js`x\n#Code\n~~~");
}); 
test("a page's removed answers are read, and a bad shape fails closed", () => {
  const page = { file: "test-analysis/questions-and-answers.md", path: "/F/Test Analysis/Questions and answers", action: "update", new_text: "a", old_text: "b" };
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: ["Q1", "Q4"] }] })!.pages[0].answersRemoved).toEqual(["Q1", "Q4"]);
  expect(readPublishPlan({ ...DRY, pages: [page] })!.pages[0].answersRemoved).toEqual([]);
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: null }] })!.pages[0].answersRemoved).toEqual([]);
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: "Q1" }] })).toBeNull();
  expect(readPublishPlan({ ...DRY, pages: [{ ...page, answers_removed: [1] }] })).toBeNull();
});
