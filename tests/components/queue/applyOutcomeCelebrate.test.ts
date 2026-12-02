import { QueryClient } from "@tanstack/react-query";
import { beforeEach, expect, test, vi } from "vitest";
import { applyOutcome } from "../../../src/components/queue/applyOutcome";
import { saveDraftQueue } from "../../../src/hooks/useQueue";
import type { TestCase } from "../../../src/bindings";

const celebrate = vi.hoisted(() => vi.fn());
vi.mock("../../../src/lib/celebrate", () => ({ celebrate, onCelebrate: () => () => {} }));
vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), warning: vi.fn(), error: vi.fn() } }));

const tc = (title: string): TestCase => ({
  title,
  steps: [{ action: "a", expected: "b" }],
  tags: "",
  automation_status: "Not Automated",
  module_value: "",
  preconditions: "",
  update_id: null,
  comment: "",
});

const run = (results: { index: number; action: string; id: number | null }[], skipped = 0, celebrate = true) => {
  const sent = [tc("A"), tc("B")];
  // The submitted queue is the persisted draft (nobody is looking at it).
  saveDraftQueue("org", 1, sent);
  applyOutcome(
    {
      qc: new QueryClient(),
      org: "org",
      project: "proj",
      setFailedRows: () => {},
      setUploadedIds: () => {},
    },
    { results: results as never, sent, sentFor: 1, skipped, prevQueue: sent, celebrate },
  );
};

beforeEach(() => celebrate.mockClear());

test("an upload where every case went up celebrates once", () => {
  run([
    { index: 0, action: "created", id: 11 },
    { index: 1, action: "updated", id: null },
  ]);
  expect(celebrate).toHaveBeenCalledTimes(1);
});

test("a partial upload does not celebrate", () => {
  run([
    { index: 0, action: "created", id: 11 },
    { index: 1, action: "failed", id: null },
  ]);
  expect(celebrate).not.toHaveBeenCalled();
});

test("a failed upload does not celebrate", () => {
  run([
    { index: 0, action: "failed", id: null },
    { index: 1, action: "failed", id: null },
  ]);
  expect(celebrate).not.toHaveBeenCalled();
});

test("an interrupted (unknown) result does not celebrate", () => {
  run([
    { index: 0, action: "created", id: 11 },
    { index: 1, action: "unknown", id: null },
  ]);
  expect(celebrate).not.toHaveBeenCalled();
});

test("nothing went up (every case already up to date) does not celebrate", () => {
  run([], 2);
  expect(celebrate).not.toHaveBeenCalled();
});

test("a hold Check (no celebrate flag) with only created results does not celebrate", () => {
  run([{ index: 0, action: "created", id: 11 }, { index: 1, action: "created", id: 12 }], 0, false);
  expect(celebrate).not.toHaveBeenCalled();
});
