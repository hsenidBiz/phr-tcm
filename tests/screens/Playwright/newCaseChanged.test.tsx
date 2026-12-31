// "Case changed" in the new repo's Sync: what a failed or partial read of the
// case text leaves on screen, and how often Azure DevOps is asked.

import { emit } from "@tauri-apps/api/event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import NewSync from "../../../src/screens/Playwright/NewSync";
import { CLONE, mount, row, type Opts } from "./newSyncFixtures";

afterEach(() => {
  clearMocks();
  localStorage.clear();
});

const ui = <NewSync clone={CLONE} org="org" project="proj" />;
const show = (opts: Opts = {}) => mount(ui, opts);
const rowOf = (title: string) => screen.getByText(title).closest("tr") as HTMLElement;
const NOT_CHECKED = "Could not check whether the case changed";
const many = Array.from({ length: 300 }, (_, i) => row(100 + i));

test("a re-read that fails keeps the mark, and says which cases it could not check", async () => {
  let fail = false;
  const m = show({ rows: [row(1), row(2)], changed: [1], casesFail: () => fail });
  await screen.findByText("Case changed");
  expect(screen.queryByText(NOT_CHECKED)).toBeNull();
  fail = true;
  const before = m.of("test_cases_by_ids").length;
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(m.of("test_cases_by_ids").length).toBeGreaterThan(before));
  expect(await within(rowOf("Case 2")).findByText(NOT_CHECKED)).toBeTruthy();
  expect(within(rowOf("Case 1")).getByText("Case changed")).toBeTruthy();
  expect(within(rowOf("Case 1")).queryByText(NOT_CHECKED)).toBeNull();
});

test("a comparison that fails says the cases could not be checked", async () => {
  show({ rows: [row(1)], changesFail: true });
  expect(await screen.findByText(NOT_CHECKED)).toBeTruthy();
});

test("300 cases with one deleted: few reads, none on a second visit, one for a saved script", async () => {
  const m = show({ rows: many, gone: [250], changed: [101] });
  await within(await screen.findByRole("table")).findByText("Case changed");
  await within(rowOf("Case 250")).findByText(NOT_CHECKED);
  const reads = () => m.of("test_cases_by_ids");
  expect(reads().length).toBeLessThanOrEqual(20);
  expect(screen.getAllByText(NOT_CHECKED)).toHaveLength(1);

  const first = reads().length;
  m.unmount();
  m.show(ui);
  await screen.findByText("Case changed");
  await act(async () => void (await new Promise((r) => setTimeout(r, 50))));
  expect(reads().length).toBe(first);

  await act(async () => void (await emit("autorun-scripts-changed", { case_ids: [105] })));
  await waitFor(() => expect(reads().length).toBeGreaterThan(first));
  await act(async () => void (await new Promise((r) => setTimeout(r, 50))));
  expect(reads().slice(first).map((c) => c.args.ids)).toEqual([[105]]);
  expect(screen.getByText("Case changed")).toBeTruthy();

  // Refresh asks for everything again, the deleted one too.
  const again = reads().length;
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(reads().slice(again).some((c) => (c.args.ids as number[]).includes(250))).toBe(true));
  // Three hundred rows take a while when the whole suite is running.
}, 30_000);
