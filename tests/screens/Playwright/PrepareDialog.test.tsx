// Export to Playwright: the PBI's cases for the new repo, Prepare, the cards,
// and choosing the folder first. Rust is mocked.

import { clearMocks } from "@tauri-apps/api/mocks";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import PrepareDialog from "../../../src/screens/Playwright/PrepareDialog";
import { CLONE, mount, row, ROWS, type Opts } from "./newSyncFixtures";

const pick = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pick, save: vi.fn() }));

afterEach(() => {
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

const IDS = [10, 11, 12, 13, 14, 16, 18, 99];
const WITH_NONE = [...ROWS, row(99, { title: "", state: { kind: "NoScript" }, has_script: false, can_prepare: false })];

function show(opts: Opts = {}) {
  const closed = vi.fn();
  const m = mount(<PrepareDialog org="org" project="proj" pbiId={7} caseIds={IDS} onClose={closed} />, { rows: WITH_NONE, ...opts });
  return { ...m, closed };
}
const on = (name: string) => {
  const el = screen.getByRole("checkbox", { name }) as HTMLInputElement;
  return el.getAttribute("aria-checked") === "true" || el.checked === true;
};
const ready = async (n: number) => {
  await waitFor(() => expect(screen.getByRole("button", { name: `Prepare (${n})` })).toHaveProperty("disabled", false));
  return screen.getByRole("button", { name: `Prepare (${n})` });
};

test("lists the PBI's cases, ticked where they can be prepared and are not current", async () => {
  const m = show({ changed: [18] });
  expect(await screen.findByRole("heading", { name: "Export to Playwright" })).toBeTruthy();
  await screen.findByText("Add a shift");
  expect(m.of("pw_new_sync_states")[0].args).toMatchObject({ clone: CLONE, caseIds: IDS });
  await screen.findByText("Case changed");
  await ready(3);
  expect(on("Tick #10 Add a shift")).toBe(true);
  expect(on("Tick #11 Copy a shift")).toBe(true);
  expect(on("Tick #13 Rename a shift")).toBe(true);
  expect(on("Tick #12 Print a shift")).toBe(false);
  expect(on("Tick #14 Lock a shift")).toBe(false);
  expect(on("Tick #18 Edited shift")).toBe(false);
  expect(screen.getByText("Update its script in Auto Test first")).toBeTruthy();
  expect(screen.getByText("1 case without a script is not shown.")).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Copy prompt/ })).toBeNull();
  // The old repo is not asked for anything.
  expect(m.calls.some((c) => c.cmd.startsWith("pw_export_preview") || c.cmd === "pw_sync_states")).toBe(false);
});

test("an unticked case stays out, and Prepare shows a card per case with one Open folder", async () => {
  const m = show();
  await screen.findByText("Add a shift");
  fireEvent.click(screen.getByRole("checkbox", { name: "Tick #11 Copy a shift" }));
  fireEvent.click(await ready(3));
  const cards = await screen.findByRole("list", { name: "Prepared cases" });
  expect(m.of("pw_new_prepare")[0].args).toMatchObject({ caseIds: [10, 13, 18] });
  expect(within(cards).getAllByRole("listitem")).toHaveLength(3);
  expect(screen.getByText("Paste each prompt into Claude Code, opened in the new repo. One case at a time.")).toBeTruthy();
  fireEvent.click(within(cards).getByRole("button", { name: "Copy prompt for #10" }));
  await within(cards).findByRole("button", { name: "Copied the prompt for #10" });
  expect(m.copied).toEqual(["/qa-test-gen 10"]);
  expect(screen.getAllByRole("button", { name: "Open folder" })).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Open folder" }));
  await waitFor(() => expect(m.of("pw_new_open_handover")[0]?.args).toEqual({ clone: CLONE }));
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(m.closed).toHaveBeenCalled();
});

test("a record that could not be kept is a warning on the cards, and a folder that will not open says so", async () => {
  show({
    openError: "The folder could not be opened.",
    prepare: () => ({ cases: [{ case_id: 10, title: "Add a shift", update: false, prompt: "p", notes: [] }], record_error: "The files are written, but not noted." }),
  });
  await screen.findByText("Add a shift");
  fireEvent.click(await ready(4));
  expect(await screen.findByText("The files are written, but not noted.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Open folder" }));
  expect(await screen.findByText("The folder could not be opened.")).toBeTruthy();
});

test("with no new repo folder it says so and offers the picker; the old repo keeps it asking", async () => {
  let chosen = "";
  const m = show({ newClone: "", chosen: (path) => ({ playwright_new_clone: (chosen = path.includes("QADEV") ? path : "") }) });
  expect(await screen.findByText(/No folder for the new Playwright repo yet/)).toBeTruthy();
  expect(m.of("pw_new_sync_states")).toHaveLength(0);
  pick.mockResolvedValueOnce("D:\\old-clone");
  fireEvent.click(screen.getByRole("button", { name: "Choose folder" }));
  expect(await screen.findByText(/That folder was saved as the old repo/)).toBeTruthy();
  expect(m.of("choose_playwright_folder")[0].args).toEqual({ path: "D:\\old-clone" });
  pick.mockResolvedValueOnce("D:\\PHR-QADEV");
  fireEvent.click(screen.getByRole("button", { name: "Choose folder" }));
  expect(await screen.findByText("Add a shift")).toBeTruthy();
  expect(chosen).toBe("D:\\PHR-QADEV");
});

test("outside the export environment it says why, as Sync does", async () => {
  show({ statesError: () => "Export and Sync run only in Automation. Switch to it first." });
  expect((await screen.findByRole("note", { name: "Why Export is closed" })).textContent).toContain("run only in Automation");
  expect(screen.queryByRole("button", { name: /Prepare/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
});

test("a refused Prepare says why and keeps the list", async () => {
  show({ prepareError: "Case 10 could not be read from Azure DevOps." });
  await screen.findByText("Add a shift");
  fireEvent.click(await ready(4));
  expect(await screen.findByText("Case 10 could not be read from Azure DevOps.")).toBeTruthy();
  expect(screen.getByText("Add a shift")).toBeTruthy();
});
