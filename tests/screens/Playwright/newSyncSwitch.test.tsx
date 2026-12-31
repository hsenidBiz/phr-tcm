// The new repo's Sync and Export dialog across a switch: of environment, of
// project while preparing, and with the old repo the one shown.

import { clearMocks } from "@tauri-apps/api/mocks";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { PrepareResult } from "../../../src/bindings";
import { forgetEnvironmentData } from "../../../src/lib/environments";
import { clearPlaywrightExportRequest, requestPlaywrightExport } from "../../../src/lib/playwrightExport";
import Playwright from "../../../src/screens/Playwright/index";
import NewRepo, { openNewTabForTests } from "../../../src/screens/Playwright/NewRepo";
import NewSync from "../../../src/screens/Playwright/NewSync";
import { CLONE, mount } from "./newSyncFixtures";

afterEach(() => {
  clearPlaywrightExportRequest();
  openNewTabForTests("overview");
  clearMocks();
  localStorage.clear();
});

const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLElement;
const on = (el: HTMLElement) => el.getAttribute("aria-checked") === "true" || (el as HTMLInputElement).checked === true;

test("an environment switch takes the old rows away and says why Sync is closed", async () => {
  let why: string | null = null;
  const m = mount(<NewSync clone={CLONE} org="org" project="proj" />, { statesError: () => why });
  await screen.findByText("Add a shift");
  why = "Export and Sync run only in Automation. Switch to it first.";
  await act(async () => void (await forgetEnvironmentData(m.qc)));
  expect((await screen.findByRole("note", { name: "Why Sync is closed" })).textContent).toContain("run only in Automation");
  expect(screen.queryByText("Add a shift")).toBeNull();
});

test("a project switch during a Prepare leaves the new project's ticks and cards alone", async () => {
  openNewTabForTests("sync");
  let finish: (r: PrepareResult) => void = () => {};
  const busy: boolean[] = [];
  const repo = (project: string) => (
    <NewRepo clone={CLONE} env="" org="org" project={project} locked={false} onBusy={(b) => busy.push(b)} onNewRun={() => {}} onLasting={() => {}} />
  );
  const m = mount(repo("one"), { prepare: () => new Promise<PrepareResult>((r) => (finish = r)) });
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Prepare (1)" })).toHaveProperty("disabled", false));
  fireEvent.click(screen.getByRole("button", { name: "Prepare (1)" }));
  await waitFor(() => expect(m.of("pw_new_prepare")).toHaveLength(1));

  m.rerender(repo("two"));
  await screen.findByText("Add a shift");
  expect(busy[busy.length - 1]).toBe(false);
  fireEvent.click(box("Tick #13 Rename a shift"));
  await act(async () => finish({ cases: [{ case_id: 10, title: "Ten", update: false, prompt: "p", notes: [] }], record_error: null }));
  expect(screen.queryByRole("list", { name: "Prepared cases" })).toBeNull();
  expect(on(box("Tick #13 Rename a shift"))).toBe(true);
  expect(screen.getByRole("button", { name: "Prepare (1)" })).toBeTruthy();
});

test("with both folders saved and the old repo shown, the dialog is the new repo's", async () => {
  act(() => requestPlaywrightExport({ pbiId: 7, caseIds: [10] }));
  const m = mount(<Playwright org="org" project="proj" />, {
    settings: { playwright_clone: "C:\\old", playwright_shown: "Current" },
  });
  const dialog = await screen.findByRole("dialog");
  expect(await within(dialog).findByText("Add a shift")).toBeTruthy();
  expect(within(dialog).getByText(CLONE)).toBeTruthy();
  expect(m.of("pw_new_sync_states")[0].args).toMatchObject({ clone: CLONE, caseIds: [10] });
  expect(m.of("choose_playwright_folder")).toHaveLength(0);
});
