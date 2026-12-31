// Test cases by id from Azure DevOps, for a list that may name a deleted one.
// All are asked for at once; one deleted case fails that whole read, so then
// they are read one by one and what comes back is kept.

import { commands, type AdoError, type TestCaseFull_Serialize } from "../../bindings";
import { describeAdoError } from "../../lib/ipc";

export type CaseModules = {
  /** The cases read, in the order asked for. */
  modules: [number, string][];
  /** How many could not be read, or were not asked for after giving up. */
  unread: number;
  /** What the last failed read said. */
  why: string;
};

export type Cases = {
  /** The cases read, in the order asked for. */
  cases: TestCaseFull_Serialize[];
  unread: number;
  why: string;
};

/** How many cases are read at once, one by one. When none of the first this
 * many reads gets an answer, no more are asked for. */
const AT_ONCE = 4;

type Read = { cases: TestCaseFull_Serialize[] } | { error: AdoError | null; why: string };

async function read(org: string, ids: number[], moduleRef: string | null, preconditionsRef: string | null): Promise<Read> {
  try {
    const r = await commands.testCasesByIds(org, ids, moduleRef, preconditionsRef);
    if (r.status === "error") return { error: r.error, why: describeAdoError(r.error) };
    return { cases: r.data };
  } catch (e) {
    return { error: null, why: e instanceof Error ? e.message : String(e) };
  }
}

/** `wanted` says whether anyone still waits for the answer. */
export async function readCases(
  org: string,
  ids: number[],
  moduleRef: string | null,
  preconditionsRef: string | null,
  wanted: () => boolean,
): Promise<Cases> {
  const all = await read(org, ids, moduleRef, preconditionsRef);
  if ("cases" in all) return { cases: all.cases, unread: 0, why: "" };

  const found = new Map<number, TestCaseFull_Serialize>();
  let why = all.why;
  let next = 0;
  /** A case was read, or Azure DevOps said one is not there: it answers. */
  let answers = false;
  const worker = async () => {
    while (next < ids.length && wanted() && (answers || next < AT_ONCE)) {
      const id = ids[next++];
      const one = await read(org, [id], moduleRef, preconditionsRef);
      if ("cases" in one) {
        answers = true;
        for (const c of one.cases) found.set(c.id, c);
      } else {
        why = one.why;
        if (one.error?.kind === "NotFound") answers = true;
      }
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, worker));

  const cases = ids.flatMap((id) => found.get(id) ?? []);
  return { cases, unread: ids.length - cases.length, why };
}

/** Each listed case's Module. */
export async function readCaseModules(
  org: string,
  ids: number[],
  moduleRef: string,
  wanted: () => boolean,
): Promise<CaseModules> {
  const { cases, unread, why } = await readCases(org, ids, moduleRef, null, wanted);
  return { modules: cases.map((c): [number, string] => [c.id, c.module_value]), unread, why };
}
