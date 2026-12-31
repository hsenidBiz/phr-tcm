// The new repo's Sync and Export dialog: what carries over between projects
// and attempts, what is announced, and the folder the dialog writes to.

import { clearMocks } from "@tauri-apps/api/mocks";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { clearPlaywrightExportRequest, requestPlaywrightExport } from "../../../src/lib/playwrightExport";
import Playwright from "../../../src/screens/Playwright/index";
import NewRepo, { openNewTabForTests } from "../../../src/screens/Playwright/NewRepo";
import NewSync from "../../../src/screens/Playwright/NewSync";
import PreparedCards from "../../../src/screens/Playwright/PreparedCards";
import PrepareDialog from "../../../src/screens/Playwright/PrepareDialog";
import { CLONE, mount, row, ROWS, type Opts } from "./newSyncFixtures";

const pick = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pick, save: vi.fn() }));

afterEach(() => {
  clearPlaywrightExportRequest();
  openNewTabForTests("overview");
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

const sync = (opts: Opts = {}) => mount(<NewSync clone={CLONE} org="org" project="proj" />, opts);
const dialog = (opts: Opts = {}) => mount(<PrepareDialog org="org" project="proj" pbiId={7} caseIds={[10, 11]} onClose={() => {}} />, opts);
const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLElement;
const on = (el: HTMLElement) => el.getAttribute("aria-checked") === "true" || (el as HTMLInputElement).checked === true;
const off = (el: HTMLElement) => el.hasAttribute("disabled") || el.hasAttribute("data-disabled") || el.getAttribute("aria-disabled") === "true";
const prepareButton = async (n: number) => {
  await waitFor(() => expect(screen.getByRole("button", { name: `Prepare (${n})` })).toHaveProperty("disabled", false));
  return screen.getByRole("button", { name: `Prepare (${n})` });
};

test("another project starts the Sync tab afresh", async () => {
  openNewTabForTests("sync");
  const repo = (project: string) => (
    <NewRepo clone={CLONE} env="" org="org" project={project} locked={false} onBusy={() => {}} onNewRun={() => {}} onLasting={() => {}} />
  );
  const m = mount(repo("one"));
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  expect(screen.getByRole("button", { name: "Prepare (1)" })).toBeTruthy();
  m.rerender(repo("two"));
  await screen.findByText("Add a shift");
  expect(screen.getByRole("button", { name: "Prepare (0)" })).toBeTruthy();
});

test("another project starts the Export dialog afresh", async () => {
  act(() => requestPlaywrightExport({ pbiId: 7, caseIds: [10, 11] }));
  const m = mount(<Playwright org="org" project="one" />);
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  expect(on(box("Tick #10 Add a shift"))).toBe(false);
  m.rerender(<Playwright org="org" project="two" />);
  await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" });
  expect(on(box("Tick #10 Add a shift"))).toBe(true);
});

test("the Sync tab says it is busy while preparing", async () => {
  openNewTabForTests("sync");
  const busy: boolean[] = [];
  mount(<NewRepo clone={CLONE} env="" org="org" project="p" locked={false} onBusy={(b) => busy.push(b)} onNewRun={() => {}} onLasting={() => {}} />);
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  fireEvent.click(await prepareButton(1));
  await screen.findByRole("list", { name: "Prepared cases" });
  expect(busy).toContain(true);
  expect(busy[busy.length - 1]).toBe(false);
});

test("Prepare is announced, focus goes to the cards, and they stay when a later one fails", async () => {
  const opts: Opts = {};
  sync(opts);
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  fireEvent.click(await prepareButton(1));
  const heading = await screen.findByRole("heading", { name: "Prepared" });
  await waitFor(() => expect(document.activeElement).toBe(heading));
  expect(screen.getAllByRole("status").some((s) => s.textContent === "Prepared 1 case")).toBe(true);

  fireEvent.click(screen.getByRole("button", { name: "Copy prompt for #10" }));
  await waitFor(() => expect(screen.getAllByRole("status").some((s) => s.textContent === "Copied the prompt for #10")).toBe(true));

  opts.prepareError = "The hand-over files could not be written.";
  fireEvent.click(box("Tick #11 Copy a shift"));
  fireEvent.click(await prepareButton(1));
  expect((await screen.findByRole("alert")).textContent).toBe("The hand-over files could not be written.");
  expect(screen.getByRole("list", { name: "Prepared cases" })).toBeTruthy();
});

test("an untick survives the row being briefly not tickable", async () => {
  let rows = ROWS;
  const m = dialog({ rows: () => rows });
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #10 Add a shift" }));
  for (const can_prepare of [false, true]) {
    rows = ROWS.map((r) => (r.case_id === 10 ? { ...r, can_prepare } : r));
    await act(async () => void (await m.qc.invalidateQueries()));
    await waitFor(() => expect(off(box("Tick #10 Add a shift"))).toBe(!can_prepare));
  }
  expect(on(box("Tick #10 Add a shift"))).toBe(false);
});

test("settings that cannot be read are said in the dialog", async () => {
  dialog({ settingsFail: true });
  expect((await screen.findByRole("alert")).textContent).toBe("The settings could not be read. Close this and try again.");
});

test("the dialog shows its folder, and offers another beside a states error", async () => {
  let why: string | null = "That folder is not ready for a hand-over.";
  const m = dialog({ statesError: () => why });
  expect(await screen.findByText(CLONE)).toBeTruthy();
  expect((await screen.findByRole("alert")).textContent).toBe(why);
  why = null;
  pick.mockResolvedValueOnce("D:\\PHR-QADEV-2");
  fireEvent.click(screen.getByRole("button", { name: "Choose folder" }));
  expect(await screen.findByText("D:\\PHR-QADEV-2")).toBeTruthy();
  expect(await screen.findByText("Add a shift")).toBeTruthy();
  expect(m.of("choose_playwright_folder")).toHaveLength(1);
});

test("the folder is not changed while a run of the new repo is going", async () => {
  const m = dialog({ newClone: "", running: { run: 3, kind: "New", brief: false } });
  fireEvent.click(await screen.findByRole("button", { name: "Choose folder" }));
  expect(await screen.findByText("A run of the new repo is going. The folder can be changed when it ends.")).toBeTruthy();
  expect(m.of("choose_playwright_folder")).toHaveLength(0);
});

test("with nothing ticked the dialog says to tick one", async () => {
  dialog({ rows: [row(10), row(11)] });
  await screen.findByText("Case 10");
  fireEvent.click(box("Tick all"));
  expect(screen.getByText("Tick at least one case to prepare.")).toBeTruthy();
});

test("in the dialog the closed note is about Export", async () => {
  dialog({ statesError: () => "Export and Sync run only in Automation. Switch to it first." });
  expect(await screen.findByRole("note", { name: "Why Export is closed" })).toBeTruthy();
});

test("Prepare sends the project's Module and prerequisites fields", async () => {
  const m = dialog({
    fields: [
      { reference_name: "Custom.Module", name: "Module", type: "string" },
      { reference_name: "Custom.Prerequisites", name: "Prerequisites", type: "html" },
    ],
  });
  fireEvent.click(await prepareButton(2));
  await screen.findByRole("list", { name: "Prepared cases" });
  expect(m.of("pw_new_prepare")[0].args).toMatchObject({ moduleRef: "Custom.Module", preconditionsRef: "Custom.Prerequisites" });
});

test("a card shows its case's notes as warnings", async () => {
  mount(
    <PreparedCards
      clone={CLONE}
      result={{ cases: [{ case_id: 10, title: "Ten", update: false, prompt: "p", notes: ["Could not check the case."] } as never], record_error: null }}
    />,
  );
  const cards = screen.getByRole("list", { name: "Prepared cases" });
  expect(within(cards).getByText("Could not check the case.").className).toContain("text-warning");
});

test("the header's Refresh reads the new repo's states again", async () => {
  openNewTabForTests("sync");
  const m = mount(<Playwright org="org" project="p" />);
  await screen.findByText("Add a shift");
  const before = m.of("pw_new_sync_states").length;
  fireEvent.click(screen.getByRole("button", { name: "Refresh everything" }));
  await waitFor(() => expect(m.of("pw_new_sync_states").length).toBeGreaterThan(before));
});
