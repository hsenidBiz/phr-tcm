// A script changed while neither Sync was open: both read again when they are
// next opened. One test, in its own file: the watch for it is set up once per
// app.

import { emit } from "@tauri-apps/api/event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import NewSync from "../../../src/screens/Playwright/NewSync";
import Sync from "../../../src/screens/Playwright/Sync";
import { CLONE, mount } from "./newSyncFixtures";

afterEach(() => {
  clearMocks();
  localStorage.clear();
});

test("a script changed while Sync was closed is read again when it opens, in both Syncs", async () => {
  const newSync = <NewSync clone={CLONE} org="org" project="proj" />;
  const oldSync = <Sync clone="C:\\old" org="org" project="proj" onUpdated={() => {}} />;
  const m = mount(newSync);
  await screen.findByText("Add a shift");
  m.unmount();
  const old = m.show(oldSync);
  await screen.findByText("No scripts in this project yet.");
  old.unmount();
  const reads = () => [m.of("pw_new_sync_states").length, m.of("pw_sync_states").length];
  expect(reads()).toEqual([1, 1]);
  // Both have stopped listening before the script changes.
  await act(async () => void (await new Promise((r) => setTimeout(r, 50))));

  await act(async () => void (await emit("autorun-scripts-changed", { case_ids: [10] })));
  expect(reads()).toEqual([1, 1]);

  m.show(newSync).unmount();
  await waitFor(() => expect(reads()[0]).toBe(2));
  m.show(oldSync);
  await waitFor(() => expect(reads()[1]).toBe(2));
});
