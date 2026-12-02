// The environment's Seeder card and its Leftovers panel: absent while the
// module is not on, a key that goes in and never shows, a delete that
// measures first and asks, and no button label that ends in dots.

import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import EnvironmentsDialog from "../../../src/components/EnvironmentsDialog";
import { confirmText } from "../../../src/components/environments/SeederLeftovers";
import { resetModulesStore, setModulesForTest } from "../../../src/lib/modules";

vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));

const SIGN_IN = "Sign in to this environment in Auto Test first.";

beforeEach(() => {
  setModulesForTest(["db_access", "auto_run", "seeder"]);
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.clearAllMocks();
  localStorage.clear();
  resetModulesStore();
});

function env(hasKey: boolean) {
  return {
    id: "env-00000002",
    name: "QA",
    start_url: "https://qa.example.internal/hr/home",
    allowed_origins: [],
    db_id: "qa-read",
    test_environment: true,
    test_prefix: "QATEST",
    has_default_password: false,
    password_expiry_query: "",
    active_session_query: "",
    reset_expired_passwords: false,
    account_lookup: { table: "PeoplesHR.HS_SM_USER_ACCOUNT", username_column: "USRACC_USER_ID", password_column: "USRACC_PASSWORD" },
    seeder: { pms_address: "" },
    seeder_has_key: hasKey,
  };
}

const CYCLE = { id: 42, name: "QA-AUTO TCM Cycle abc123", status: "Open" };
const EMPTY_TRACE = { open_tags: [], leftovers: [], deletions: [] };

type Handlers = Record<string, (args: Record<string, unknown>) => unknown>;

function mount(handlers: Handlers = {}, hasKey = false) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args: a });
    if (handlers[cmd]) return handlers[cmd](a);
    if (cmd === "db_databases") return [];
    if (cmd === "env_list") return { active: "env-00000002", environments: [env(hasKey)] };
    if (cmd === "seeder_trace") return EMPTY_TRACE;
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <EnvironmentsDialog onClose={vi.fn()} />
    </QueryClientProvider>,
  );
  return { calls };
}

async function openEdit() {
  fireEvent.click(await screen.findByRole("button", { name: "Edit QA" }));
}

/** The card itself: the form has its own Set and Remove for the default password. */
async function card() {
  return within(await screen.findByRole("group", { name: "Seeder" }));
}

test("the card and the panel do not render while the module is not on", async () => {
  setModulesForTest(["db_access", "auto_run"]);
  const { calls } = mount();
  await openEdit();
  expect(await screen.findByLabelText("Name")).toBeInTheDocument();
  expect(screen.queryByText("Seeder")).not.toBeInTheDocument();
  expect(screen.queryByLabelText("PMS seeder key")).not.toBeInTheDocument();
  expect(screen.queryByText(/leftover/i)).not.toBeInTheDocument();
  expect(calls.some((c) => c.cmd.startsWith("seeder_"))).toBe(false);
});

test("a save leaves the seeder settings out while the card is hidden", async () => {
  setModulesForTest(["db_access", "auto_run"]);
  const { calls } = mount({ env_save: () => ({ active: "env-00000002", environments: [env(false)] }) });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Save environment" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "env_save")).toBe(true));
  const input = calls.find((c) => c.cmd === "env_save")!.args.env as Record<string, unknown>;
  expect("seeder" in input).toBe(false);
});

test("the key field is never pre-filled and is emptied the moment Set is pressed", async () => {
  const { calls } = mount({ env_set_seeder_key: () => null }, true);
  await openEdit();
  const field = (await screen.findByLabelText("PMS seeder key")) as HTMLInputElement;
  expect(field.value).toBe("");
  expect(field.type).toBe("password");
  expect((await card()).getByRole("button", { name: "Replace" })).toBeDisabled();
  fireEvent.change(field, { target: { value: "s3cret" } });
  fireEvent.click((await card()).getByRole("button", { name: "Replace" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "env_set_seeder_key")).toBe(true));
  expect(calls.find((c) => c.cmd === "env_set_seeder_key")!.args).toEqual({ id: "env-00000002", key: "s3cret" });
  await waitFor(() => expect((screen.getByLabelText("PMS seeder key") as HTMLInputElement).value).toBe(""));
  expect(document.body.innerHTML).not.toContain("s3cret");
});

test("Remove appears only while a key is saved and clears it", async () => {
  const { calls } = mount({ env_clear_seeder_key: () => null }, true);
  await openEdit();
  fireEvent.click((await card()).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "env_clear_seeder_key")).toBe(true));
});

test("with no key saved the button says Set and there is nothing to remove", async () => {
  mount({}, false);
  await openEdit();
  expect((await card()).getByRole("button", { name: "Set" })).toBeInTheDocument();
  expect((await card()).queryByRole("button", { name: "Remove" })).not.toBeInTheDocument();
});

test("the address placeholder shows the address derived from the website address", async () => {
  mount();
  await openEdit();
  const field = await screen.findByLabelText("PMS seeder address");
  expect(field).toHaveAttribute("placeholder", "https://qa.example.internal/hr/pmsv10/seeder");
  expect((field as HTMLInputElement).value).toBe("");
});

test("a typed address that is not saved switches the three buttons off", async () => {
  const { calls } = mount({ seeder_find_leftovers: () => [CYCLE] });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Find leftovers" }));
  const del = await screen.findByRole("button", { name: `Delete ${CYCLE.name}` });
  expect(del).toBeEnabled();
  fireEvent.change(await screen.findByLabelText("PMS seeder address"), { target: { value: "https://other.example.test/seeder" } });
  expect(await screen.findByText("Save the environment first.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Test connection" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Find leftovers" })).toBeDisabled();
  expect(screen.getByRole("button", { name: `Delete ${CYCLE.name}` })).toBeDisabled();
  // Nothing typed is ever sent to the commands.
  expect(JSON.stringify(calls.filter((c) => c.cmd.startsWith("seeder_")))).not.toContain("other.example");
});

test("a row without a number has no Delete", async () => {
  mount({ seeder_find_leftovers: () => [{ id: null, name: "No number", status: "Open" }] });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Find leftovers" }));
  expect(await screen.findByText("No number")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Delete No number" })).not.toBeInTheDocument();
});

test("after the sign-in sentence, Test connection can be pressed again", async () => {
  let n = 0;
  mount({
    seeder_test_connection: () => {
      n += 1;
      if (n === 1) throw SIGN_IN;
      return { up: true, prefix: "QA-AUTO ", version: "1.2", message: "up" };
    },
  });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Test connection" }));
  expect(await screen.findByText(SIGN_IN)).toBeInTheDocument();
  const again = screen.getByRole("button", { name: "Test connection" });
  expect(again).toBeEnabled();
  fireEvent.click(again);
  expect(await screen.findByRole("status")).toHaveTextContent("Up");
  expect(screen.queryByText(SIGN_IN)).not.toBeInTheDocument();
});

test("Test connection says the sign-in sentence when the command does", async () => {
  mount({
    seeder_test_connection: () => {
      throw SIGN_IN;
    },
  });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Test connection" }));
  expect(await screen.findByText(SIGN_IN)).toBeInTheDocument();
});

test("Test connection says Up with the prefix and version", async () => {
  mount({ seeder_test_connection: () => ({ up: true, prefix: "QA-AUTO ", version: "1.2", message: "The PMS seeder is up." }) });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Test connection" }));
  const line = await screen.findByRole("status");
  expect(line).toHaveTextContent("Up");
  expect(line).toHaveTextContent("QA-AUTO");
  expect(line).toHaveTextContent("1.2");
});

test("Delete runs the dry run, shows the row count, and only then deletes", async () => {
  const deleted: boolean[] = [];
  const { calls } = mount({
    seeder_find_leftovers: () => [CYCLE],
    seeder_delete_cycle: (a) => {
      deleted.push(a.dryRun as boolean);
      return { cycle_id: 42, name: CYCLE.name, dry_run: a.dryRun, total_rows: 17, tables: [] };
    },
  });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Find leftovers" }));
  fireEvent.click(await screen.findByRole("button", { name: `Delete ${CYCLE.name}` }));

  const dialog = await screen.findByRole("dialog", { name: "Delete a leftover cycle" });
  expect(deleted).toEqual([true]);
  expect(dialog).toHaveTextContent(confirmText(CYCLE.name, 17));
  expect(dialog).toHaveTextContent("can't be undone");
  expect(dialog).toHaveTextContent("17 rows");

  fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(deleted).toEqual([true, false]));
  expect(calls.filter((c) => c.cmd === "seeder_delete_cycle").every((c) => c.args.envId === "env-00000002" && c.args.cycleId === 42)).toBe(true);
  await waitFor(() => expect(screen.queryByRole("button", { name: `Delete ${CYCLE.name}` })).not.toBeInTheDocument());
});

test("Cancel in the confirm deletes nothing", async () => {
  const deleted: boolean[] = [];
  mount({
    seeder_find_leftovers: () => [CYCLE],
    seeder_delete_cycle: (a) => {
      deleted.push(a.dryRun as boolean);
      return { cycle_id: 42, name: CYCLE.name, dry_run: true, total_rows: 3, tables: [] };
    },
  });
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Find leftovers" }));
  fireEvent.click(await screen.findByRole("button", { name: `Delete ${CYCLE.name}` }));
  const dialog = await screen.findByRole("dialog", { name: "Delete a leftover cycle" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Delete a leftover cycle" })).not.toBeInTheDocument());
  expect(deleted).toEqual([true]);
});

test("the panel lists what was never cleaned up and the latest deletions", async () => {
  mount({
    seeder_trace: () => ({
      open_tags: [{ tag: "abc123", owner: "a case run", issued_ms: 1000, from_earlier_start: true }],
      leftovers: [{ cycle_id: 7, name: "QA-AUTO TCM Cycle zzz999", tag: "zzz999", reason: "The cycle would not go.", at_ms: 2000 }],
      deletions: [{ cycle_id: 3, name: "QA-AUTO TCM Cycle old111", total_rows: 5, at_ms: 3000, by: "you" }],
    }),
  });
  await openEdit();
  expect(await screen.findByText(/The cycle would not go\./)).toBeInTheDocument();
  expect(screen.getByText(/was never cleaned up/)).toBeInTheDocument();
  expect(screen.getByText(/QA-AUTO TCM Cycle old111 \(5 rows\) by you/)).toBeInTheDocument();
});

test("no button label on the card ends in dots", async () => {
  mount({ seeder_find_leftovers: () => [CYCLE] }, true);
  await openEdit();
  fireEvent.click(await screen.findByRole("button", { name: "Find leftovers" }));
  await screen.findByRole("button", { name: `Delete ${CYCLE.name}` });
  for (const b of screen.getAllByRole("button")) {
    const label = `${b.textContent ?? ""} ${b.getAttribute("aria-label") ?? ""}`.trim();
    expect(label, label).not.toMatch(/(…|\.\.\.)\s*$/);
  }
});
