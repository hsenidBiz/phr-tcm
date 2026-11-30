// What a step's script leaves unchecked, as text. `StepScript.unchecked` is
// one sentence (the step checks nothing, and why) or a list of
// { item, why } entries; the screens show either as one line.

import type { CaseScript, StepScript, Unchecked } from "../../bindings";
import { plural } from "../../lib/plural";
import { doneByAutoRun } from "./byAutoRun";

/** A sentence as it stands, or the entries as "item - why; item - why";
 * null for none or blank. The value comes from JSON a person may be typing,
 * so anything that is not one of the two shapes counts as none. */
export function uncheckedText(u: Unchecked | null | undefined): string | null {
  const parts = uncheckedParts(u);
  return parts.length > 0 ? parts.join("; ") : null;
}

/** One expectation a script leaves unchecked: the TypeScript mirror of
 * `autorun::unchecked::UncheckedExpectation`, held to the same fixture. */
export type UncheckedExpectation = { step: number; item: string; why: string; stand_in: string | null };

/** The item of a step whose `unchecked` is one sentence. */
export const WHOLE_STEP_ITEM = "the step's expected result";

function collapsed(s: string): string {
  return s.split(/\s+/).filter(Boolean).join(" ");
}

/** What a step's note is about: the TypeScript mirror of `autorun::unchecked::NoteKind`. */
export type NoteKind = "unchecked" | "area_walk" | "clean_up";

/** The word a script's sentence uses for the run's area. */
const AREA_WORD = "area";

/** Mirror of `AREA_WALK_PHRASES` in `autorun/unchecked.rs`: lower case, straight
 * quotes; a sentence is the area walk's when it has the word "area" and every
 * phrase of one entry. Found in real scripts; both suites pin the same cases. */
export const AREA_WALK_PHRASES: readonly (readonly string[])[] = [
  ["before step 1"],
  ["done by the run's", "not by the script"],
];

/** Mirror of `CONCESSIONS`: a sentence that also admits something is not
 * checked stays an unchecked expectation. The bare word "assert" does not count. */
export const CONCESSIONS: readonly string[] = [
  "cannot be asserted",
  "not asserted",
  "cannot be checked",
  "not checked",
  "unasserted",
  "cannot be verified",
  "not verified",
];

/** Whether `t` holds `phrase` as whole words (not "before step 10" for "before step 1"). */
function hasPhrase(t: string, phrase: string): boolean {
  for (let i = t.indexOf(phrase); i >= 0; i = t.indexOf(phrase, i + 1)) {
    if (!/^[\p{L}\p{N}]/u.test(t.slice(i + phrase.length))) return true;
  }
  return false;
}

/** Mirror of `concedes`: whether a sentence admits something is not checked. */
export function concedes(sentence: string): boolean {
  const t = collapsed(sentence.toLowerCase().replace(/\u2019/g, "'"));
  return CONCESSIONS.some((c) => t.includes(c));
}

/** Whether a whole-step sentence says the run's area does what the step
 * expects, and admits nothing else is left unchecked. */
export function isAreaWalkSentence(sentence: string): boolean {
  const t = collapsed(sentence.toLowerCase().replace(/\u2019/g, "'"));
  return (
    t.split(/[^\p{L}\p{N}]+/u).includes(AREA_WORD) &&
    !CONCESSIONS.some((c) => t.includes(c)) &&
    AREA_WALK_PHRASES.some((all) => all.every((p) => hasPhrase(t, p)))
  );
}

/** `autorun::unchecked::note_kind`: the clean-up, a step Auto Test performs
 * itself, an opening step with no actions whose one sentence says the area does
 * its navigation, or an unchecked expectation. `index` is the step's place
 * among the case steps (any for the clean-up). */
export function noteKind(step: StepScript, index: number, script: CaseScript): NoteKind {
  if (step.cleanup) return "clean_up";
  // A step only inferred to be Auto Test's own (no mark) whose sentence admits
  // something is not checked keeps that as an unchecked expectation.
  const admits = step.by_auto_run !== true && typeof step.unchecked === "string" && concedes(step.unchecked);
  if (doneByAutoRun(script).has(step.step_number) && !admits) return "area_walk";
  const caseSteps = script.steps.filter((s) => !s.cleanup);
  const opening = step.actions.length === 0 && caseSteps.slice(0, index).every((s) => s.actions.length === 0);
  return opening && typeof step.unchecked === "string" && isAreaWalkSentence(step.unchecked) ? "area_walk" : "unchecked";
}

/** A note that is not "unchecked": the step, what it is, and the script's words. */
export type LabelledNote = { step: number; kind: "area_walk" | "clean_up"; text: string };

/** `autorun::unchecked::labelled_notes`: the area walk's and the clean-up's notes
 * in run order (case steps, then the clean-up), only those with words. */
export function labelledNotes(script: CaseScript): LabelledNote[] {
  const out: LabelledNote[] = [];
  const ordered = [...script.steps.filter((s) => !s.cleanup), ...script.steps.filter((s) => s.cleanup).slice(0, 1)];
  for (const [i, step] of ordered.entries()) {
    const kind = noteKind(step, i, script);
    if (kind === "unchecked") continue;
    // What Auto Test does before step 1 needs no line of its own; only a note that says the area walk does it.
    if (kind === "area_walk" && !(typeof step.unchecked === "string" && isAreaWalkSentence(step.unchecked))) continue;
    const text = uncheckedParts(step.unchecked).map(collapsed).join("; ").trim();
    if (text) out.push({ step: step.step_number, kind, text });
  }
  return out;
}

/** The tag a labelled note carries. */
export function noteTag(kind: "area_walk" | "clean_up"): string {
  return kind === "clean_up" ? "Clean-up" : "Covered by the area walk";
}

/** `autorun::unchecked::expectations`: case steps (not `cleanup`) in run
 * order, whitespace collapsed; a sentence is one expectation, a list one per
 * entry, and a blank sentence or entry is left out. A step Auto Test performs
 * itself, or whose note says the area walk covers it (`noteKind`), has none. */
export function uncheckedExpectations(script: CaseScript): UncheckedExpectation[] {
  const out: UncheckedExpectation[] = [];
  const caseSteps = script.steps.filter((s) => !s.cleanup);
  for (const [i, step] of caseSteps.entries()) {
    if (noteKind(step, i, script) !== "unchecked") continue;
    const u = step.unchecked;
    if (typeof u === "string") {
      const why = collapsed(u);
      if (why) out.push({ step: step.step_number, item: WHOLE_STEP_ITEM, why, stand_in: null });
    } else if (Array.isArray(u)) {
      for (const entry of u) {
        if (typeof entry !== "object" || entry === null || typeof entry.item !== "string") continue;
        const item = collapsed(entry.item);
        if (!item) continue;
        const stand_in = typeof entry.stand_in === "string" ? collapsed(entry.stand_in) || null : null;
        const why = typeof entry.why === "string" ? collapsed(entry.why) : "";
        out.push({ step: step.step_number, item, why, stand_in });
      }
    }
  }
  return out;
}

/** "item - why" + " (stand-in: kind)": the entry without its step, for a line shown under that step. */
export function uncheckedDetail(e: UncheckedExpectation): string {
  const line = `${e.item} - ${e.why}`;
  return e.stand_in ? `${line} (stand-in: ${e.stand_in})` : line;
}

/** "step 3: item - why" + " (stand-in: kind)". */
export function uncheckedLine(e: UncheckedExpectation): string {
  return `step ${e.step}: ${uncheckedDetail(e)}`;
}

/** "1 expectation unchecked" / "N expectations unchecked". */
export function uncheckedWords(n: number): string {
  return `${plural(n, "expectation")} unchecked`;
}

/** What a step leaves unchecked, one line per part: the sentence as it
 * stands, or each entry as "item - why". Empty for none or blank, and for
 * a shape that is neither (the value comes from JSON a person may be
 * typing). */
export function uncheckedParts(u: Unchecked | null | undefined): string[] {
  if (typeof u === "string") return u.trim() ? [u.trim()] : [];
  if (!Array.isArray(u)) return [];
  return u
    .filter((e) => typeof e === "object" && e !== null && typeof e.item === "string" && e.item.trim() !== "")
    .map((e) => `${e.item.trim()} - ${typeof e.why === "string" ? e.why.trim() : ""}`);
}
