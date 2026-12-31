// The new repo's Sync and Export dialog: the folder while preparing, when
// the case text is read afresh, and what "could not check" is said about.

import { clearMocks } from "@tauri-apps/api/mocks";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import Playwright from "../../../src/screens/Playwright/index";
import { openNewTabForTests } from "../../../src/screens/Playwright/NewRepo";
import NewSync from "../../../src/screens/Playwright/NewSync";
import PrepareDialog from "../../../src/screens/Playwright/PrepareDialog";
import { CLONE, mount, row } from "./newSyncFixtures";

afterEach(() => {
  openNewTabForTests("overview");
  clearMocks();
  localStorage.clear();
});

const NOT_CHECKED = "Could not check whether the case changed";
const sync = <NewSync clone={CLONE} org="org" project="proj" />;

test("the folder is not changed while Sync is preparing", async () => {
  openNewTabForTests("sync");
  mount(<Playwright org="org" project="proj" />, { prepare: () => new Promise(() => {}) });
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  const change = screen.getByRole("button", { name: "Change" });
  expect(change).toHaveProperty("disabled", false);
  await waitFor(() => expect(screen.getByRole("button", { name: "Prepare (1)" })).toHaveProperty("disabled", false));
  fireEvent.click(screen.getByRole("button", { name: "Prepare (1)" }));
  await waitFor(() => expect(change).toHaveProperty("disabled", true));
  expect(document.getElementById(change.getAttribute("aria-describedby") ?? "")?.textContent).toMatch(/folder, repo and environment/);
});

test("a refused Prepare reads the cases again, so a new mark shows", async () => {
  const changed: number[] = [];
  const m = mount(sync, { rows: [row(1)], changed, prepareError: "Case 1 changed since its script was written." });
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #1 Case 1" }));
  await waitFor(() => expect(m.of("auto_run_case_changes")).toHaveLength(1));
  changed.push(1);
  await waitFor(() => expect(screen.getByRole("button", { name: "Prepare (1)" })).toHaveProperty("disabled", false));
  fireEvent.click(screen.getByRole("button", { name: "Prepare (1)" }));
  expect(await screen.findByText("Case changed")).toBeTruthy();
  expect(m.of("test_cases_by_ids")).toHaveLength(2);
});

test("opening the Export dialog reads its cases afresh, once", async () => {
  const dialog = <PrepareDialog org="org" project="proj" pbiId={7} caseIds={[1]} onClose={() => {}} />;
  const m = mount(dialog, { rows: [row(1)] });
  await waitFor(() => expect(m.of("auto_run_case_changes")).toHaveLength(1));
  m.unmount();
  m.show(dialog);
  await waitFor(() => expect(m.of("test_cases_by_ids")).toHaveLength(2));
  await new Promise((r) => setTimeout(r, 50));
  expect(m.of("test_cases_by_ids")).toHaveLength(2);
});

test("with the project's fields unread, the list says once that no case could be checked", async () => {
  const m = mount(sync, { rows: [row(1), row(2)], fieldsFail: true });
  expect(await screen.findAllByText(/^Could not check whether these cases changed/)).toHaveLength(1);
  expect(screen.queryByText(NOT_CHECKED)).toBeNull();
  expect(m.of("test_cases_by_ids")).toHaveLength(0);
});

test("cases still being compared are not called unchecked between passes", async () => {
  let pass = 0;
  let seen = false;
  const watch = new MutationObserver(() => {
    if (document.body.textContent?.includes(NOT_CHECKED)) seen = true;
  });
  watch.observe(document.body, { childList: true, subtree: true, characterData: true });
  const m = mount(sync, {
    rows: [row(1)],
    compare: () => (++pass === 1 ? { changes: [], unread: [1], more: true } : { changes: [], unread: [], more: false }),
  });
  await waitFor(() => expect(m.of("auto_run_case_changes")).toHaveLength(2));
  await new Promise((r) => setTimeout(r, 50));
  watch.disconnect();
  expect(seen).toBe(false);
});
