// The old repo's Sync: each case's state, Update out of date, Update ticked,
// what an updated case still needs in the repo, and Areas and accounts. Rust works out
// the states and does the write (tests/suite/pw_repo_sync.rs); here they are
// mocked commands. Every value is made up.

import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { ExportResult, SyncRow } from "../../../src/bindings";
import Sync, { NEEDS_REPO } from "../../../src/screens/Playwright/Sync";

afterEach(() => {
  clearMocks();
  localStorage.clear();
});

const CLONE = "C:\\clone";
const IN = { in_repo: true, repo_note: "in fixture.md and index.json" };
const OUT = { in_repo: false, repo_note: null };
const ROWS: SyncRow[] = [
  { case_id: 10, title: "Ten", state: { kind: "Current" }, exported_at: "2026-10-01T10:00:00Z", has_script: true, ...IN },
  { case_id: 11, title: "Eleven", state: { kind: "OutOfDate", why: "changed since the export: steps" }, exported_at: "2026-10-01T10:00:00Z", has_script: true, ...IN },
  { case_id: 12, title: "Twelve", state: { kind: "NotInRepo" }, exported_at: "2026-10-01T10:00:00Z", has_script: true, ...OUT },
  { case_id: 13, title: "Thirteen", state: { kind: "NeverExported" }, exported_at: null, has_script: true, ...OUT },
  { case_id: 14, title: "Fourteen", state: { kind: "OutOfDate", why: "its script is no longer in Auto Test" }, exported_at: "2026-10-01T10:00:00Z", has_script: false, ...IN },
  { case_id: 15, title: "Fifteen", state: { kind: "InRepoNotFromApp" }, exported_at: null, has_script: true, in_repo: true, repo_note: "in specs/fifteen.spec.ts" },
  { case_id: 18, title: "Eighteen", state: { kind: "NotInRepo" }, exported_at: "2026-10-01T10:00:00Z", has_script: true, ...IN },
  { case_id: 16, title: "Sixteen", state: { kind: "ExcludedInRepo" }, exported_at: null, has_script: true, in_repo: true, repo_note: "Excluded in the repo (in pc-cycle-setup.md)" },
];

const PREVIEW = {
  environment: "env1",
  clone_ok: true,
  clone_problem: null,
  user_keys: [],
  areas: [],
  accounts: [],
  map: {},
  suggested: {},
  cases: [],
};

type Call = { cmd: string; args: Record<string, unknown> };

function mount(opts: { statesError?: string; update?: (args: Record<string, unknown>) => ExportResult | Promise<never>; rows?: SyncRow[]; fields?: () => unknown } = {}) {
  const calls: Call[] = [];
  let rows = opts.rows ?? ROWS;
  mockIPC(
    (cmd, raw) => {
      const args = (raw ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args });
      if (cmd === "pw_sync_states") {
        if (opts.statesError) throw opts.statesError;
        return rows;
      }
      if (cmd === "list_test_case_fields") return opts.fields ? opts.fields() : [];
      if (cmd === "pw_export_preview") return PREVIEW;
      if (cmd === "pw_handoff") {
        const ids = args.cases as number[];
        return [{ seg: "sl/admin/pm", stem: "wizard", case_ids: ids, prompt: `finish ${ids.join(" ")}`, problem: null, already: [] }];
      }
      if (cmd === "pw_sync_update") {
        const cases = args.cases as number[];
        const r = opts.update?.(args) ?? {
          files: [],
          cases: cases.map((id) => [id, `case-${id}.spec.ts`]),
          user_keys: [],
          missing_navigation: [],
          sections: [],
          record_error: null,
          skipped: [],
        };
        rows = rows.map((row) => (cases.includes(row.case_id) ? { ...row, state: { kind: "Current" } } : row));
        return r;
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  let updated = 0;
  render(
    <QueryClientProvider client={qc}>
      <Sync clone={CLONE} org="org" project="proj" onUpdated={() => (updated += 1)} />
    </QueryClientProvider>,
  );
  return { calls, updated: () => updated };
}

const updates = (calls: Call[]) => calls.filter((c) => c.cmd === "pw_sync_update");

test("each case shows its state", async () => {
  mount();
  expect(await screen.findByText("Ten")).toBeTruthy();
  expect(screen.getByText(/every other section and file stay as they are/)).toBeTruthy();
  expect(document.body.textContent).not.toMatch(/nothing else in the repo/i);
  expect(screen.getByText("Current")).toBeTruthy();
  expect(screen.getAllByText("Out of date")).toHaveLength(2);
  expect(screen.getByText("changed since the export: steps")).toBeTruthy();
  expect(screen.getByText("its script is no longer in Auto Test")).toBeTruthy();
  // Each state is a badge in its tone.
  const tone = (text: string) => screen.getByText(text).closest("[class*='bg-']")?.className ?? "";
  expect(tone("Current")).toContain("text-success");
  expect(tone("Not in the repo")).toContain("text-info");
  expect(screen.getAllByText("Not in this repo")).toHaveLength(2);
  expect(screen.getAllByText("New tests go to the new repo.")).toHaveLength(2);
  expect(tone("In the repo (not from this app)")).toContain("text-info");
  expect(tone("Excluded in the repo")).toContain("text-muted");
  expect(screen.getByText("#10")).toBeTruthy();
  expect(screen.getByText("Not in the repo")).toBeTruthy();
  expect(screen.getByText("In the repo (not from this app)")).toBeTruthy();
  expect(screen.getByText("in specs/fifteen.spec.ts")).toBeTruthy();
  // When, in local time, not the raw UTC stamp.
  const local = new Date("2026-10-01T10:00:00Z").toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
  expect(screen.getAllByText(`exported ${local}`).length).toBe(5);
  expect(document.body.textContent).not.toContain("2026-10-01T10:00:00Z");
  // A case whose script is gone cannot be ticked, nor counted as updatable.
  const gone = screen.getByRole("checkbox", { name: "Tick #14 Fourteen" });
  expect(gone.hasAttribute("disabled") || gone.getAttribute("aria-disabled") === "true" || gone.hasAttribute("data-disabled")).toBe(true);
  expect(screen.getByRole("button", { name: "Update out of date (1)" })).toBeTruthy();
  expect((screen.getByRole("button", { name: "Update ticked (0)" }) as HTMLButtonElement).disabled).toBe(true);
});

test("Update out of date sends only the out-of-date cases and says what each still needs", async () => {
  const m = mount();
  fireEvent.click(await screen.findByRole("button", { name: "Update out of date (1)" }));
  await waitFor(() => expect(updates(m.calls)).toHaveLength(1));
  // Out of date cases are this app's own: nothing is sent to replace.
  expect(updates(m.calls)[0].args).toMatchObject({ clone: CLONE, org: "org", project: "proj", cases: [11], replace: [] });
  expect(await screen.findByText(`#11 → case-11.spec.ts: ${NEEDS_REPO}`)).toBeTruthy();
  expect(m.updated()).toBe(1);
  // Finish in the repo: the prompt for exactly what was written.
  expect(((await screen.findByLabelText("Prompt for sl/admin/pm/wizard")) as HTMLTextAreaElement).value).toBe("finish 11");
  expect(m.calls.find((c) => c.cmd === "pw_handoff")?.args).toMatchObject({ clone: CLONE, org: "org", project: "proj", cases: [11] });
  // The states are read again.
  await waitFor(() => expect(screen.getByRole("button", { name: "Update out of date (0)" })).toBeTruthy());
});

test("Update ticked sends the ticked cases", async () => {
  const m = mount();
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #18 Eighteen" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Tick #15 Fifteen" }));
  fireEvent.click(screen.getByRole("button", { name: "Update ticked (2)" }));
  await waitFor(() => expect(updates(m.calls)).toHaveLength(1));
  expect(updates(m.calls)[0].args.cases).toEqual([15, 18]);
  expect(updates(m.calls)[0].args.replace).toEqual([15, 18]);
  expect(await screen.findByText(`#18 → case-18.spec.ts: ${NEEDS_REPO}`)).toBeTruthy();
});

test("a refused update shows why and changes nothing", async () => {
  const m = mount({
    update: () => {
      throw "case 11 cannot be exported: latest run: Failed. Nothing was written.";
    },
  });
  fireEvent.click(await screen.findByRole("button", { name: "Update out of date (1)" }));
  expect(await screen.findByText(/latest run: Failed\. Nothing was written\./)).toBeTruthy();
  expect(m.updated()).toBe(0);
  expect(screen.queryByText(new RegExp(NEEDS_REPO))).toBeNull();
});

test("a script change anywhere reads the states again", async () => {
  const m = mount();
  await screen.findByText("Ten");
  const before = m.calls.filter((c) => c.cmd === "pw_sync_states").length;
  await emit("autorun-scripts-changed", { case_ids: [10] });
  await waitFor(() => expect(m.calls.filter((c) => c.cmd === "pw_sync_states").length).toBeGreaterThan(before));
});

test("a case in the repo not from this app is replaced only when ticked", async () => {
  const m = mount();
  // Update out of date never sends it.
  fireEvent.click(await screen.findByRole("button", { name: "Update out of date (1)" }));
  await waitFor(() => expect(updates(m.calls)).toHaveLength(1));
  expect(updates(m.calls)[0].args.cases).not.toContain(15);
  // Ticked, it goes as chosen to replace.
  fireEvent.click(await screen.findByRole("checkbox", { name: "Tick #15 Fifteen" }));
  fireEvent.click(screen.getByRole("button", { name: "Update ticked (1)" }));
  await waitFor(() => expect(updates(m.calls)).toHaveLength(2));
  expect(updates(m.calls)[1].args).toMatchObject({ cases: [15], replace: [15] });
});

test("a case the repo excludes has its own state and cannot be ticked", async () => {
  const m = mount();
  expect(await screen.findByText("Excluded in the repo")).toBeTruthy();
  expect(screen.getByText("Excluded in the repo (in pc-cycle-setup.md)")).toBeTruthy();
  const box = screen.getByRole("checkbox", { name: "Tick #16 Sixteen" });
  expect(box.hasAttribute("disabled") || box.getAttribute("aria-disabled") === "true" || box.hasAttribute("data-disabled")).toBe(true);
  fireEvent.click(box);
  expect((screen.getByRole("button", { name: "Update ticked (0)" }) as HTMLButtonElement).disabled).toBe(true);
  // Update out of date does not count it.
  expect(screen.getByRole("button", { name: "Update out of date (1)" })).toBeTruthy();
  expect(m.calls.some((c) => c.cmd === "pw_sync_update")).toBe(false);
});

test("a case that builds its own draft stays in TCM: said why, never ticked, never counted", async () => {
  const reason = "builds its own draft with TCM fixture `f1`; Playwright has no fixture mechanism - stays TCM-only";
  const m = mount({
    rows: [
      ...ROWS,
      { case_id: 17, title: "Seventeen", state: { kind: "NotExportable", reason }, exported_at: null, has_script: true, ...OUT },
    ],
  });
  expect(await screen.findByText("Seventeen")).toBeTruthy();
  expect(screen.getByText("Not exportable")).toBeTruthy();
  expect(screen.getByText(`Stays in TCM: ${reason}`)).toBeTruthy();
  const tone = screen.getByText("Not exportable").closest("[class*='bg-']")?.className ?? "";
  expect(tone).toContain("text-muted");
  const box = screen.getByRole("checkbox", { name: "Tick #17 Seventeen" });
  expect(box.hasAttribute("disabled") || box.getAttribute("aria-disabled") === "true" || box.hasAttribute("data-disabled")).toBe(true);
  expect((screen.getByRole("button", { name: "Update ticked (0)" }) as HTMLButtonElement).disabled).toBe(true);
  expect(m.calls.some((c) => c.cmd === "pw_sync_update")).toBe(false);
});

test("shows the export-environment refusal in place of the lists", async () => {
  const sentence =
    "Export and Sync run only in Automation, the Playwright export environment - switch to Automation on the AI Bridge tab first";
  mount({ statesError: sentence });
  const reason = await screen.findByRole("note", { name: "Why Sync is closed" });
  expect(reason).toHaveTextContent(sentence);
  // A reason, not a failure: no retry, no lists, no write buttons.
  expect(screen.queryByRole("button", { name: "Refresh" })).toBeNull();
  expect(screen.queryByRole("button", { name: /^Update out of date/ })).toBeNull();
  expect(screen.queryByRole("table")).toBeNull();
  expect(document.querySelector(".text-danger")).toBeNull();
});

test("any other failure to read the states is still shown as one", async () => {
  mount({ statesError: "The clone could not be read." });
  const msg = await screen.findByText("The clone could not be read.");
  expect(msg.className).toContain("text-danger");
});

/** A tick box that cannot be ticked. */
const off = (name: string) => {
  const box = screen.getByRole("checkbox", { name });
  return box.hasAttribute("disabled") || box.getAttribute("aria-disabled") === "true" || box.hasAttribute("data-disabled");
};

test("nothing new is added to the old repo", async () => {
  const m = mount();
  await screen.findByText("Ten");
  expect(screen.queryByRole("button", { name: /Add new/ })).toBeNull();
  expect(document.body.textContent).not.toContain("Add new");
  expect(document.body.textContent).not.toMatch(/[–—]/);
  // Never exported, and exported but since gone from the repo: neither is there to update.
  expect(off("Tick #13 Thirteen")).toBe(true);
  expect(off("Tick #12 Twelve")).toBe(true);
  // Gone from one of its places but still in the repo: it can be updated.
  expect(off("Tick #18 Eighteen")).toBe(false);
  expect(m.calls.some((c) => c.cmd === "pw_sync_add_new")).toBe(false);
});

test("Areas and accounts opens for the listed cases with a script that the repo has, and Save reads the states again", async () => {
  const m = mount();
  await screen.findByText("Ten");
  await waitFor(() => expect(screen.getByRole("button", { name: "Areas and accounts" })).not.toBeDisabled());
  fireEvent.click(screen.getByRole("button", { name: "Areas and accounts" }));
  expect(await screen.findByRole("dialog", { name: "Areas and accounts" })).toBeTruthy();
  await waitFor(() => expect(m.calls.find((c) => c.cmd === "pw_export_preview")).toBeTruthy());
  expect(m.calls.find((c) => c.cmd === "pw_export_preview")?.args.caseIds).toEqual([10, 11, 15, 18, 16]);
  const before = m.calls.filter((c) => c.cmd === "pw_sync_states").length;
  await waitFor(() => expect(screen.getByRole("button", { name: "Save" })).not.toBeDisabled());
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(m.calls.filter((c) => c.cmd === "pw_sync_states").length).toBeGreaterThan(before));
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

test("with no case in the repo there is nothing to place", async () => {
  mount({ rows: [ROWS[3]] });
  await screen.findByText("Thirteen");
  expect((screen.getByRole("button", { name: "Areas and accounts" }) as HTMLButtonElement).disabled).toBe(true);
});

const placing = () => screen.getByRole("button", { name: "Areas and accounts" }) as HTMLButtonElement;

test("Areas and accounts waits for the project's fields, which name the Module field", async () => {
  let answer = () => {};
  mount({ fields: () => new Promise((resolve) => (answer = () => resolve([]))) });
  await screen.findByText("Ten");
  expect(placing().disabled).toBe(true);
  answer();
  await waitFor(() => expect(placing().disabled).toBe(false));
});

test("fields that cannot be read do not keep Areas and accounts shut", async () => {
  mount({
    fields: () => {
      throw { kind: "Network", detail: "Azure DevOps could not be reached." };
    },
  });
  await screen.findByText("Ten");
  await waitFor(() => expect(placing().disabled).toBe(false));
});
