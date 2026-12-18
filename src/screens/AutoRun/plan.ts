// What the Auto Test screens do with a plan from `auto_run_plan`: ask for
// one, and word its batches and the pauses between them. The plan carries
// no case titles - the screen has the case list and supplies them.

import { commands, type Pause, type PlanView, type RunScope } from "../../bindings";
import { isSpace } from "../../lib/trimRuns";

/**
 * The plan for these cases. Null when the answer is not a plan for exactly
 * these cases: a caller then runs in list order, as it did before plans.
 * A command that fails outright throws, so a caller can say so rather than
 * run in an order the person did not choose.
 */
export async function fetchPlan(
  org: string,
  project: string,
  /** A PBI's id, or the scope itself (a test suite's run). */
  scope: number | RunScope,
  ids: number[],
  /** An order not saved yet, planned in place of the saved one. */
  preview: number[] | null = null,
): Promise<PlanView | null> {
  const r = await commands.autoRunPlan(
    org,
    project,
    typeof scope === "number" ? { kind: "pbi", pbi_id: scope } : scope,
    ids,
    preview,
  );
  if (r?.status === "error") throw new Error(String(r.error));
  if (r?.status !== "ok") return null;
  const plan = r.data;
  if (!plan || !Array.isArray(plan.order) || !Array.isArray(plan.phases)) return null;
  if (!Array.isArray(plan.pauses)) return null;
  if (plan.order.length !== ids.length) return null;
  const want = new Set(ids);
  if (!plan.order.every((id) => want.delete(id))) return null;
  return plan;
}

/** `#<id> <title>`, or `#<id>` alone when the title is not known. */
export function caseLabel(id: number, titleOf: (id: number) => string | undefined): string {
  const t = titleOf(id)?.trim();
  return t ? `#${id} ${t}` : `#${id}`;
}

/** One line per name to revert, in the spec's words. */
export function resetLines(reset: Pick<Pause, "names" | "changed_by">, titleOf: (id: number) => string | undefined): string[] {
  return reset.names.map((name) => {
    const by = reset.changed_by.find(([n]) => n === name)?.[1] ?? [];
    const who = by.map((id) => caseLabel(id, titleOf)).join(", ");
    return who ? `Reset: revert "${name}" (changed by ${who})` : `Reset: revert "${name}"`;
  });
}

/** The lines for the settings a pause sets: before Batch 1, `make sure
 * <name> is <value>`; before a later batch, `Set <name> to <value>`. */
export function setLines(pause: Pick<Pause, "batch" | "set">): string[] {
  return (pause.set ?? []).map(([name, value]) =>
    pause.batch === 1 ? `Make sure ${name} is ${value}` : `Set ${name} to ${value}`,
  );
}

/** Every line a pause shows, settings first, then what to put back. */
export function pauseLines(pause: Pause, titleOf: (id: number) => string | undefined): string[] {
  return [...setLines(pause), ...resetLines(pause, titleOf)];
}

/** The batches of a plan, each with its pause (none before an unpaused
 * Batch 1). Empty when the plan has no pause: one implicit batch shows no
 * heading, so nothing changes for a selection without marks. */
export function planBatches(plan: PlanView | null | undefined): { n: number; ids: number[]; pause: Pause | null }[] {
  if (!plan || !plan.pauses?.length) return [];
  return plan.phases.map((ids, i) => ({
    n: i + 1,
    ids,
    pause: plan.pauses.find((p) => p.before_case_id === ids[0] && p.batch === i + 1) ?? null,
  }));
}

/** A pause's heading: `Before batch N`. */
export function pauseHeading(batch: number | undefined): string {
  return batch && batch > 0 ? `Before batch ${batch}` : "Before the next batch";
}

/** What a set item names, as chips, and the sentence to show for it. */
export interface SetItem {
  chips: string[];
  text: string;
}

const NOT_A_STAGE = new Set(["is", "to", "of"]);

const upFirst = (t: string) => t.charAt(0).toUpperCase() + t.slice(1);

/** `cycle <digits>` in a name, as a word of its own: it starts the name or
 * follows space, and takes the space before it (and a "of" before that)
 * along, so the leftover reads on. Linear: a pattern that opens with
 * "spaces, then cycle" retries from each space of a long run. */
function findCycle(text: string): { whole: string; number: string } | null {
  for (const m of text.matchAll(/cycle\s+(\d+)\b/gi)) {
    const at = m.index;
    if (at > 0 && !isSpace(text[at - 1])) continue;
    let start = at;
    while (start > 0 && isSpace(text[start - 1])) start--;
    // "of" with space before it, ahead of the space before "cycle".
    if (start < at && start >= 3 && text.slice(start - 2, start).toLowerCase() === "of" && isSpace(text[start - 3])) {
      start -= 2;
      while (start > 0 && isSpace(text[start - 1])) start--;
    }
    return { whole: text.slice(start, at + m[0].length), number: m[1] };
  }
  return null;
}

/** The word in front of "stage" (`intermediate_competency stage`): a run of
 * word characters and hyphens, then space, then the word "stage". */
function findWordBeforeStage(text: string): { whole: string; word: string } | null {
  for (const m of text.matchAll(/stage\b/gi)) {
    let gap = m.index;
    while (gap > 0 && isSpace(text[gap - 1])) gap--;
    if (gap === m.index) continue;
    let start = gap;
    while (start > 0 && /[\w-]/.test(text[start - 1])) start--;
    if (start === gap) continue;
    return { whole: text.slice(start, m.index + m[0].length), word: text.slice(start, gap) };
  }
  return null;
}

/** A name without the "of" the chips left hanging at its start ("of of x")
 * or its end ("x of of"), in any case. Walks in from each end: a pattern for
 * "repeated of, then the end" retries from every "of" of a long run. */
function dropOfEdges(s: string): string {
  let from = 0;
  while (s.slice(from, from + 3).toLowerCase() === "of ") from += 3;
  let to = s.length;
  while (to - 3 >= from && s.slice(to - 3, to).toLowerCase() === " of") to -= 3;
  return s.slice(from, to);
}

/** Split a setting's name like `000015 stage intermediate_competency of cycle
 * 11892` into chips (employee number at the start, cycle, stage) and the
 * words left over. A name with none of them is not recognised: null. */
export function parseSetName(name: string): { chips: string[]; rest: string } | null {
  let text = name;
  const employee = /^\s*(\d{6})\b/.exec(text);
  if (employee) text = text.slice(employee[0].length);
  const cycle = findCycle(text);
  let stage: RegExpExecArray | null = null;
  for (const m of text.matchAll(/\bstage\s+([\w-]+)/gi)) {
    if (!NOT_A_STAGE.has(m[1].toLowerCase())) {
      stage = m;
      break;
    }
  }
  const before = stage ? null : findWordBeforeStage(text);
  const stageHit = stage ? { whole: stage[0], word: stage[1] } : before;
  if (!employee && !cycle && !stageHit) return null;
  for (const m of [cycle?.whole, stageHit?.whole]) if (m) text = text.replace(m, " ");
  const rest = dropOfEdges(text.replace(/[,\s]+/g, " ")).trim();
  // Always employee, cycle, stage, whatever order the name uses.
  const chips = [
    ...(employee ? ["Employee " + employee[1]] : []),
    ...(cycle ? ["Cycle " + cycle.number] : []),
    ...(stageHit ? ["Stage " + stageHit.word] : []),
  ];
  return { chips, rest };
}

/** What a setting shows: its chips and `Rest: value` (just the value when
 * nothing is left of the name). Null when the name is not recognised, and
 * the caller shows the whole line. */
export function parseSetItem(name: string, value: string): SetItem | null {
  const parsed = parseSetName(name);
  if (!parsed) return null;
  return { chips: parsed.chips, text: parsed.rest ? upFirst(parsed.rest) + ": " + value : upFirst(value) };
}

/** The cases still to run, grouped by the area before a title's first
 * ` - `. Areas keep the order they first appear in; a case without one goes
 * in `Other`, last. The title in each item has the area taken off. */
export function groupByArea(
  ids: readonly number[],
  titleOf: (id: number) => string | undefined,
): { area: string; items: { id: number; title: string }[] }[] {
  const groups = new Map<string, { id: number; title: string }[]>();
  const other: { id: number; title: string }[] = [];
  // An area literally called Other joins the area-less cases, not a second group.
  for (const id of ids) {
    const title = titleOf(id)?.trim() ?? "";
    const at = title.indexOf(" - ");
    const area = at > 0 ? title.slice(0, at).trim() : "";
    if (!area || area === "Other") {
      other.push({ id, title: area ? title.slice(at + 3).trim() : title });
      continue;
    }
    const list = groups.get(area) ?? [];
    list.push({ id, title: title.slice(at + 3).trim() });
    groups.set(area, list);
  }
  const out = [...groups].map(([area, items]) => ({ area, items }));
  if (other.length) out.push({ area: "Other", items: other });
  return out;
}

/** `Batch 2 (4 cases)`. */
export function batchLabel(n: number, size: number): string {
  return `Batch ${n} (${size} ${size === 1 ? "case" : "cases"})`;
}

/** The batch a case is in, 1-based, and how many batches there are; null
 * for a plan without pauses or a case it does not hold. */
export function batchOf(plan: PlanView | null | undefined, caseId: number): { n: number; of: number } | null {
  const batches = planBatches(plan);
  const at = batches.findIndex((b) => b.ids.includes(caseId));
  return at < 0 ? null : { n: at + 1, of: batches.length };
}

/** A pause as a run recorded it: its batch (absent on a run saved before
 * batches), what it set, the names reverted and how it ended. */
export type RecordedReset = {
  before_case_id: number;
  batch?: number;
  set?: [string, string][];
  names?: string[];
  outcome?: string;
};

/** The lines a recorded pause is shown with, in the report's words: one
 * per setting (`Before Batch 1: make sure <name> is <value>`, later `Set
 * <name> to <value>`), then one per name (`Reset: revert "<name>"`), each
 * ending ` - continued` (or `- stopped`). */
export function recordedResetLines(reset: RecordedReset): string[] {
  const ended = reset.outcome === "continued" || reset.outcome === "stopped" ? ` - ${reset.outcome}` : "";
  const set = (reset.set ?? []).map(([name, value]) =>
    reset.batch === 1 ? `Before Batch 1: make sure ${name} is ${value}${ended}` : `Set ${name} to ${value}${ended}`,
  );
  return [...set, ...(reset.names ?? []).map((name) => `Reset: revert "${name}"${ended}`)];
}

/** The recorded pause lines due before case `caseId` in a run. */
export function resetLinesBefore(resets: readonly RecordedReset[] | undefined, caseId: number): string[] {
  return (resets ?? []).filter((r) => r.before_case_id === caseId).flatMap(recordedResetLines);
}

/** The batch each case of a recorded run ran in, by case id: Batch 1 up
 * to the first recorded pause with a batch, then the batch each such pause
 * opened. Empty for a run recorded before batches. */
export function recordedBatches(run: {
  resets?: readonly RecordedReset[] | null;
  cases: readonly { case_id: number }[];
}): Map<number, number> {
  const out = new Map<number, number>();
  const resets = run.resets ?? [];
  if (!resets.some((r) => (r.batch ?? 0) > 0)) return out;
  let at = 1;
  for (const c of run.cases) {
    const opened = resets.find((r) => r.before_case_id === c.case_id && (r.batch ?? 0) > 0);
    if (opened?.batch) at = opened.batch;
    out.set(c.case_id, at);
  }
  return out;
}

/** The batch heading due before the shown case at `index` of `shown` (the
 * cases a filter leaves, in run order): `Batch N` before the first shown
 * case of each batch, so a heading stays when a filter hides the case its
 * batch starts with. */
export function shownBatchHeading(
  batches: ReadonlyMap<number, number>,
  shown: readonly { case_id: number }[],
  index: number,
): string | null {
  const n = batches.get(shown[index]?.case_id ?? -1);
  if (n == null) return null;
  const before = index > 0 ? batches.get(shown[index - 1].case_id) : undefined;
  return before === n ? null : `Batch ${n}`;
}

/** The batch heading due before case `caseId` in a recorded run, as the
 * report has it: `Batch N` where a recorded pause opened one, and `Batch 1`
 * before the run's first case. None for a run recorded before batches. */
export function batchHeadingBefore(
  run: { resets?: readonly RecordedReset[] | null; cases: readonly { case_id: number }[] },
  caseId: number,
): string | null {
  const resets = run.resets ?? [];
  if (!resets.some((r) => (r.batch ?? 0) > 0)) return null;
  const opened = resets.find((r) => r.before_case_id === caseId && (r.batch ?? 0) > 0);
  if (opened) return `Batch ${opened.batch}`;
  return run.cases[0]?.case_id === caseId ? "Batch 1" : null;
}

/** The words before the batch number in `stoppedAtPause` - the same as the
 * unattended run's (`autorun::replay::STOPPED_AT_PAUSE`). */
export const STOPPED_AT_PAUSE = "not run: the run stopped at a pause before Batch";

/** The sentence every case left is recorded with when a run stops at the
 * pause before batch `batch`. */
export function stoppedAtPause(batch: number): string {
  return `${STOPPED_AT_PAUSE} ${batch}`;
}
