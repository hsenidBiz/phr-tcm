// The new repo's Sync words and tick rules: pure.

import { expect, test } from "vitest";
import type { NewSyncState } from "../../../src/bindings";
import { inAll, stateLabel, stateTone, tickable } from "../../../src/screens/Playwright/newSyncRules";
import { row } from "./newSyncFixtures";

const STATES: NewSyncState[] = [
  { kind: "NotInRepo" },
  { kind: "HandedOver" },
  { kind: "UpToDate" },
  { kind: "ScriptChanged", why: "changed: steps" },
  { kind: "NotLinked" },
  { kind: "NoScript" },
];

test("every state has its own words and a tone", () => {
  expect(STATES.map(stateLabel)).toEqual([
    "Not in the repo",
    "Handed over",
    "Up to date",
    "Script changed",
    "Not linked to TCM",
    "No script",
  ]);
  for (const s of STATES) expect(stateTone(s)).toBeTruthy();
});

test("a row that cannot be prepared or whose case changed is not tickable", () => {
  const changed = new Set([2]);
  expect(tickable(row(1), changed)).toBe(true);
  expect(tickable(row(2), changed)).toBe(false);
  expect(tickable(row(3, { can_prepare: false }), changed)).toBe(false);
});

test("all leaves out Not linked and Up to date", () => {
  const ticked = STATES.filter((state) => inAll(row(1, { state }), new Set())).map((s) => s.kind);
  expect(ticked).toEqual(["NotInRepo", "HandedOver", "ScriptChanged", "NoScript"]);
  expect(inAll(row(1, { can_prepare: false }), new Set())).toBe(false);
  expect(inAll(row(1), new Set([1]))).toBe(false);
});
