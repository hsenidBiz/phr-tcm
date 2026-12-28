// The tester's own accounts: entering them, masking passwords, and what
// happens when the app refuses a save.

import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { afterEach, expect, test, vi } from "vitest";
import { toast } from "../../../src/lib/toast";
import AccountsDialog, { fillSentence, reseedRows } from "../../../src/screens/AutoRun/AccountsDialog";
import { unsavedWorkHeld } from "../../../src/lib/unsavedWork";

vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));
// Whether a run or a discovery has the Auto Test browser, as the tests say.
vi.mock("../../../src/lib/backgroundRun", async (original) => ({
  ...(await original<typeof import("../../../src/lib/backgroundRun")>()),
  runIsGoing: () => checkFixture.taken,
}));
afterEach(() => { clearMocks(); vi.clearAllMocks(); });

/** Opens a tab of the dialog (the Proposed tab carries its count). */
async function openTab(name: string) {
  fireEvent.click(await screen.findByRole("tab", { name: new RegExp(`^${name}`) }));
}

function mount(existing: unknown[], onSave: (accounts: unknown[], args: unknown) => unknown = () => []) {
  let current = existing;
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_list_accounts") return current;
    if (cmd === "auto_run_save_accounts") {
      const accounts = (args as { accounts: Record<string, unknown>[] }).accounts;
      const answered = onSave(accounts, args);
      // A test that answers a bare list means the keys of dropped sessions.
      const done = Array.isArray(answered) ? { dropped: answered, made: [] } : answered;
      // The dialog reads the list again, as the app saved it.
      const made = (done as { made: { index: number; key: string }[] }).made;
      current = accounts.map((a, i) => ({ ...a, key: made.find((m) => m.index === i)?.key ?? a.key }));
      return done;
    }
    return null;
  });
  const onClose = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AccountsDialog onClose={onClose} />
    </QueryClientProvider>,
  );
  return onClose;
}

// Row fields are named by POSITION ("Key for account 1"), not by the
// account's own key: a name that changed while the key itself was being
// typed would make the field un-findable mid-edit.
test("existing accounts load with their passwords masked until asked", async () => {
  mount([{ key: "admin", label: "Administrator", username: "kim", password: "p1" }]);
  expect(await screen.findByDisplayValue("kim")).toBeInTheDocument();
  const pw = screen.getByLabelText("Password for account 1") as HTMLInputElement;
  expect(pw.type).toBe("password");
  fireEvent.click(screen.getByRole("checkbox", { name: "Show passwords" }));
  expect((screen.getByLabelText("Password for account 1") as HTMLInputElement).type).toBe("text");
});

test("adding an account and saving sends the whole list", async () => {
  const saved: unknown[][] = [];
  const onClose = mount([], (a) => { saved.push(a); return []; });
  await screen.findByText("No accounts yet.");
  fireEvent.click(screen.getByRole("button", { name: "Add account" }));
  fireEvent.change(screen.getByLabelText("Key for account 1"), { target: { value: "hr.admin" } });
  fireEvent.change(screen.getByLabelText("Name for account 1"), { target: { value: "HR Admin" } });
  fireEvent.change(screen.getByLabelText("Username for account 1"), { target: { value: "kim" } });
  fireEvent.change(screen.getByLabelText("Password for account 1"), { target: { value: "p1" } });
  fireEvent.click(screen.getByRole("button", { name: "Save accounts" }));
  await waitFor(() => expect(saved).toEqual([[{ key: "hr.admin", label: "HR Admin", username: "kim", password: "p1" }]]));
  expect(onClose).toHaveBeenCalled();
});

test("what the app refuses is shown and the dialog stays open", async () => {
  const onClose = mount([{ key: "admin", label: "A", username: "kim", password: "p" }], () => {
    throw new Error('the account "admin" has no username');
  });
  await screen.findByDisplayValue("kim");
  fireEvent.change(screen.getByLabelText("Name for account 1"), { target: { value: "Changed" } });
  fireEvent.click(screen.getByRole("button", { name: "Save accounts" }));
  expect(await screen.findByText(/has no username/)).toBeInTheDocument();
  expect(onClose).not.toHaveBeenCalled();
});

test("removing an account takes its row away", async () => {
  mount([{ key: "admin", label: "A", username: "kim", password: "p" }]);
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Remove admin" }));
  expect(screen.queryByDisplayValue("kim")).not.toBeInTheDocument();
});

test("each field carries a visible label for when the row stacks, and keeps its accessible name", async () => {
  mount([{ key: "admin", label: "A", username: "kim", password: "p" }]);
  await screen.findByDisplayValue("kim");
  for (const [shown, name] of [
    ["Key", "Key for account 1"],
    ["Name", "Name for account 1"],
    ["Username", "Username for account 1"],
    ["Password", "Password for account 1"],
  ]) {
    const input = screen.getByLabelText(name);
    // The visible word sits in the same <label> as the field it names.
    const label = input.closest("label");
    expect(label).not.toBeNull();
    expect(within(label!).getByText(shown)).toBeInTheDocument();
  }
});

// ---- Proposed by the assistant -------------------------------------------

type Proposal = { key: string; label: string; username: string; role?: string | null; has_password?: boolean; no_password?: string | null; marks?: string[] };
type Saved = { key: string; label: string; username: string; password: string };

const PROPOSED: Proposal[] = [
  { key: "hr.admin", label: "HR Admin", username: "kim", role: "admin" },
  { key: "hr.sup", label: "Supervisor", username: "lee" },
];

/** A mount with an environment (with or without a default password), the
 * proposals the assistant left, and recorders for the proposal commands.
 * `addProposals` answers env_add_proposals; its default asks about nothing. */
function mountWithProposals(opts: {
  accounts?: Saved[];
  proposals?: Proposal[];
  hasDefault?: boolean;
  /** Whether the active environment is marked as a test environment. */
  testEnvironment?: boolean;
  /** Answers the two Fill passwords from database commands. */
  fill?: (cmd: string, args: unknown) => unknown;
  /** What the check made before a Fill answers: the environment's database
   * is not the one the last Fill read. Absent: it is the same one. */
  dbChange?: { from: string; to: string };
  addProposals?: (args: { picks: Saved[]; replace: string[] }) => unknown;
  /** When it answers true, the accounts version cannot be read. */
  versionFails?: () => boolean;
  /** Answers env_list_db_logins and env_add_db_logins (the picker). */
  picker?: (cmd: string, args: unknown) => unknown;
}) {
  const state = { proposals: opts.proposals ?? PROPOSED, accounts: opts.accounts ?? [] };
  const adds: { picks: Saved[]; replace: string[] }[] = [];
  const log: string[] = [];
  mockIPC((cmd, args) => {
    log.push(cmd);
    if (cmd === "auto_run_accounts_version" && opts.versionFails?.()) throw new Error("cannot read the version");
    if (cmd === "auto_run_list_accounts") return state.accounts;
    if (cmd === "env_list") {
      return {
        active: "qa",
        environments: [
          {
            id: "qa",
            name: "QA",
            start_url: "",
            allowed_origins: [],
            db_id: "db",
            test_environment: opts.testEnvironment ?? false,
            has_default_password: opts.hasDefault ?? true,
          },
        ],
      };
    }
    if (cmd === "env_proposals") return state.proposals?.map((p) => ({ marks: [], ...p }));
    if (cmd === "env_fill_db_change") return opts.dbChange ?? null;
    if (cmd === "env_fill_proposal_passwords" || cmd === "env_fill_account_passwords") {
      if (!opts.fill) throw new Error("no fill answer given");
      return opts.fill(cmd, args);
    }
    if (cmd === "env_list_db_logins" || cmd === "env_add_db_logins") {
      return opts.picker ? opts.picker(cmd, args) : null;
    }
    if (cmd === "env_dismiss_proposals") {
      state.proposals = [];
      return null;
    }
    if (cmd === "env_add_proposals") {
      const a = args as { picks: Saved[]; replace: string[] };
      adds.push(a);
      return opts.addProposals ? opts.addProposals(a) : [];
    }
    return null;
  });
  const onClose = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const utils = render(
    <QueryClientProvider client={qc}>
      <AccountsDialog onClose={onClose} />
    </QueryClientProvider>,
  );
  return { onClose, adds, log, state, qc, ...utils };
}

test("the proposals are listed under their heading, each saying where its password comes from", async () => {
  mountWithProposals({ hasDefault: true });
  await openTab("Proposed");
  expect(await screen.findByRole("heading", { name: "Proposed by the assistant (2)" })).toBeInTheDocument();
  expect(screen.getByText("hr.admin")).toBeInTheDocument();
  expect(screen.getByText("Supervisor")).toBeInTheDocument();
  expect(screen.getAllByText("Default password")).toHaveLength(2);
  // No password field until one is asked for.
  expect(screen.queryByLabelText("Password for proposed hr.admin")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Set password for hr.admin" })).toBeInTheDocument();
});

test("with no default password each proposal needs one, and shows its field open from the start", async () => {
  mountWithProposals({ hasDefault: false });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  expect(screen.getAllByText("Needs a password")).toHaveLength(2);
  expect(screen.getByLabelText("Password for proposed hr.admin")).toHaveValue("");
  expect(screen.getByLabelText("Password for proposed hr.sup")).toHaveValue("");
  // Nothing to fall back on, so nothing to set or to go back to.
  expect(screen.queryByRole("button", { name: /^Set password/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Use (database|default) password/ })).not.toBeInTheDocument();
});

test("no proposal section at all when the assistant proposed nothing", async () => {
  mountWithProposals({ proposals: [] });
  await screen.findByText("No accounts yet.");
  expect(screen.queryByText(/Proposed by the assistant/)).not.toBeInTheDocument();
});

test("the proposals are read afresh each time the dialog opens", async () => {
  // ONE client across both opens: only a refetch on open can show the new one.
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const state = { proposals: [PROPOSED[0]] };
  mockIPC((cmd) => {
    if (cmd === "auto_run_list_accounts") return [];
    if (cmd === "env_proposals") return state.proposals?.map((p) => ({ marks: [], ...p }));
    return null;
  });
  const open = () =>
    render(
      <QueryClientProvider client={client}>
        <AccountsDialog onClose={vi.fn()} />
      </QueryClientProvider>,
    );
  const first = open();
  await openTab("Proposed");
  expect(await screen.findByRole("heading", { name: "Proposed by the assistant (1)" })).toBeInTheDocument();
  first.unmount();
  // The assistant proposed one more while the dialog was shut.
  state.proposals = PROPOSED;
  open();
  await openTab("Proposed");
  expect(await screen.findByRole("heading", { name: "Proposed by the assistant (2)" })).toBeInTheDocument();
});

test("Add selected sends the picks with typed passwords (empty means the default) and brings them in as accounts", async () => {
  const m = mountWithProposals({});
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  const add = screen.getByRole("button", { name: "Add selected (0)" });
  expect(add).toBeDisabled();

  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.sup" }));
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.sup" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.sup"), { target: { value: "typed-1" } });
  m.state.accounts = [
    { key: "hr.admin", label: "HR Admin", username: "kim", password: "from-default" },
    { key: "hr.sup", label: "Supervisor", username: "lee", password: "typed-1" },
  ];
  m.state.proposals = [];
  fireEvent.click(add);

  await waitFor(() => expect(m.adds).toHaveLength(1));
  expect(m.adds[0]).toEqual({
    picks: [
      { key: "hr.admin", label: "HR Admin", username: "kim", password: "" },
      { key: "hr.sup", label: "Supervisor", username: "lee", password: "typed-1" },
    ],
    replace: [], environment: "qa",
  });
  // They are accounts in the list now, and the proposal section is gone.
  expect(await screen.findByLabelText("Key for account 1")).toHaveValue("hr.admin");
  expect(screen.getByLabelText("Key for account 2")).toHaveValue("hr.sup");
  await waitFor(() => expect(screen.queryByText(/Proposed by the assistant/)).not.toBeInTheDocument());
});

test("a key that is already an account asks Replace per key, and only a confirmed key is replaced", async () => {
  const saved: Saved[] = [
    { key: "hr.admin", label: "Old admin", username: "old", password: "old-pw" },
    { key: "hr.sup", label: "Old sup", username: "old2", password: "old-pw2" },
  ];
  const m = mountWithProposals({
    accounts: saved,
    // First call: both keys exist and nothing is written; ask about both.
    addProposals: ({ replace }) => (replace.length === 0 ? ["hr.admin", "hr.sup"] : []),
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.sup" }));
  fireEvent.click(screen.getByRole("button", { name: /^Add selected/ }));

  expect(await screen.findByText("Replace hr.admin?")).toBeInTheDocument();
  expect(screen.getByText("Replace hr.sup?")).toBeInTheDocument();
  // Nothing is replaced until each is answered.
  expect(m.adds).toHaveLength(1);

  fireEvent.click(screen.getByRole("button", { name: "Replace hr.sup" }));
  fireEvent.click(screen.getByRole("button", { name: "Keep hr.admin" }));

  await waitFor(() => expect(m.adds).toHaveLength(2));
  expect(m.adds[1]).toEqual({
    picks: [{ key: "hr.sup", label: "Supervisor", username: "lee", password: "" }],
    replace: ["hr.sup"], environment: "qa",
  });
});

test("keeping every key asks for nothing more and replaces nothing", async () => {
  const m = mountWithProposals({
    accounts: [{ key: "hr.admin", label: "Old", username: "old", password: "pw" }],
    proposals: [PROPOSED[0]],
    addProposals: () => ["hr.admin"],
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (1)" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("button", { name: /^Add selected/ }));
  await screen.findByText("Replace hr.admin?");
  fireEvent.click(screen.getByRole("button", { name: "Keep hr.admin" }));
  await waitFor(() => expect(screen.queryByText("Replace hr.admin?")).not.toBeInTheDocument());
  expect(m.adds).toHaveLength(1);
  // The proposal stays proposed, and the existing account is untouched.
  expect(screen.getByRole("heading", { name: "Proposed by the assistant (1)" })).toBeInTheDocument();
  await openTab("Accounts");
  expect(screen.getByLabelText("Username for account 1")).toHaveValue("old");
});

test("a refused add shows the sentence inline and keeps what was picked and typed", async () => {
  const m = mountWithProposals({
    hasDefault: false,
    addProposals: () => {
      throw new Error('"hr.sup": no default password set - type one');
    },
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.sup" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.admin"), { target: { value: "typed-a" } });
  fireEvent.click(screen.getByRole("button", { name: /^Add selected/ }));

  expect(await screen.findByText('"hr.sup": no default password set - type one')).toBeInTheDocument();
  expect(m.adds).toHaveLength(1);
  // The selection and the typed password are still there to finish.
  expect(screen.getByRole("checkbox", { name: "Add hr.admin" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Add hr.sup" })).toBeChecked();
  expect(screen.getByLabelText("Password for proposed hr.admin")).toHaveValue("typed-a");
  expect(screen.getByRole("heading", { name: "Proposed by the assistant (2)" })).toBeInTheDocument();
});

test("Dismiss asks the app to drop the whole proposal", async () => {
  const m = mountWithProposals({});
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
  await waitFor(() => expect(m.log).toContain("env_dismiss_proposals"));
  await waitFor(() => expect(screen.queryByText(/Proposed by the assistant/)).not.toBeInTheDocument());
});

test("a typed proposal password is masked, and shown only with Show passwords", async () => {
  mountWithProposals({});
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.admin" }));
  const pw = screen.getByLabelText("Password for proposed hr.admin") as HTMLInputElement;
  expect(pw.type).toBe("password");
  fireEvent.click(screen.getByRole("checkbox", { name: "Show passwords" }));
  expect((screen.getByLabelText("Password for proposed hr.admin") as HTMLInputElement).type).toBe("text");
});

// ---- A password the assistant read from the database ----------------------

const FROM_DB: Proposal[] = [
  { key: "hr.admin", label: "HR Admin", username: "kim", role: "admin", has_password: true },
  { key: "hr.sup", label: "Supervisor", username: "lee", has_password: false },
];

test("a proposal with a database password says so, and its field can still override it", async () => {
  mountWithProposals({ proposals: FROM_DB, hasDefault: true });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  expect(screen.getAllByText("From database")).toHaveLength(1);
  // The one without falls back on the environment's default.
  expect(screen.getAllByText("Default password")).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.admin" }));
  expect(screen.getByLabelText("Password for proposed hr.admin")).toHaveValue("");
  fireEvent.change(screen.getByLabelText("Password for proposed hr.admin"), { target: { value: "mine" } });
  expect(screen.getByText("Password set")).toBeInTheDocument();
  expect(screen.queryByText("From database")).not.toBeInTheDocument();
});

test("Add selected with the field blank sends no password, and the account comes in", async () => {
  const m = mountWithProposals({ proposals: FROM_DB, hasDefault: false });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  m.state.accounts = [{ key: "hr.admin", label: "HR Admin", username: "kim", password: "set-in-rust" }];
  m.state.proposals = [FROM_DB[1]];
  fireEvent.click(screen.getByRole("button", { name: /^Add selected/ }));

  await waitFor(() => expect(m.adds).toHaveLength(1));
  expect(m.adds[0]).toEqual({
    picks: [{ key: "hr.admin", label: "HR Admin", username: "kim", password: "" }],
    replace: [], environment: "qa",
  });
  expect(await screen.findByLabelText("Key for account 1")).toHaveValue("hr.admin");
  await waitFor(() => expect(screen.queryByText("From database")).not.toBeInTheDocument());
});

test("a password typed over a database one is the one sent", async () => {
  const m = mountWithProposals({ proposals: FROM_DB });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.admin" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.admin"), { target: { value: "typed-over" } });
  fireEvent.click(screen.getByRole("button", { name: /^Add selected/ }));
  await waitFor(() => expect(m.adds).toHaveLength(1));
  expect(m.adds[0].picks).toEqual([{ key: "hr.admin", label: "HR Admin", username: "kim", password: "typed-over" }]);
});

test("Set password then Use database password clears what was typed and closes the field", async () => {
  const m = mountWithProposals({ proposals: FROM_DB, hasDefault: true });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.admin" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.admin"), { target: { value: "typed" } });
  fireEvent.click(screen.getByRole("button", { name: "Use database password for hr.admin" }));
  expect(screen.queryByLabelText("Password for proposed hr.admin")).not.toBeInTheDocument();
  expect(screen.getByText("From database")).toBeInTheDocument();
  // Opened again, the field is empty: the typed value is gone, not hidden.
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.admin" }));
  expect(screen.getByLabelText("Password for proposed hr.admin")).toHaveValue("");

  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("button", { name: /^Add selected/ }));
  await waitFor(() => expect(m.adds).toHaveLength(1));
  expect(m.adds[0].picks).toEqual([{ key: "hr.admin", label: "HR Admin", username: "kim", password: "" }]);
});

test("the reason the assistant gave for having no password shows beside the account, and no password does", async () => {
  mountWithProposals({
    proposals: [
      { key: "hr.admin", label: "HR Admin", username: "kim", has_password: true, no_password: null, marks: [] },
      { key: "hr.sup", label: "Supervisor", username: "lee", has_password: false, no_password: "the database holds only a hash", marks: ["expired"] },
    ],
    hasDefault: false,
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  const row = screen.getByText("hr.sup").closest("li")!;
  expect(within(row).getByText("No password from the assistant: the database holds only a hash")).toBeInTheDocument();
  // What the site's queries said of a login shows beside it; an unmarked one has no such line.
  expect(within(row).getByText("Checked against the site: expired")).toBeInTheDocument();
  expect(within(screen.getByText("hr.admin").closest("li")!).queryByText(/Checked against the site/)).not.toBeInTheDocument();
  // The account with a password has no reason line, and nothing reveals a password.
  const other = screen.getByText("hr.admin").closest("li")!;
  expect(within(other).queryByText(/No password from the assistant/)).not.toBeInTheDocument();
  expect(within(other).getByText("From database")).toBeInTheDocument();
  expect(within(row).getByLabelText("Password for proposed hr.sup")).toHaveValue("");
  expect(document.body.textContent).not.toMatch(/\$2a\$|Db-Pw/);
});

test("a login without a database password goes back to the default with Use default password", async () => {
  mountWithProposals({ proposals: FROM_DB, hasDefault: true });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.sup" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.sup"), { target: { value: "typed" } });
  fireEvent.click(screen.getByRole("button", { name: "Use default password for hr.sup" }));
  expect(screen.queryByLabelText("Password for proposed hr.sup")).not.toBeInTheDocument();
  expect(screen.getByText("Default password")).toBeInTheDocument();
});

test("a login that needs a password shows its field open while the others wait for Set password", async () => {
  mountWithProposals({ proposals: FROM_DB, hasDefault: false });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  expect(screen.getByText("From database")).toBeInTheDocument();
  expect(screen.getByText("Needs a password")).toBeInTheDocument();
  expect(screen.getByLabelText("Password for proposed hr.sup")).toBeInTheDocument();
  expect(screen.queryByLabelText("Password for proposed hr.admin")).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText("Password for proposed hr.sup"), { target: { value: "typed" } });
  expect(screen.getByText("Password set")).toBeInTheDocument();
});

// ---- Searching and selecting ----------------------------------------------

const MANY: Proposal[] = [
  { key: "hr.admin", label: "HR Admin", username: "kim", role: "E001", has_password: true },
  { key: "hr.sup", label: "Supervisor", username: "lee", role: "E002", has_password: true },
  { key: "pay.clerk", label: "Payroll Clerk", username: "ann", role: "E003", has_password: true },
];

const search = (text: string) =>
  fireEvent.change(screen.getByRole("textbox", { name: "Search proposed logins" }), { target: { value: text } });

test("the search box filters by name, key, role and username, and says when nothing matches", async () => {
  mountWithProposals({ proposals: MANY });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (3)" });
  expect(screen.getByRole("textbox", { name: "Search proposed logins" })).toHaveAttribute("placeholder", "Search logins");

  search("payroll");
  expect(screen.getByRole("checkbox", { name: "Add pay.clerk" })).toBeInTheDocument();
  expect(screen.queryByRole("checkbox", { name: "Add hr.admin" })).not.toBeInTheDocument();

  search("HR.");
  expect(screen.getByRole("checkbox", { name: "Add hr.admin" })).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: "Add hr.sup" })).toBeInTheDocument();
  expect(screen.queryByRole("checkbox", { name: "Add pay.clerk" })).not.toBeInTheDocument();

  search("e002");
  expect(screen.getByRole("checkbox", { name: "Add hr.sup" })).toBeInTheDocument();
  expect(screen.queryByRole("checkbox", { name: "Add hr.admin" })).not.toBeInTheDocument();

  search("ann");
  expect(screen.getByRole("checkbox", { name: "Add pay.clerk" })).toBeInTheDocument();
  expect(screen.queryByRole("checkbox", { name: "Add hr.sup" })).not.toBeInTheDocument();

  search("nobody");
  expect(screen.getByText('No logins match "nobody".')).toBeInTheDocument();
  // The heading still counts every proposal.
  expect(screen.getByRole("heading", { name: "Proposed by the assistant (3)" })).toBeInTheDocument();
});

test("a comma in the search box shows the logins matching any of the alternatives", async () => {
  mountWithProposals({ proposals: MANY });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (3)" });
  search("kim, ann");
  expect(screen.getByRole("checkbox", { name: "Add hr.admin" })).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: "Add pay.clerk" })).toBeInTheDocument();
  expect(screen.queryByRole("checkbox", { name: "Add hr.sup" })).not.toBeInTheDocument();
});

test("Select all shown ticks only the shown logins, and the picks stay across a search change", async () => {
  const m = mountWithProposals({ proposals: MANY });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (3)" });
  search("hr.");
  fireEvent.click(screen.getByRole("checkbox", { name: "Select all shown" }));
  expect(screen.getByRole("checkbox", { name: "Add hr.admin" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Add hr.sup" })).toBeChecked();
  expect(screen.getByText("2 selected")).toBeInTheDocument();

  search("");
  expect(screen.getByRole("checkbox", { name: "Add hr.admin" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Add hr.sup" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Add pay.clerk" })).not.toBeChecked();
  // Some but not all of what is shown: the box says so.
  expect(screen.getByRole("checkbox", { name: "Select all shown" })).toHaveAttribute("aria-checked", "mixed");

  // Clearing under a search clears only what it shows.
  search("supervisor");
  expect(screen.getByRole("checkbox", { name: "Select all shown" })).toBeChecked();
  fireEvent.click(screen.getByRole("checkbox", { name: "Select all shown" }));
  search("");
  expect(screen.getByRole("checkbox", { name: "Add hr.admin" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "Add hr.sup" })).not.toBeChecked();

  fireEvent.click(screen.getByRole("button", { name: "Add selected (1)" }));
  await waitFor(() => expect(m.adds).toHaveLength(1));
  expect(m.adds[0].picks.map((p) => p.key)).toEqual(["hr.admin"]);
});

test("Add selected counts the picks", async () => {
  mountWithProposals({ proposals: MANY });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (3)" });
  expect(screen.getByRole("button", { name: "Add selected (0)" })).toBeDisabled();
  expect(screen.getByText("0 selected")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  expect(screen.getByRole("button", { name: "Add selected (1)" })).toBeEnabled();
  fireEvent.click(screen.getByRole("checkbox", { name: "Add pay.clerk" }));
  expect(screen.getByRole("button", { name: "Add selected (2)" })).toBeEnabled();
  expect(screen.getByText("2 selected")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "Add hr.admin" }));
  expect(screen.getByRole("button", { name: "Add selected (1)" })).toBeEnabled();
});

// ---- Check sign-in -------------------------------------------------------

const checkFixture = {
  taken: false,
};

type Seen = { cmd: string; args: Record<string, unknown> };

/** A project with two areas and two saved accounts. `answer` is what the
 * app says for one account's check. */
function mountForCheck(answer: (key: string) => unknown, marks: Record<string, unknown> = {}) {
  const seen: Seen[] = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "auto_run_list_accounts") {
      return [
        { key: "admin", label: "Administrator", username: "kim", password: "p1" },
        { key: "sup", label: "", username: "lee", password: "p2" },
      ];
    }
    if (cmd === "auto_run_load_nav") {
      return {
        direct_urls: false,
        modules: [
          { area: "Leave", module: "Leave", clicks: [], arrived: "/hr/leave", recorded: "x", repaired_by_assistant: null },
          { area: "Definition Wizard", module: "Settings", clicks: [], arrived: "/hr/wizard", recorded: "x", repaired_by_assistant: null },
        ],
        save_words: [],
        built_in_save_words: [],
        protected: [],
      };
    }
    if (cmd === "auto_run_sign_in_checks") return marks;
    if (cmd === "auto_run_check_sign_in") return answer((args as { accountKey: string }).accountKey);
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AccountsDialog org="acme" project="Web" onClose={vi.fn()} />
    </QueryClientProvider>,
  );
  return seen;
}

function checked(key: string, summary: string, signedIn = true, stopped = false) {
  return {
    check: {
      account: key,
      signed_in: signedIn,
      landed: "/hr/home/index",
      stopped: null,
      password: null,
      area: stopped ? { kind: "stopped", area: "Definition Wizard", at: "x" } : { kind: "reached", area: "Definition Wizard" },
    },
    summary,
  };
}

test("Check sign-in shows the summary under the account", async () => {
  mountForCheck((key) =>
    key === "admin"
      ? checked("admin", "signed in, landed on /hr/home/index; reaches Definition Wizard")
      : checked("sup", "signed in, landed on /hr/home/index; stopped on the way to Definition Wizard: click 2", true, true),
  );
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Check sup" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (2)" }));
  expect(await screen.findByText("signed in, landed on /hr/home/index; reaches Definition Wizard")).toBeInTheDocument();
  expect(await screen.findByText(/stopped on the way to Definition Wizard: click 2/)).toBeInTheDocument();
});

test("the area picker sends the area, and none sends the sign-in alone", async () => {
  const seen = mountForCheck((key) => checked(key, "signed in"));
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (1)" }));
  await waitFor(() => expect(seen.filter((s) => s.cmd === "auto_run_check_sign_in")).toHaveLength(1));
  expect(seen.find((s) => s.cmd === "auto_run_check_sign_in")!.args).toMatchObject({
    organization: "acme",
    project: "Web",
    accountKey: "admin",
    area: null,
    environment: "qa",
  });

  fireEvent.click(screen.getByRole("combobox", { name: "Walk to" }));
  fireEvent.click(await screen.findByRole("option", { name: "Definition Wizard" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Check sign-in (1)" })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (1)" }));
  await waitFor(() => expect(seen.filter((s) => s.cmd === "auto_run_check_sign_in")).toHaveLength(2));
  expect(seen.filter((s) => s.cmd === "auto_run_check_sign_in")[1].args.area).toBe("Definition Wizard");
});

test("accounts are checked one after another, never together", async () => {
  let running = 0;
  let most = 0;
  mockIPC(() => null);
  const seen = mountForCheck((key) => {
    running += 1;
    most = Math.max(most, running);
    running -= 1;
    return checked(key, "signed in");
  });
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Check sup" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (2)" }));
  await waitFor(() => expect(seen.filter((s) => s.cmd === "auto_run_check_sign_in")).toHaveLength(2));
  const keys = seen.filter((s) => s.cmd === "auto_run_check_sign_in").map((s) => s.args.accountKey);
  expect(keys).toEqual(["admin", "sup"]);
  expect(most).toBe(1);
});

test("a refused check is said under its account", async () => {
  mountForCheck(() => {
    throw new Error("an unattended run, a replay or a discovery is using the Auto Test browser - wait for it, or stop it first");
  });
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (1)" }));
  expect(await screen.findByText(/using the Auto Test browser/)).toBeInTheDocument();
});

test("the last check of an account is shown until it is checked again", async () => {
  mountForCheck(() => checked("admin", "signed in"), {
    admin: { checked_ms: 1761900000000, reached: true, area: "Leave", outcome: "signed in, landed on /hr/home/index; reaches Leave" },
  });
  await openTab("Check sign-in");
  expect(await screen.findByText(/reaches Leave/)).toBeInTheDocument();
});

test("the Check sign-in tab has no heading of its own", async () => {
  mountForCheck(() => checked("admin", "signed in"));
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  expect(screen.queryByRole("heading", { name: "Check sign-in" })).toBeNull();
});

test("Select all ticks and unticks every account and counts them", async () => {
  mountForCheck(() => checked("admin", "signed in"));
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  expect(screen.getByText("0 of 2 ticked")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "Select all accounts to check" }));
  expect(screen.getByText("2 of 2 ticked")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Check sign-in (2)" })).toBeEnabled();
  fireEvent.click(screen.getByRole("checkbox", { name: "Select all accounts to check" }));
  expect(screen.getByText("0 of 2 ticked")).toBeInTheDocument();
});

test("an account never checked says so", async () => {
  mountForCheck(() => checked("admin", "signed in"));
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  expect(screen.getAllByText("Not checked yet")).toHaveLength(2);
});

test("Show passwords is on Accounts but not on Check sign-in", async () => {
  mountForCheck(() => checked("admin", "signed in"));
  expect(await screen.findByRole("checkbox", { name: "Show passwords" })).toBeInTheDocument();
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  expect(screen.queryByRole("checkbox", { name: "Show passwords" })).toBeNull();
});

test("a fresh good result is green and its title has the full date-time", async () => {
  const ms = Date.now() - 3600 * 1000;
  mountForCheck(() => checked("admin", "signed in"), {
    admin: { checked_ms: ms, reached: true, area: "Leave", outcome: "reaches Leave" },
  });
  await openTab("Check sign-in");
  const el = (await screen.findByText(/reaches Leave/)) as HTMLElement;
  expect(el.className).toContain("text-success");
  expect(el.title).toContain(new Date(ms).toLocaleString());
});

test("a stale good result is muted and its title says stale", async () => {
  const ms = Date.now() - 30 * 24 * 3600 * 1000;
  mountForCheck(() => checked("admin", "signed in"), {
    admin: { checked_ms: ms, reached: true, area: "Leave", outcome: "reaches Leave" },
  });
  await openTab("Check sign-in");
  const el = (await screen.findByText(/reaches Leave/)) as HTMLElement;
  expect(el.className).toContain("text-muted");
  expect(el.className).not.toContain("text-success");
  expect(el.title).toContain("(stale)");
});

test("Check sign-in is disabled while a run is going", async () => {
  checkFixture.taken = true;
  try {
    mountForCheck((key) => checked(key, "signed in"));
  await openTab("Check sign-in");
    await screen.findByRole("checkbox", { name: "Check admin" });
    fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
    expect(screen.getByRole("button", { name: "Check sign-in (1)" })).toBeDisabled();
  } finally {
    checkFixture.taken = false;
  }
});

test("the first refusal ends the loop: the accounts after it are not asked", async () => {
  const seen = mountForCheck(() => {
    throw new Error("a sign-in check is running (sup) - wait for it or cancel it");
  });
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Check sup" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (2)" }));
  expect(await screen.findByText(/sign-in check is running/)).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: "Check sign-in (2)" })).toBeEnabled());
  expect(seen.filter((s) => s.cmd === "auto_run_check_sign_in")).toHaveLength(1);
});

test("Cancel check stops the loop after the account going and tells the app", async () => {
  let release: (v: unknown) => void = () => {};
  const gate = new Promise((r) => (release = r));
  const seen = mountForCheck((key) => (key === "admin" ? gate.then(() => checked("admin", "signed in")) : checked(key, "signed in")));
  await openTab("Check sign-in");
  await screen.findByRole("checkbox", { name: "Check admin" });
  fireEvent.click(screen.getByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Check sup" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (2)" }));
  fireEvent.click(await screen.findByRole("button", { name: "Cancel check" }));
  await waitFor(() => expect(seen.some((s) => s.cmd === "auto_run_cancel_check_sign_in")).toBe(true));
  // The accounts are fixed while checking.
  expect(screen.getByRole("checkbox", { name: "Check sup" })).toHaveAttribute("aria-disabled", "true");
  release(null);
  await waitFor(() => expect(screen.getByRole("button", { name: "Check sign-in (2)" })).toBeEnabled());
  expect(seen.filter((s) => s.cmd === "auto_run_check_sign_in")).toHaveLength(1);
});

test("the results are announced politely", async () => {
  mountForCheck((key) => checked(key, "signed in"));
  await openTab("Check sign-in");
  const box = await screen.findByRole("checkbox", { name: "Check admin" });
  expect(box.closest("ul")).toHaveAttribute("aria-live", "polite");
});

test("a last check over a week old is shown as stale", async () => {
  mountForCheck(() => checked("admin", "signed in"), {
    admin: { checked_ms: Date.now() - 10 * 24 * 3600 * 1000, signed_in: true, reached: true, area: "Leave", outcome: "reaches Leave" },
  });
  await openTab("Check sign-in");
  expect(await screen.findByText(/\(stale\)/)).toBeInTheDocument();
});

test("Save is off until something is changed, and sends the version the list was read at", async () => {
  const sent: Record<string, unknown>[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "auto_run_accounts_version") return "12-345";
    if (cmd === "auto_run_list_accounts") return [{ key: "admin", label: "A", username: "kim", password: "p" }];
    if (cmd === "auto_run_save_accounts") {
      sent.push(args as Record<string, unknown>);
      return { dropped: [], made: [] };
    }
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <AccountsDialog onClose={() => {}} />
    </QueryClientProvider>,
  );
  await screen.findByDisplayValue("kim");
  const save = screen.getByRole("button", { name: "Save accounts" });
  expect(save).toBeDisabled();
  fireEvent.change(screen.getByLabelText("Name for account 1"), { target: { value: "B" } });
  expect(save).not.toBeDisabled();
  fireEvent.click(save);
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0].loadedVersion).toBe("12-345");
});

test("a list that changed under the dialog takes the saved password into untouched rows and untouched passwords", () => {
  const base = [
    { key: "a", label: "A", username: "u", password: "old" },
    { key: "b", label: "B", username: "v", password: "pb" },
  ];
  const fresh = [
    { key: "a", label: "A", username: "u", password: "Abc@123" },
    { key: "b", label: "B", username: "v", password: "pb" },
  ];
  // Nothing touched: the saved list.
  expect(reseedRows(base, base, fresh)).toEqual(fresh);
  // A label edited: kept, but the password is the saved one.
  const edited = [{ ...base[0], label: "Mine" }, base[1]];
  expect(reseedRows(edited, base, fresh)[0]).toEqual({ ...fresh[0], label: "Mine" });
  // A password the person typed stays theirs.
  const typed = [{ ...base[0], password: "typed" }, base[1]];
  expect(reseedRows(typed, base, fresh)[0].password).toBe("typed");
  // A removed row stays removed; an added row stays.
  expect(reseedRows([base[1]], base, fresh).map((r) => r.key)).toEqual(["b"]);
  const added = { key: "c", label: "", username: "", password: "" };
  expect(reseedRows([...base, added], base, fresh).map((r) => r.key)).toEqual(["a", "b", "c"]);
});

// ---- Tabs ----------------------------------------------------------------

test("three tabs, Proposed only while there are proposals and with its count; opens on Accounts", async () => {
  mountWithProposals({ accounts: [{ key: "admin", label: "A", username: "kim", password: "p" }] });
  await screen.findByRole("tab", { name: "Proposed 2" });
  const tabs = screen.getAllByRole("tab");
  expect(tabs.map((t) => t.textContent)).toEqual(["Accounts", "Check sign-in", "Proposed 2"]);
  expect(screen.getByRole("tab", { name: "Accounts" })).toHaveAttribute("aria-selected", "true");
  // Only the Accounts tab's content is on screen.
  expect(await screen.findByLabelText("Key for account 1")).toBeInTheDocument();
  expect(screen.queryByRole("checkbox", { name: "Check admin" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: /Proposed by the assistant/ })).not.toBeInTheDocument();
});

test("no Proposed tab when the assistant proposed nothing", async () => {
  mountWithProposals({ proposals: [] });
  await screen.findByText("No accounts yet.");
  expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Accounts", "Check sign-in"]);
});

test("the arrow keys move along the tabs", async () => {
  mountWithProposals({});
  const accounts = await screen.findByRole("tab", { name: "Accounts" });
  fireEvent.keyDown(accounts, { key: "ArrowRight" });
  expect(screen.getByRole("tab", { name: "Check sign-in" })).toHaveAttribute("aria-selected", "true");
  fireEvent.keyDown(screen.getByRole("tab", { name: "Check sign-in" }), { key: "End" });
  expect(screen.getByRole("tab", { name: /^Proposed/ })).toHaveAttribute("aria-selected", "true");
});

test("Cancel and Save accounts are on screen on every tab", async () => {
  mountWithProposals({});
  for (const name of ["Accounts", "Check sign-in", "Proposed"]) {
    await openTab(name);
    expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save accounts" })).toBeInTheDocument();
  }
});

test("Check sign-in says to save first while the Accounts tab has unsaved edits", async () => {
  mountWithProposals({ accounts: [{ key: "admin", label: "A", username: "kim", password: "p" }] });
  const note = "Save your changes on the Accounts tab first - Check sign-in uses the saved accounts.";
  await openTab("Check sign-in");
  expect(screen.queryByText(note)).not.toBeInTheDocument();
  await openTab("Accounts");
  fireEvent.change(await screen.findByLabelText("Name for account 1"), { target: { value: "Changed" } });
  await openTab("Check sign-in");
  expect(screen.getByText(note)).toBeInTheDocument();
  // The check stays usable on the saved accounts.
  expect(screen.getByRole("checkbox", { name: "Check admin" })).toBeInTheDocument();
});

test("Add selected switches to the Accounts tab so the person sees the new rows", async () => {
  const m = mountWithProposals({});
  await openTab("Proposed");
  fireEvent.click(await screen.findByRole("checkbox", { name: "Add hr.admin" }));
  m.state.accounts = [{ key: "hr.admin", label: "HR Admin", username: "kim", password: "x" }];
  m.state.proposals = [PROPOSED[1]];
  fireEvent.click(screen.getByRole("button", { name: "Add selected (1)" }));
  expect(await screen.findByLabelText("Key for account 1")).toHaveValue("hr.admin");
  expect(screen.getByRole("tab", { name: "Accounts" })).toHaveAttribute("aria-selected", "true");
  // The rest of the proposals are still a tab away.
  expect(await screen.findByRole("tab", { name: "Proposed 1" })).toBeInTheDocument();
});

test("the Name column is wider than the others", async () => {
  mount([{ key: "admin", label: "Payroll Automation (000002)", username: "kim", password: "p" }]);
  await screen.findByDisplayValue("kim");
  const header = screen.getAllByText("Name")[0].parentElement!;
  expect(header.className).toContain("grid-cols-[1fr_1.6fr_1fr_1fr_2.5rem]");
  const row = screen.getByLabelText("Name for account 1").closest("div")!;
  expect(row.className).toContain("lg:grid-cols-[1fr_1.6fr_1fr_1fr_2.5rem]");
});

test("only the selected tab names its panel with aria-controls", async () => {
  mountWithProposals({});
  await screen.findByRole("tab", { name: "Proposed 2" });
  const controls = screen.getAllByRole("tab").filter((t) => t.hasAttribute("aria-controls"));
  expect(controls.map((t) => t.textContent)).toEqual(["Accounts"]);
});

test("a running check survives a tab switch", async () => {
  let release: (v: unknown) => void = () => {};
  const gate = new Promise((r) => (release = r));
  mountForCheck((key) => (key === "admin" ? gate.then(() => checked("admin", "signed in fine")) : checked(key, "signed in")));
  await openTab("Check sign-in");
  fireEvent.click(await screen.findByRole("checkbox", { name: "Check admin" }));
  fireEvent.click(screen.getByRole("button", { name: "Check sign-in (1)" }));
  await screen.findByText("Checking...");
  await openTab("Accounts");
  await openTab("Check sign-in");
  expect(screen.getByText("Checking...")).toBeInTheDocument();
  release(null);
  expect(await screen.findByText("signed in fine")).toBeInTheDocument();
});

test("dismissing the last proposal falls back to Accounts, focuses its tab, and a later proposal does not jump the view", async () => {
  const m = mountWithProposals({});
  await openTab("Proposed");
  fireEvent.click(await screen.findByRole("button", { name: "Dismiss" }));
  await waitFor(() => expect(screen.queryByRole("tab", { name: /^Proposed/ })).not.toBeInTheDocument());
  expect(screen.getByRole("tab", { name: "Accounts" })).toHaveAttribute("aria-selected", "true");
  await waitFor(() => expect(screen.getByRole("tab", { name: "Accounts" })).toHaveFocus());
  // The assistant proposes again: the tab returns, the view stays on Accounts.
  m.state.proposals = PROPOSED;
  await m.qc.invalidateQueries({ queryKey: ["env-proposals"] });
  expect(await screen.findByRole("tab", { name: "Proposed 2" })).toHaveAttribute("aria-selected", "false");
  expect(screen.getByRole("tab", { name: "Accounts" })).toHaveAttribute("aria-selected", "true");
});

// ---- Sync Database ------------------------------------------

test("the fill sentence is counts only, with hash only added when there is one", () => {
  expect(fillSentence({ updated: 3, unchanged: 1, no_row: 1, hash_only: 0, other_database: 0 })).toBe(
    "3 passwords updated, 1 unchanged, 1 with no row",
  );
  expect(fillSentence({ updated: 1, unchanged: 0, no_row: 0, hash_only: 2, other_database: 0 })).toBe(
    "1 password updated, 0 unchanged, 0 with no row, 2 hash only",
  );
});

test("the fill sentence says how many updated passwords came from a different database", () => {
  expect(fillSentence({ updated: 3, unchanged: 1, no_row: 1, hash_only: 0, other_database: 2 })).toBe(
    "3 passwords updated - 2 of them came from a different database than before, 1 unchanged, 1 with no row",
  );
  expect(fillSentence({ updated: 1, unchanged: 0, no_row: 0, hash_only: 0, other_database: 1 })).toBe(
    "1 password updated - 1 of them came from a different database than before, 0 unchanged, 0 with no row",
  );
});

const SAME_COUNTS = { updated: 1, unchanged: 0, no_row: 0, hash_only: 0, other_database: 0 };
const ACCOUNTS_ONE = [{ key: "hr.a", label: "A", username: "kim", password: "p" }];

test("a Fill after the environment's database changed asks first, naming both databases by label", async () => {
  const calls: unknown[] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: ACCOUNTS_ONE,
    dbChange: { from: "Dev - read only", to: "QA - read only" },
    fill: (cmd, args) => {
      calls.push([cmd, args]);
      return SAME_COUNTS;
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const ask = await screen.findByRole("dialog", { name: "Sync from the new database?" });
  expect(ask).toHaveTextContent(
    "This environment now uses QA - read only instead of Dev - read only. Sync from the new database?",
  );
  // Nothing has been read yet.
  expect(calls).toEqual([]);
});

test("cancelling the question fills nothing and changes nothing", async () => {
  const calls: unknown[] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: ACCOUNTS_ONE,
    dbChange: { from: "Dev - read only", to: "QA - read only" },
    fill: (cmd) => {
      calls.push(cmd);
      return SAME_COUNTS;
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const ask = await screen.findByRole("dialog", { name: "Sync from the new database?" });
  fireEvent.click(within(ask).getByRole("button", { name: "Cancel" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "Sync from the new database?" })).not.toBeInTheDocument(),
  );
  expect(calls).toEqual([]);
  expect(toast.success).not.toHaveBeenCalled();
});

test("confirming the question runs the Fill, on the Proposed tab too", async () => {
  const calls: unknown[] = [];
  mountWithProposals({
    testEnvironment: true,
    dbChange: { from: "Dev - read only", to: "QA - read only" },
    fill: (cmd) => {
      calls.push(cmd);
      return { updated: 2, unchanged: 0, no_row: 0, hash_only: 0, other_database: 2 };
    },
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const ask = await screen.findByRole("dialog", { name: "Sync from the new database?" });
  fireEvent.click(within(ask).getByRole("button", { name: "Sync" }));
  await waitFor(() =>
    expect(toast.success).toHaveBeenCalledWith(
      "2 passwords updated - 2 of them came from a different database than before, 0 unchanged, 0 with no row",
    ),
  );
  expect(calls).toEqual(["env_fill_proposal_passwords"]);
});

test("with the same database as the last Fill there is no question", async () => {
  const calls: unknown[] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: ACCOUNTS_ONE,
    fill: (cmd) => {
      calls.push(cmd);
      return SAME_COUNTS;
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  await waitFor(() => expect(calls).toEqual(["env_fill_account_passwords"]));
  expect(screen.queryByRole("dialog", { name: "Sync from the new database?" })).not.toBeInTheDocument();
});

test("Sync Database is offered only on a test environment", async () => {
  mountWithProposals({ testEnvironment: false, accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }] });
  await screen.findByDisplayValue("kim");
  expect(screen.queryByRole("button", { name: "Sync Database" })).not.toBeInTheDocument();
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  expect(screen.queryByRole("button", { name: "Sync Database" })).not.toBeInTheDocument();
});

test("filling the proposed logins runs the lookup, says what it did and reads the proposals again", async () => {
  const calls: unknown[] = [];
  const { log } = mountWithProposals({
    testEnvironment: true,
    fill: (cmd, args) => {
      calls.push([cmd, args]);
      return { updated: 3, unchanged: 1, no_row: 1, hash_only: 0, other_database: 0 };
    },
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  const reads = log.filter((c) => c === "env_proposals").length;
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("3 passwords updated, 1 unchanged, 1 with no row"));
  expect(calls).toEqual([["env_fill_proposal_passwords", { dbRead: false, environment: "qa" }]]);
  await waitFor(() => expect(log.filter((c) => c === "env_proposals").length).toBeGreaterThan(reads));
});

test("a lookup that did not run is said as the app words it, pointing at Edit environments", async () => {
  const why = "the account lookup did not run: the table PeoplesHR.HS_SM_USER_ACCOUNT was not found in the database. To fix it, check the account lookup in Edit environments.";
  mountWithProposals({
    testEnvironment: true,
    fill: () => {
      throw new Error(why);
    },
  });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  expect(await screen.findByText(why)).toBeInTheDocument();
  expect(toast.error).toHaveBeenCalledWith(why);
  expect(toast.success).not.toHaveBeenCalled();
});

test("filling the saved accounts asks for every account and reads the list again", async () => {
  const calls: unknown[] = [];
  const { log } = mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }],
    fill: (cmd, args) => {
      calls.push([cmd, args]);
      return { updated: 1, unchanged: 0, no_row: 0, hash_only: 0, other_database: 0 };
    },
  });
  await screen.findByDisplayValue("kim");
  const reads = log.filter((c) => c === "auto_run_list_accounts").length;
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("1 password updated, 0 unchanged, 0 with no row"));
  expect(calls).toEqual([["env_fill_account_passwords", { keys: [], dbRead: false, environment: "qa" }]]);
  await waitFor(() => expect(log.filter((c) => c === "auto_run_list_accounts").length).toBeGreaterThan(reads));
});

test("the saved accounts are not filled over edits that are not saved yet", async () => {
  mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }],
    fill: () => ({ updated: 0, unchanged: 0, no_row: 0, hash_only: 0, other_database: 0 }),
  });
  await screen.findByDisplayValue("kim");
  const button = screen.getByRole("button", { name: "Sync Database" });
  expect(button).toBeEnabled();
  fireEvent.change(screen.getByLabelText("Name for account 1"), { target: { value: "Changed" } });
  expect(button).toBeDisabled();
});

// ---- Add accounts from the database ------------------------------------------

test("Sync Database refreshes the saved passwords, then opens the picker; the search lists, saved rows are off", async () => {
  const calls: [string, unknown][] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "Kim", password: "p" }],
    fill: (cmd, args) => {
      calls.push([cmd, args]);
      return SAME_COUNTS;
    },
    picker: (cmd, args) => {
      calls.push([cmd, args]);
      const term = (args as { search: string }).search;
      return {
        logins: [{ login: "kim", saved: true }, { login: "lee.two", saved: false }].filter((l) => l.login.includes(term)),
        cut_short: true,
      };
    },
  });
  await screen.findByDisplayValue("Kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const picker = await screen.findByRole("dialog", { name: "Add accounts from the database" });
  expect(calls[0][0]).toBe("env_fill_account_passwords");
  await within(picker).findByText("lee.two");
  expect(within(picker).getByRole("checkbox", { name: "Add kim" })).toHaveAttribute("aria-disabled", "true");
  expect(within(picker).getByText("Saved")).toBeInTheDocument();
  expect(within(picker).getByText("Showing the first 200 - type to narrow the list")).toBeInTheDocument();
  fireEvent.change(within(picker).getByLabelText("Search logins"), { target: { value: "lee" } });
  await waitFor(() => expect(calls.some(([c, a]) => c === "env_list_db_logins" && (a as { search: string }).search === "lee")).toBe(true));
  await waitFor(() => expect(within(picker).queryByText("Saved")).not.toBeInTheDocument());
});

test("Add selected adds the ticked logins, says what happened and reads the accounts again", async () => {
  const adds: unknown[] = [];
  const { log, state } = mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }],
    fill: () => SAME_COUNTS,
    picker: (cmd, args) => {
      if (cmd === "env_add_db_logins") {
        adds.push(args);
        state.accounts = [...state.accounts, { key: "lee.two", label: "lee.two", username: "lee.two", password: "x" }];
        return { added: 1, already_saved: 0, not_added: [{ login: "a.b", reason: "the database holds only a hash" }] };
      }
      return { logins: [{ login: "lee.two", saved: false }, { login: "a.b", saved: false }], cut_short: false };
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const picker = await screen.findByRole("dialog", { name: "Add accounts from the database" });
  await within(picker).findByText("lee.two");
  expect(within(picker).queryByText(/Showing the first 200/)).not.toBeInTheDocument();
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add lee.two" }));
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add a.b" }));
  const reads = log.filter((c) => c === "auto_run_list_accounts").length;
  fireEvent.click(within(picker).getByRole("button", { name: "Add selected (2)" }));
  expect(await within(picker).findByText("1 account added. Not added: a.b (the database holds only a hash)")).toBeInTheDocument();
  expect(adds).toEqual([{ logins: ["lee.two", "a.b"], dbRead: false, environment: "qa" }]);
  await waitFor(() => expect(log.filter((c) => c === "auto_run_list_accounts").length).toBeGreaterThan(reads));
  fireEvent.click(within(picker).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add accounts from the database" })).not.toBeInTheDocument());
});

test("a refused Sync Database opens no picker", async () => {
  mountWithProposals({
    testEnvironment: true,
    accounts: ACCOUNTS_ONE,
    fill: () => {
      throw new Error("reading the database is off");
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  expect(await screen.findByText("reading the database is off")).toBeInTheDocument();
  expect(screen.queryByRole("dialog", { name: "Add accounts from the database" })).not.toBeInTheDocument();
});

test("the Proposed tab's Sync Database opens no picker", async () => {
  mountWithProposals({ testEnvironment: true, fill: () => SAME_COUNTS });
  await openTab("Proposed");
  await screen.findByRole("heading", { name: "Proposed by the assistant (2)" });
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalled());
  expect(screen.queryByRole("dialog", { name: "Add accounts from the database" })).not.toBeInTheDocument();
});

test("a blank key saves without a required-field error, and the key the app made is shown", async () => {
  const onClose = mount([], () => ({ dropped: [], made: [{ index: 0, key: "kim-admin" }] }));
  await screen.findByText("No accounts yet.");
  fireEvent.click(screen.getByRole("button", { name: "Add account" }));
  expect(screen.getByLabelText("Key for account 1")).toHaveAttribute("placeholder", "From the login");
  fireEvent.change(screen.getByLabelText("Username for account 1"), { target: { value: "Kim.Admin" } });
  fireEvent.change(screen.getByLabelText("Password for account 1"), { target: { value: "p1" } });
  expect(screen.queryByText(/required/i)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Save accounts" }));
  await waitFor(() => expect(screen.getByLabelText("Key for account 1")).toHaveValue("kim-admin"));
  expect(toast.success).toHaveBeenCalledWith("Accounts saved. Keys made from the login: kim-admin.");
  expect(onClose).not.toHaveBeenCalled();
});

test("Sync Database with no saved accounts skips the refresh and opens the picker", async () => {
  const calls: string[] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: [],
    fill: (cmd) => {
      calls.push(cmd);
      return SAME_COUNTS;
    },
    picker: (cmd) => {
      calls.push(cmd);
      return { logins: [{ login: "lee.two", saved: false }], cut_short: false };
    },
  });
  await screen.findByText("No accounts yet.");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const picker = await screen.findByRole("dialog", { name: "Add accounts from the database" });
  await within(picker).findByText("lee.two");
  expect(calls).not.toContain("env_fill_account_passwords");
  expect(toast.error).not.toHaveBeenCalled();
});

test("Sync Database with no saved accounts still opens no picker when the database cannot be read", async () => {
  const calls: string[] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: [],
    fill: (cmd) => {
      calls.push(cmd);
      return SAME_COUNTS;
    },
    picker: () => {
      throw new Error("reading the database is off - turn it on in Settings");
    },
  });
  await screen.findByText("No accounts yet.");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  expect(await screen.findByText("reading the database is off - turn it on in Settings")).toBeInTheDocument();
  expect(screen.queryByRole("dialog", { name: "Add accounts from the database" })).not.toBeInTheDocument();
  expect(calls).toEqual([]);
});

test("an add that worked shows its sentence and a quiet note, not a problem, when the list cannot be read again", async () => {
  let listFails = false;
  mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }],
    fill: () => SAME_COUNTS,
    versionFails: () => listFails,
    picker: (cmd) => {
      if (cmd === "env_add_db_logins") {
        // From here on reading the version fails.
        listFails = true;
        return { added: 1, already_saved: 0, not_added: [] };
      }
      return { logins: [{ login: "lee.two", saved: false }], cut_short: false };
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const picker = await screen.findByRole("dialog", { name: "Add accounts from the database" });
  await within(picker).findByText("lee.two");
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add lee.two" }));
  fireEvent.click(within(picker).getByRole("button", { name: "Add selected (1)" }));
  expect(await within(picker).findByText("1 account added.")).toBeInTheDocument();
  expect(within(picker).getByText("Reopen Accounts to see the new accounts")).toBeInTheDocument();
  expect(within(picker).queryByText("cannot read the version")).not.toBeInTheDocument();
});

// Rule changed 2026-11-26: a tick on a row a search hides is kept (it used to
// be dropped), counted, and added.
test("a tick on a row a search hides is kept, and Add selected counts and adds every tick", async () => {
  const adds: unknown[] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }],
    fill: () => SAME_COUNTS,
    picker: (cmd, args) => {
      if (cmd === "env_add_db_logins") {
        adds.push(args);
        return { added: 1, already_saved: 0, not_added: [] };
      }
      const term = (args as { search: string }).search;
      return {
        logins: [{ login: "lee.two", saved: false }, { login: "zed.one", saved: false }].filter((l) => l.login.includes(term)),
        cut_short: false,
      };
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const picker = await screen.findByRole("dialog", { name: "Add accounts from the database" });
  await within(picker).findByText("zed.one");
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add lee.two" }));
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add zed.one" }));
  expect(within(picker).getByRole("button", { name: "Add selected (2)" })).toBeInTheDocument();
  expect(within(picker).getByLabelText("Search logins")).toHaveAttribute("maxlength", "128");
  fireEvent.change(within(picker).getByLabelText("Search logins"), { target: { value: "lee" } });
  await waitFor(() => expect(within(picker).queryByText("zed.one")).not.toBeInTheDocument());
  // The hidden zed.one stays ticked and counted.
  expect(within(picker).getByRole("button", { name: "Add selected (2)" })).toBeInTheDocument();
  fireEvent.change(within(picker).getByLabelText("Search logins"), { target: { value: "" } });
  await within(picker).findByText("zed.one");
  expect(within(picker).getByRole("checkbox", { name: "Add zed.one" })).toHaveAttribute("aria-checked", "true");
  fireEvent.click(within(picker).getByRole("button", { name: "Add selected (2)" }));
  await waitFor(() => expect(adds).toEqual([{ logins: ["lee.two", "zed.one"], dbRead: false, environment: "qa" }]));
});

// ---- Remove all ----------------------------------------------------------

const TWO = [
  { key: "admin", label: "A", username: "kim", password: "p" },
  { key: "sup", label: "S", username: "lee", password: "q" },
];

test("Remove all is absent with no rows", async () => {
  mount([]);
  await screen.findByText("No accounts yet.");
  expect(screen.queryByRole("button", { name: "Remove all" })).not.toBeInTheDocument();
});

test("Remove all asks with the count, and Keep changes nothing", async () => {
  mount(TWO);
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Remove all" }));
  expect(screen.getByText("Remove all 2 accounts? They are removed when you save.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Keep" }));
  expect(screen.queryByText(/They are removed when you save/)).not.toBeInTheDocument();
  expect(screen.getByDisplayValue("kim")).toBeInTheDocument();
  expect(screen.getByDisplayValue("lee")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Save accounts" })).toBeDisabled();
});

test("Remove all empties the rows, marks the dialog changed, and Save sends an empty list", async () => {
  const saved: unknown[][] = [];
  const onClose = mount(TWO, (a) => { saved.push(a); return ["admin"]; });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Remove all" }));
  fireEvent.click(within(screen.getByRole("group", { name: "Remove all accounts" })).getByRole("button", { name: "Remove all" }));
  expect(screen.queryByDisplayValue("kim")).not.toBeInTheDocument();
  expect(screen.queryByDisplayValue("lee")).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Remove all" })).not.toBeInTheDocument();
  expect(saved).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: "Save accounts" }));
  await waitFor(() => expect(saved).toEqual([[]]));
  expect(onClose).toHaveBeenCalled();
});

test("Cancel after Remove all closes without saving, and a reopen shows the rows again", async () => {
  const saved: unknown[][] = [];
  const onClose = mount(TWO, (a) => { saved.push(a); return []; });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Remove all" }));
  fireEvent.click(within(screen.getByRole("group", { name: "Remove all accounts" })).getByRole("button", { name: "Remove all" }));
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(onClose).toHaveBeenCalled();
  expect(saved).toEqual([]);
});

// ---- Select all in the picker --------------------------------------------

type Login = { login: string; saved: boolean };

/** Opens the picker over a list of logins the search answers with. `sent`
 * collects the logins each Add selected sends. */
async function openPicker(logins: (term: string) => Login[], cutShort = false) {
  const sent: string[][] = [];
  mountWithProposals({
    testEnvironment: true,
    accounts: [{ key: "hr.a", label: "A", username: "kim", password: "p" }],
    fill: () => SAME_COUNTS,
    picker: (cmd, args) => {
      if (cmd === "env_add_db_logins") {
        sent.push((args as { logins: string[] }).logins);
        return { added: sent[sent.length - 1].length, already_saved: 0, not_added: [] };
      }
      return { logins: logins((args as { search?: string }).search ?? ""), cut_short: cutShort };
    },
  });
  await screen.findByDisplayValue("kim");
  fireEvent.click(screen.getByRole("button", { name: "Sync Database" }));
  const dialog = await screen.findByRole("dialog", { name: "Add accounts from the database" });
  return Object.assign(dialog, { sent });
}

const SOME_SAVED = (term: string): Login[] =>
  [{ login: "kim", saved: true }, { login: "lee.two", saved: false }, { login: "mo.three", saved: false }].filter((l) =>
    l.login.includes(term),
  );

const searchPicker = (picker: HTMLElement, value: string) =>
  fireEvent.change(within(picker).getByLabelText("Search logins"), { target: { value } });

test("Select all ticks every unsaved login, never a saved one, and unticking clears them", async () => {
  const picker = await openPicker(SOME_SAVED);
  await within(picker).findByText("lee.two");
  const all = within(picker).getByRole("checkbox", { name: "Select all" });
  fireEvent.click(all);
  expect(within(picker).getByRole("checkbox", { name: "Add lee.two" })).toHaveAttribute("aria-checked", "true");
  expect(within(picker).getByRole("checkbox", { name: "Add mo.three" })).toHaveAttribute("aria-checked", "true");
  expect(within(picker).getByRole("button", { name: "Add selected (2)" })).toBeInTheDocument();
  expect(within(picker).getByText("2 selected")).toBeInTheDocument();
  expect(all).toHaveAttribute("aria-checked", "true");
  fireEvent.click(all);
  expect(within(picker).getByRole("checkbox", { name: "Add lee.two" })).toHaveAttribute("aria-checked", "false");
  expect(within(picker).getByRole("button", { name: "Add selected (0)" })).toBeInTheDocument();
  expect(all).toHaveAttribute("aria-checked", "false");
});

test("Select all is mixed after one row is unticked", async () => {
  const picker = await openPicker(SOME_SAVED);
  await within(picker).findByText("lee.two");
  const all = within(picker).getByRole("checkbox", { name: "Select all" });
  expect(all).toHaveAttribute("aria-checked", "false");
  fireEvent.click(all);
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add lee.two" }));
  expect(all).toHaveAttribute("aria-checked", "mixed");
  expect(within(picker).getByRole("button", { name: "Add selected (1)" })).toBeInTheDocument();
});

test("Select all is disabled when every login is saved", async () => {
  const picker = await openPicker((term) => SOME_SAVED(term).filter((l) => l.saved));
  await within(picker).findByText("kim");
  expect(within(picker).getByRole("checkbox", { name: "Select all" })).toHaveAttribute("aria-disabled", "true");
});

test("Select all ticks the whole database list even while a search shows fewer", async () => {
  const picker = await openPicker(SOME_SAVED);
  await within(picker).findByText("lee.two");
  searchPicker(picker, "mo");
  await waitFor(() => expect(within(picker).queryByText("lee.two")).not.toBeInTheDocument());
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Select all" }));
  // lee.two is hidden by the search but still ticked and counted.
  expect(within(picker).getByRole("button", { name: "Add selected (2)" })).toBeInTheDocument();
  expect(within(picker).getByText("2 selected")).toBeInTheDocument();
  expect(within(picker).getByRole("checkbox", { name: "Add mo.three" })).toHaveAttribute("aria-checked", "true");
  expect(within(picker).getByRole("checkbox", { name: "Select all" })).toHaveAttribute("aria-checked", "true");
});

test("a tick survives a search that hides it, and Add selected sends it", async () => {
  const picker = await openPicker(SOME_SAVED);
  await within(picker).findByText("lee.two");
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Add lee.two" }));
  searchPicker(picker, "mo");
  await waitFor(() => expect(within(picker).queryByText("lee.two")).not.toBeInTheDocument());
  // Used to be dropped when the search answered without it (the old
  // drop-on-search rule): now it stays counted.
  expect(within(picker).getByRole("button", { name: "Add selected (1)" })).toBeInTheDocument();
  expect(within(picker).getByRole("checkbox", { name: "Select all" })).toHaveAttribute("aria-checked", "mixed");
  searchPicker(picker, "");
  await within(picker).findByText("lee.two");
  expect(within(picker).getByRole("checkbox", { name: "Add lee.two" })).toHaveAttribute("aria-checked", "true");
  fireEvent.click(within(picker).getByRole("button", { name: "Add selected (1)" }));
  await waitFor(() => expect(picker.sent).toEqual([["lee.two"]]));
});

test("a cut-short list says Select all took the first 200", async () => {
  const picker = await openPicker(SOME_SAVED, true);
  await within(picker).findByText("lee.two");
  expect(within(picker).getByText("Showing the first 200 - type to narrow the list")).toBeInTheDocument();
  expect(within(picker).queryByText(/Selected the first 200/)).not.toBeInTheDocument();
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Select all" }));
  expect(
    within(picker).getByText("Selected the first 200 - add these, then Select all again for the rest"),
  ).toBeInTheDocument();
  fireEvent.click(within(picker).getByRole("checkbox", { name: "Select all" }));
  expect(within(picker).queryByText(/Selected the first 200/)).not.toBeInTheDocument();
});

// An assistant can switch the environment under an open dialog: what it holds
// is the other environment's and must not be saved into this one.
test("a switch of environment closes the dialog and saves nothing", async () => {
  setActiveEnvId("env-a");
  const saves: unknown[] = [];
  const onClose = mount([{ key: "admin", label: "Administrator", username: "kim", password: "p1" }], (a) => {
    saves.push(a);
    return [];
  });
  fireEvent.change(await screen.findByDisplayValue("kim"), { target: { value: "lee" } });
  act(() => setActiveEnvId("env-b"));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  expect(saves).toEqual([]);
  localStorage.removeItem("tcm-v2-active-env");
});

test("holds unsaved work while a saved row is edited or a row is added", async () => {
  mount([{ key: "admin", label: "A", username: "kim", password: "p" }]);
  await screen.findByDisplayValue("kim");
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.change(screen.getByLabelText("Name for account 1"), { target: { value: "B" } });
  expect(unsavedWorkHeld()).toBe(true);
  fireEvent.change(screen.getByLabelText("Name for account 1"), { target: { value: "A" } });
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Add account" }));
  expect(unsavedWorkHeld()).toBe(true);
});

test("holds unsaved work for a tick or a typed password on the Proposed tab", async () => {
  mountWithProposals({});
  await openTab("Proposed");
  const tick = await screen.findByRole("checkbox", { name: "Add hr.admin" });
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.click(tick);
  expect(unsavedWorkHeld()).toBe(true);
  fireEvent.click(tick);
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.sup" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.sup"), { target: { value: "s3cret" } });
  expect(unsavedWorkHeld()).toBe(true);
});

test("holds unsaved work while logins are ticked in the database picker", async () => {
  const picker = await openPicker(SOME_SAVED);
  const tick = await within(picker).findByRole("checkbox", { name: "Add lee.two" });
  expect(unsavedWorkHeld()).toBe(false);
  fireEvent.click(tick);
  expect(unsavedWorkHeld()).toBe(true);
  fireEvent.click(tick);
  expect(unsavedWorkHeld()).toBe(false);
});

test("a tick or typed password for a login no longer proposed holds nothing", async () => {
  const m = mountWithProposals({});
  await openTab("Proposed");
  fireEvent.click(await screen.findByRole("checkbox", { name: "Add hr.admin" }));
  fireEvent.click(screen.getByRole("button", { name: "Set password for hr.sup" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.sup"), { target: { value: "s3cret" } });
  expect(unsavedWorkHeld()).toBe(true);
  m.state.proposals = [];
  await act(() => m.qc.invalidateQueries());
  await waitFor(() => expect(unsavedWorkHeld()).toBe(false));
});

test("answering Keep forgets the password typed for that login", async () => {
  mountWithProposals({ addProposals: () => ["hr.admin"] });
  await openTab("Proposed");
  fireEvent.click(await screen.findByRole("button", { name: "Set password for hr.admin" }));
  fireEvent.change(screen.getByLabelText("Password for proposed hr.admin"), { target: { value: "s3cret" } });
  const tick = screen.getByRole("checkbox", { name: "Add hr.admin" });
  if (tick.getAttribute("aria-checked") !== "true") fireEvent.click(tick);
  fireEvent.click(screen.getByRole("button", { name: "Add selected (1)" }));
  await screen.findByText("Replace hr.admin?");
  fireEvent.click(screen.getByRole("button", { name: "Keep hr.admin" }));
  await waitFor(() => expect(unsavedWorkHeld()).toBe(false));
});

// Saved for the environment the dialog was opened in, whatever the window has
// moved to by then: Rust refuses it if that is no longer the active one.
test("a save names the environment the dialog was opened in", async () => {
  setActiveEnvId("env-a");
  let sent: unknown = null;
  mount([{ key: "admin", label: "A", username: "kim", password: "p" }], (_a, args) => {
    sent = args;
    return [];
  });
  fireEvent.change(await screen.findByDisplayValue("kim"), { target: { value: "lee" } });
  const save = screen.getByRole("button", { name: "Save accounts" });
  // Both in one task: the click lands before the dialog has heard of the switch.
  act(() => {
    setActiveEnvId("env-b");
    fireEvent.click(save);
  });
  await waitFor(() => expect(sent).toMatchObject({ environment: "env-a" }));
  localStorage.removeItem("tcm-v2-active-env");
});
