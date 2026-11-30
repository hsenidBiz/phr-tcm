import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { CaseScript } from "../../../src/bindings";
import {
  isAreaWalkSentence,
  labelledNotes,
  noteKind,
  uncheckedExpectations,
  uncheckedLine,
  uncheckedText,
  uncheckedWords,
} from "../../../src/screens/AutoRun/unchecked";

const FIXTURE = join(
  dirname(fileURLToPath(import.meta.url)),
  "../../../src-tauri/tests/fixtures/unchecked_expectations.json",
);
const table = JSON.parse(readFileSync(FIXTURE, "utf-8")) as {
  name: string;
  script: CaseScript;
  lines: string[];
  words: string;
}[];

describe("uncheckedExpectations", () => {
  it("counts as the shared fixture says", () => {
    expect(table.length).toBeGreaterThan(5);
    for (const row of table) {
      const found = uncheckedExpectations(row.script);
      expect([row.name, found.map(uncheckedLine)]).toEqual([row.name, row.lines]);
      expect([row.name, found.length === 0 ? "" : uncheckedWords(found.length)]).toEqual([row.name, row.words]);
    }
  });

  it("says one expectation in the singular and the rest in the plural", () => {
    expect(uncheckedWords(1)).toBe("1 expectation unchecked");
    expect(uncheckedWords(3)).toBe("3 expectations unchecked");
  });
});

describe("uncheckedText", () => {
  it("gives a sentence as it stands, trimmed", () => {
    expect(uncheckedText("  a  ")).toBe("a");
  });

  it("gives the entries as item - why, one after another", () => {
    expect(
      uncheckedText([
        { item: "no lock icon", why: "why one" },
        { item: "the click", why: "why two", stand_in: "expect_hidden" },
      ]),
    ).toBe("no lock icon - why one; the click - why two");
  });

  it("gives null for none, an empty list or a blank sentence", () => {
    expect(uncheckedText([])).toBeNull();
    expect(uncheckedText("")).toBeNull();
    expect(uncheckedText("   ")).toBeNull();
    expect(uncheckedText(null)).toBeNull();
    expect(uncheckedText(undefined)).toBeNull();
  });
});

// The same phrasings `autorun_unchecked.rs` pins (`AREA_PHRASES`, `NOT_AREA_PHRASES`).
const AREA_PHRASES = [
  "The run's recorded Definition Wizard area does this navigation before step 1, so the script starts past it.",
  "The run\u2019s recorded Definition Wizard area opens Performance Management > Setup & Configuration and the menu item before step 1, so the script starts past it.",
  "The recorded Common Configurator area performs this navigation before step 1, so there is nothing further to do or assert here.",
  "The menu panel belongs to the host shell, whose markup is not driven by a script; the run's recorded Definition Wizard area opens it before step 1 and a run that cannot find it is stopped there.",
  "Opening Performance Management System in the host-shell menu is done by the run's recorded area, not by the script.",
  "Finding the Definition Wizard menu item is done by the run's recorded area, not by the script; the script checks the page that menu item opens in step 4.",
];
const NOT_AREA_PHRASES = [
  // Admits something is not checked: stays unchecked.
  "The run's area does this navigation before step 1; the setup resumes on Rating Methods, so the Welcome page cannot be asserted.",
  "The area opens the module before step 1, but the banner is not asserted.",
  "The area does this before step 1; the heading cannot be checked.",
  "The area does this before step 1; the heading is not checked.",
  "The area does this before step 1; the heading cannot be verified.",
  "The area does this before step 1, but the banner is not verified.",
  "The area does this before step 1, leaving the chart unasserted.",
  "The area does this navigation before step 10, so the script starts past it.",
  "Not walked: the shared draft is opened directly on step 3 (see step 3).",
  "No recorded area reaches another Performance Management page (only Definition Wizard and Manage Cycle exist, and a script can only return to its own area), so leaving the wizard cannot be asserted.",
  "The landing page shows only until the shared setup's landing is completed, so the card clicks are guarded.",
  "A person checks the colour before step 1 of the next case.",
];

describe("noteKind", () => {
  const script = (steps: unknown[]) => ({ case_id: 1, title: "t", steps }) as unknown as CaseScript;

  it("recognises the area walk's phrases and nothing else", () => {
    for (const p of AREA_PHRASES) expect([p, isAreaWalkSentence(p)]).toEqual([p, true]);
    for (const p of NOT_AREA_PHRASES) expect([p, isAreaWalkSentence(p)]).toEqual([p, false]);
  });

  it("sorts the clean-up, the area walk and an ordinary note", () => {
    const s = script([
      { step_number: 1, actions: [], unchecked: AREA_PHRASES[0] },
      { step_number: 2, actions: [{ kind: "click", selector: "#a" }], unchecked: "a person checks the colour" },
      { step_number: 3, actions: [{ kind: "click", selector: "#d" }], cleanup: true, unchecked: "removes what step 2 made" },
    ]);
    expect(s.steps.map((st, i) => noteKind(st, i, s))).toEqual(["area_walk", "unchecked", "clean_up"]);
    expect(labelledNotes(s).map((n) => [n.step, n.kind])).toEqual([
      [1, "area_walk"],
      [3, "clean_up"],
    ]);
    expect(uncheckedExpectations(s).map((e) => e.step)).toEqual([2]);
  });

  it("does not take a later step with actions before it for the area walk", () => {
    const s = script([
      { step_number: 1, actions: [{ kind: "click", selector: "#a" }] },
      { step_number: 2, actions: [], unchecked: AREA_PHRASES[0] },
    ]);
    expect(noteKind(s.steps[1], 1, s)).toBe("unchecked");
  });

  it("counts a step Auto Test performs itself as the area walk", () => {
    const s = script([
      { step_number: 1, actions: [], by_auto_run: true },
      { step_number: 2, actions: [{ kind: "click", selector: "#a" }] },
    ]);
    expect(noteKind(s.steps[0], 0, s)).toBe("area_walk");
  });
});

describe("labelledNotes lists", () => {
  it("words a list note as the Rust side does: blank items dropped, entries trimmed", () => {
    const s = {
      case_id: 1,
      title: "t",
      steps: [
        { step_number: 1, actions: [{ kind: "click", selector: "#a" }] },
        {
          step_number: 2,
          actions: [],
          cleanup: true,
          unchecked: [
            { item: "  ", why: "dropped" },
            { item: "the row", why: "" },
            { item: "a   b", why: "c" },
          ],
        },
      ],
    } as unknown as CaseScript;
    expect(labelledNotes(s)[0].text).toBe("the row -; a b - c");
  });
});
