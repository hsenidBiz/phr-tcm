import { afterEach, expect, test } from "vitest";
import type { TestCase } from "../../src/bindings";
import { loadDraftQueue, saveDraftQueue } from "../../src/hooks/useQueue";
import { loadWatches, saveWatches, type WatchedFile } from "../../src/lib/fileSync";
import { dropStoppedWatches } from "../../src/lib/stoppedWatches";

afterEach(() => localStorage.clear());

const tc = (title: string): TestCase => ({
  title,
  steps: [{ action: "do", expected: "ok" }],
  tags: "",
  automation_status: "Not Automated",
  module_value: "",
  preconditions: "",
  update_id: null,
  comment: "",
});
const watch = (path: string, snapshot: TestCase[]): WatchedFile => ({ path, stamp: "s", snapshot });

const CLEARED = "C:\\work\\feature\\upload\\pbi-138110.json";
const OTHER = "C:\\elsewhere\\mine.json";

test("a stopped watch goes with the rows it owns; other watches and typed rows stay", () => {
  saveWatches("acme", 138110, [watch(CLEARED, [tc("A"), tc("B")]), watch(OTHER, [tc("C")])]);
  saveDraftQueue("acme", 138110, [tc("A"), tc("B"), tc("C"), tc("Typed by hand")]);
  dropStoppedWatches([CLEARED]);
  expect(loadWatches("acme", 138110).map((w) => w.path)).toEqual([OTHER]);
  expect(loadDraftQueue("acme", 138110).map((c) => c.title)).toEqual(["C", "Typed by hand"]);
});

test("the path matches however it is spelled, and every PBI's list is checked", () => {
  saveWatches("acme", 1, [watch(CLEARED, [tc("A")])]);
  saveDraftQueue("acme", 1, [tc("A")]);
  saveWatches("acme", 2, [watch(OTHER, [tc("Z")])]);
  saveDraftQueue("acme", 2, [tc("Z")]);
  saveWatches("acme", 3, [watch(CLEARED, [tc("Y")])]);
  saveDraftQueue("acme", 3, [tc("Y")]);
  dropStoppedWatches(["c:/work/FEATURE/upload/pbi-138110.json"]);
  expect(loadWatches("acme", 3)).toEqual([]);
  expect(loadDraftQueue("acme", 3)).toEqual([]);
  expect(loadWatches("acme", 1)).toEqual([]);
  expect(loadDraftQueue("acme", 1)).toEqual([]);
  expect(loadWatches("acme", 2)).toHaveLength(1);
  expect(loadDraftQueue("acme", 2).map((c) => c.title)).toEqual(["Z"]);
});

test("a row another surviving watch also holds stays", () => {
  saveWatches("acme", 5, [watch(CLEARED, [tc("Shared")]), watch(OTHER, [tc("Shared")])]);
  saveDraftQueue("acme", 5, [tc("Shared")]);
  dropStoppedWatches([OTHER]);
  expect(loadDraftQueue("acme", 5).map((c) => c.title)).toEqual(["Shared"]);
});

test("no paths changes nothing", () => {
  saveWatches("acme", 5, [watch(CLEARED, [tc("A")])]);
  saveDraftQueue("acme", 5, [tc("A")]);
  dropStoppedWatches([]);
  expect(loadWatches("acme", 5)).toHaveLength(1);
  expect(loadDraftQueue("acme", 5)).toHaveLength(1);
});
