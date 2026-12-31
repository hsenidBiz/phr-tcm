// The new repo's Sync: every case's state, the ticks and Prepare, the cards
// and prompts, and what it does when something fails. Rust is mocked.

import { emit } from "@tauri-apps/api/event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import NewSync from "../../../src/screens/Playwright/NewSync";
import { CLONE, mount, row, ROWS, type Opts } from "./newSyncFixtures";

afterEach(() => {
  clearMocks();
  localStorage.clear();
});

const show = (opts: Opts = {}) => mount(<NewSync clone={CLONE} org="org" project="proj" />, opts);
const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLElement;
const off = (el: HTMLElement) => el.hasAttribute("disabled") || el.hasAttribute("data-disabled") || el.getAttribute("aria-disabled") === "true";
const on = (el: HTMLElement) => el.getAttribute("aria-checked") === "true" || (el as HTMLInputElement).checked === true;
const rowOf = (title: string) => screen.getByText(title).closest("tr") as HTMLElement;

test("each case shows its state, notes and problem, with nothing ticked", async () => {
  const m = show({ changed: [18] });
  expect(await screen.findByText("Add a shift")).toBeTruthy();
  expect(m.of("pw_new_sync_states")[0].args).toMatchObject({ clone: CLONE, org: "org", project: "proj", caseIds: null });
  expect(within(rowOf("Add a shift")).getByText("Not in the repo")).toBeTruthy();
  expect(within(rowOf("Add a shift")).getByText("Publishes in step 6")).toBeTruthy();
  expect(within(rowOf("Copy a shift")).getByText("Handed over")).toBeTruthy();
  expect(within(rowOf("Print a shift")).getByText("Up to date")).toBeTruthy();
  expect(within(rowOf("Rename a shift")).getByText("Script changed")).toBeTruthy();
  expect(within(rowOf("Rename a shift")).getByText("changed: steps")).toBeTruthy();
  expect(within(rowOf("Lock a shift")).getByText("Not linked to TCM")).toBeTruthy();
  expect(within(rowOf("Old shift")).getByText("No script")).toBeTruthy();
  expect(within(rowOf("Broken shift")).getByText(/could not be read/)).toBeTruthy();
  expect(within(rowOf("Moved shift")).getByText(/gets no menu path/)).toBeTruthy();
  expect(off(box("Tick #16 Broken shift"))).toBe(true);
  expect(off(box("Tick #17 Moved shift"))).toBe(false);
  // Case changed, as Auto Test says it.
  expect(await within(rowOf("Edited shift")).findByText("Case changed")).toBeTruthy();
  expect(within(rowOf("Edited shift")).getByText("Update its script in Auto Test first")).toBeTruthy();
  expect(off(box("Tick #18 Edited shift"))).toBe(true);
  expect(screen.getByRole("button", { name: "Prepare (0)" })).toHaveProperty("disabled", true);
});

test("Tick all leaves out Not linked and Up to date, and unticking all clears", async () => {
  show({ changed: [18] });
  await screen.findByText("Add a shift");
  await within(rowOf("Edited shift")).findByText("Case changed");
  fireEvent.click(box("Tick all"));
  expect(screen.getByRole("button", { name: "Prepare (4)" })).toBeTruthy();
  expect(on(box("Tick #14 Lock a shift"))).toBe(false);
  expect(on(box("Tick #12 Print a shift"))).toBe(false);
  fireEvent.click(box("Tick #14 Lock a shift"));
  expect(screen.getByRole("button", { name: "Prepare (5)" })).toBeTruthy();
  fireEvent.click(box("Tick all"));
  expect(screen.getByRole("button", { name: "Prepare (0)" })).toBeTruthy();
});

test("Prepare sends the ticked cases, shows their cards and reads the states again", async () => {
  const m = show();
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  fireEvent.click(box("Tick #13 Rename a shift"));
  const before = m.of("pw_new_sync_states").length;
  await waitFor(() => expect(screen.getByRole("button", { name: "Prepare (2)" })).toHaveProperty("disabled", false));
  fireEvent.click(screen.getByRole("button", { name: "Prepare (2)" }));
  expect(await screen.findByText("Paste each prompt into Claude Code, opened in the new repo. One case at a time.")).toBeTruthy();
  expect(m.of("pw_new_prepare")[0].args).toMatchObject({ clone: CLONE, org: "org", project: "proj", caseIds: [10, 13] });
  await waitFor(() => expect(m.of("pw_new_sync_states").length).toBeGreaterThan(before));
  expect(screen.getByRole("button", { name: "Prepare (0)" })).toBeTruthy();
});

test("a row with a prompt copies it and says Copied", async () => {
  const m = show();
  fireEvent.click(await screen.findByRole("button", { name: "Copy prompt for #11" }));
  expect(await screen.findByRole("button", { name: "Copied the prompt for #11" })).toHaveProperty("textContent", "Copied");
  expect(m.copied).toEqual(["/qa-test-gen 11"]);
  expect(screen.queryByRole("button", { name: "Copy prompt for #10" })).toBeNull();
});

test("a failed copy says so and leaves the prompt to select", async () => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.reject(new Error("no")) } });
  show({ copyFails: true });
  fireEvent.click(await screen.findByRole("button", { name: "Copy prompt for #11" }));
  expect((await screen.findByRole("alert")).textContent).toContain("Could not copy the prompt.");
  expect((screen.getByRole("textbox", { name: "Prompt for #11" }) as HTMLTextAreaElement).value).toBe("/qa-test-gen 11");
});

test("a refused Prepare keeps the list and the ticks", async () => {
  show({ prepareError: "The hand-over files could not be written, so none was changed. Close whatever has one open and try again." });
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Prepare (1)" })).toHaveProperty("disabled", false));
  fireEvent.click(screen.getByRole("button", { name: "Prepare (1)" }));
  expect(await screen.findByText(/could not be written/)).toBeTruthy();
  expect(screen.getByText("Add a shift")).toBeTruthy();
  expect(on(box("Tick #10 Add a shift"))).toBe(true);
});

test("ticks survive a re-read; a row that is gone or no longer tickable loses its tick", async () => {
  let rows = ROWS;
  const m = show({ rows: () => rows });
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  fireEvent.click(box("Tick #13 Rename a shift"));
  fireEvent.click(box("Tick #17 Moved shift"));
  rows = ROWS.filter((r) => r.case_id !== 13).map((r) => (r.case_id === 17 ? { ...r, can_prepare: false } : r));
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(screen.queryByText("Rename a shift")).toBeNull());
  expect(screen.getByRole("button", { name: "Prepare (1)" })).toBeTruthy();
  // Back again: the old ticks do not come back with them.
  rows = ROWS;
  await act(async () => void (await m.qc.invalidateQueries()));
  await screen.findByText("Rename a shift");
  expect(screen.getByRole("button", { name: "Prepare (1)" })).toBeTruthy();
});

test("a failed re-read says why and keeps the list", async () => {
  let why: string | null = null;
  show({ statesError: () => why });
  await screen.findByText("Add a shift");
  why = "the Sync record could not be read: denied";
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  expect(await screen.findByText(why)).toBeTruthy();
  expect(screen.getByText("Add a shift")).toBeTruthy();
});

test("outside the export environment it says why and offers nothing", async () => {
  show({ statesError: () => "Export and Sync run only in Automation. Switch to it first." });
  expect((await screen.findByRole("note", { name: "Why Sync is closed" })).textContent).toContain("run only in Automation");
  expect(screen.queryByRole("button", { name: /Prepare/ })).toBeNull();
});

test("a script changed anywhere reads the states again", async () => {
  const m = show();
  await screen.findByText("Add a shift");
  const count = () => m.of("pw_new_sync_states").length;
  const before = count();
  await act(async () => void (await emit("autorun-scripts-changed", { case_ids: [10] })));
  await waitFor(() => expect(count()).toBeGreaterThan(before));
});

test("Case changed that cannot be read marks nothing and stops nothing", async () => {
  for (const opts of [{ changesFail: true }, { casesFail: true }]) {
    const view = show({ ...opts, changed: [18] });
    expect(await screen.findByText("Add a shift")).toBeTruthy();
    fireEvent.click(box("Tick #18 Edited shift"));
    await waitFor(() => expect(screen.getByRole("button", { name: "Prepare (1)" })).toHaveProperty("disabled", false));
    expect(screen.queryByText("Case changed")).toBeNull();
    view.unmount();
    clearMocks();
  }
});

test("no case yet says so", async () => {
  show({ rows: [] });
  expect(await screen.findByText("No scripts or hand-overs in this project yet.")).toBeTruthy();
});

test("hundreds of cases are all listed, tick and untick together, and are read once", async () => {
  const m = show({ rows: Array.from({ length: 300 }, (_, i) => row(100 + i)) });
  await screen.findByText("Case 399");
  // The header row and one per case.
  expect(screen.getAllByRole("row")).toHaveLength(301);
  fireEvent.click(box("Tick all"));
  expect(screen.getByRole("button", { name: "Prepare (300)" })).toBeTruthy();
  fireEvent.click(box("Tick #250 Case 250"));
  expect(screen.getByRole("button", { name: "Prepare (299)" })).toBeTruthy();
  fireEvent.click(box("Tick #250 Case 250"));
  fireEvent.click(box("Tick all"));
  expect(screen.getByRole("button", { name: "Prepare (0)" })).toBeTruthy();
  expect(m.of("pw_new_sync_states")).toHaveLength(1);
  // Three hundred rows take a while when the whole suite is running.
}, 30_000);
