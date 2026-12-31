// Each listed case's Module, from Azure DevOps. All are asked for at once; one
// deleted case fails that whole read, so then they are read one by one and
// what comes back is kept.

import { commands, type AdoError } from "../../bindings";
import { describeAdoError } from "../../lib/ipc";

export type CaseModules = {
  /** The cases read, in the order asked for. */
  modules: [number, string][];
  /** How many could not be read, or were not asked for after giving up. */
  unread: number;
  /** What the last failed read said. */
  why: string;
};

/** How many cases are read at once, one by one. When none of the first this
 * many reads gets an answer, no more are asked for. */
const AT_ONCE = 4;

type Read = { modules: [number, string][] } | { error: AdoError | null; why: string };

async function read(org: string, ids: number[], moduleRef: string): Promise<Read> {
  try {
    const r = await commands.testCasesByIds(org, ids, moduleRef, null);
    if (r.status === "error") return { error: r.error, why: describeAdoError(r.error) };
    return { modules: r.data.map((c) => [c.id, c.module_value]) };
  } catch (e) {
    return { error: null, why: e instanceof Error ? e.message : String(e) };
  }
}

/** `wanted` says whether anyone still waits for the answer. */
export async function readCaseModules(
  org: string,
  ids: number[],
  moduleRef: string,
  wanted: () => boolean,
): Promise<CaseModules> {
  const all = await read(org, ids, moduleRef);
  if ("modules" in all) return { modules: all.modules, unread: 0, why: "" };

  const found = new Map<number, string>();
  let why = all.why;
  let next = 0;
  /** A case was read, or Azure DevOps said one is not there: it answers. */
  let answers = false;
  const worker = async () => {
    while (next < ids.length && wanted() && (answers || next < AT_ONCE)) {
      const id = ids[next++];
      const one = await read(org, [id], moduleRef);
      if ("modules" in one) {
        answers = true;
        for (const [at, module] of one.modules) found.set(at, module);
      } else {
        why = one.why;
        if (one.error?.kind === "NotFound") answers = true;
      }
    }
  };
  await Promise.all(Array.from({ length: AT_ONCE }, worker));

  const modules = ids.flatMap((id): [number, string][] => {
    const module = found.get(id);
    return module === undefined ? [] : [[id, module]];
  });
  return { modules, unread: ids.length - modules.length, why };
}
