// The demo's new-repo rows: every state is there to look at, and Prepare
// changes them in memory.

import { expect, test } from "vitest";
import { playwrightPatches } from "../../src/dev/demoPlaywright";

const demo = playwrightPatches({ getAppSettings: () => Promise.reject(new Error("not used")) });
const read = async (ids: number[] | null) => (await demo.pwNewSyncStates("c", "o", "p", ids)).data;

test("every state, a note, a problem and a prompt are shown, and Prepare hands a case over", async () => {
  const rows = await read(null);
  expect(new Set(rows.map((r) => r.state.kind))).toEqual(
    new Set(["NotInRepo", "HandedOver", "UpToDate", "ScriptChanged", "NotLinked", "NoScript"]),
  );
  expect(rows.some((r) => r.notes.length && r.can_prepare)).toBe(true);
  expect(rows.some((r) => r.problem && !r.can_prepare)).toBe(true);
  expect(rows.some((r) => r.prompt)).toBe(true);

  const done = (await demo.pwNewPrepare("c", "o", "p", [6101])).data;
  expect(done.cases.map((c) => c.case_id)).toEqual([6101]);
  const after = await read([6101]);
  expect(after[0]).toMatchObject({ state: { kind: "HandedOver" }, prompt: done.cases[0].prompt });
});

test("a case from the demo's Auto Test gets a row too", async () => {
  expect((await read([4242])).map((r) => r.case_id)).toEqual([4242]);
});
