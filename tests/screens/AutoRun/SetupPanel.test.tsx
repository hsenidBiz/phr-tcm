// The Setup panel in Simple and in Advanced: Simple leaves out Discovery,
// Components, Known quirks, Fixtures and the sign-in recipe tools, unless
// one of them is what stops a run. Known quirks follows the Components row's
// rule exactly (it is in the same hidden set).

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "../../../src/lib/toast";

const pickFolder = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pickFolder, save: vi.fn() }));
vi.mock("../../../src/lib/toast", () => ({ toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() } }));
import { setActiveEnvId } from "../../../src/lib/activeEnv";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { resetModulesStore, setModulesForTest } from "../../../src/lib/modules";
import AutoRun from "../../../src/screens/AutoRun/index";

const NOTE = "Shown because a run needs it. Ask the assistant to sort it out, or switch to Advanced.";
const PBI = { id: 42, title: "Login flow", work_item_type: "Product Backlog Item", project: "Web" };

beforeEach(() => {
  setModulesForTest(["db_access", "auto_run", "api_templates"]);
});

afterEach(() => {
  resetModulesStore();
  clearMocks();
  localStorage.clear();
});

const FAILED_HERE = {
  fixture: { id: "b", name: "b", account: "a", steps: [], outputs: {}, creates: [] },
  runs: [],
  here: { state: "failed", failure: { at: "2026-11-06 10:00:00", step: null, detail: null } },
};

function mount(opts: {
  mode: "simple" | "advanced" | "loading";
  fixtures?: unknown[];
  discovering?: () => boolean;
  project?: string;
  recipeError?: boolean;
  /** The environment's start address; a plain site root by default. */
  startUrl?: string;
  /** The project's Known quirks, as the app would answer. */
  quirks?: { id: string; text: string; status: string }[];
}) {
  mockIPC((cmd) => {
    if (cmd === "get_app_settings") {
      // "loading": the settings never answer, so the mode stays unknown.
      return opts.mode === "loading" ? new Promise(() => {}) : { autorun_mode: opts.mode };
    }
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "pbi_test_cases_full") return [];
    if (cmd === "env_list") {
      return {
        active: "qa",
        environments: [
          {
            id: "qa",
            name: "QA",
            start_url: opts.startUrl ?? "https://qa.example.com/",
            allowed_origins: [],
            db_id: null,
            test_environment: false,
            has_default_password: false,
          },
        ],
      };
    }
    if (cmd === "auto_run_list_accounts") return [{ key: "a", label: "A", username: "u", password: "p" }];
    if (cmd === "api_fixtures_list") return opts.fixtures ?? [];
    if (cmd === "auto_run_list_runs") return [];
    if (cmd === "auto_run_load_recipe" && opts.recipeError) throw new Error("the recipe file is broken");
    if (cmd === "auto_run_load_quirks") {
      return (opts.quirks ?? []).map((q) => ({
        by: "person", at: "1790812800000", sources: [], confirmed: 0, last_confirmed: null, doubted: 0,
        retired_reason: null, retired_at: null, retired_by: null, from: "autorun", ...q,
      }));
    }
    if (cmd === "auto_run_discovery_active") return opts.discovering?.() ?? false;
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <AutoRun org="acme" project={opts.project ?? "Web"} scope={{ kind: "pbi", pbi: PBI }} />
    </QueryClientProvider>,
  );
  return qc;
}

const panel = () => screen.getByRole("region", { name: "Setup" });

async function expand() {
  const toggle = await within(panel()).findByRole("button", { name: "Show setup details" });
  fireEvent.click(toggle);
  await within(panel()).findByRole("group", { name: "Accounts" });
}

const row = (name: string) => within(panel()).queryByRole("group", { name: name });

test("Simple hides Discovery, Components, Known quirks and Fixtures, and the sign-in recipe tools", async () => {
  mount({ mode: "simple" });
  await expand();
  await waitFor(() => expect(row("Sign-in")).toBeInTheDocument());
  expect(row("Discovery")).not.toBeInTheDocument();
  expect(row("Components")).not.toBeInTheDocument();
  expect(row("Known quirks")).not.toBeInTheDocument();
  expect(row("Fixtures")).not.toBeInTheDocument();
  expect(within(panel()).queryByRole("button", { name: "Record sign-in" })).not.toBeInTheDocument();
  expect(within(panel()).queryByRole("button", { name: "Edit sign-in recipe" })).not.toBeInTheDocument();
  for (const name of ["Environment", "Site address", "Accounts", "Areas", "Test files"]) {
    expect(row(name)).toBeInTheDocument();
  }
  expect(within(panel()).queryByText(NOTE)).not.toBeInTheDocument();
});

test("the collapsed summary in Simple leaves the same rows out", async () => {
  mount({ mode: "simple" });
  const summary = await within(panel()).findByRole("list", { name: "Setup summary" });
  await within(summary).findByText("Accounts");
  for (const name of ["Discovery", "Components", "Known quirks", "Fixtures"]) {
    expect(within(summary).queryByText(name)).not.toBeInTheDocument();
  }
});

test("the site address shows only the site, not the page it opens on", async () => {
  mount({ mode: "advanced", startUrl: "https://qa.example.com:8443/hr/home/index?tab=1" });
  const summary = await within(panel()).findByRole("list", { name: "Setup summary" });
  const line = await within(summary).findByText("Site address");
  const item = line.closest("li")!;
  await waitFor(() => expect(item.textContent).toContain("https://qa.example.com:8443"));
  expect(item.textContent).not.toContain("/hr/home");

  await expand();
  const full = within(panel()).getByRole("group", { name: "Site address" });
  await waitFor(() => expect(full.textContent).toContain("https://qa.example.com:8443"));
  expect(full.textContent).not.toContain("/hr/home");
});

test("Advanced shows all of them, as today", async () => {
  mount({ mode: "advanced" });
  await expand();
  for (const name of ["Discovery", "Components", "Known quirks", "Fixtures"]) {
    expect(await within(panel()).findByRole("group", { name })).toBeInTheDocument();
  }
  expect(within(panel()).getByRole("button", { name: "Record sign-in" })).toBeInTheDocument();
  expect(within(panel()).getByRole("button", { name: "Edit sign-in recipe" })).toBeInTheDocument();
  expect(within(panel()).queryByText(NOTE)).not.toBeInTheDocument();
});

test("discovery_row_shows_in_simple_only_while_a_discovery_holds_the_browser", async () => {
  let discovering = true;
  const qc = mount({ mode: "simple", discovering: () => discovering });
  await expand();
  const discovery = await within(panel()).findByRole("group", { name: "Discovery" });
  expect(within(discovery).getByRole("button", { name: /End discovery/ })).toBeInTheDocument();
  expect(within(panel()).getByText(NOTE)).toBeInTheDocument();

  discovering = false;
  await act(async () => {
    await qc.invalidateQueries({ queryKey: ["autorun-discovery-active"] });
  });
  await waitFor(() => expect(row("Discovery")).not.toBeInTheDocument());
  expect(within(panel()).queryByText(NOTE)).not.toBeInTheDocument();
});

test("a failed fixture stays hidden in Simple: no Fixtures row, no header reason", async () => {
  mount({ mode: "simple", fixtures: [FAILED_HERE] });
  await expand();
  expect(row("Fixtures")).not.toBeInTheDocument();
  expect(within(panel()).queryByText(NOTE)).not.toBeInTheDocument();
  expect(panel()).not.toHaveTextContent(/fixture/i);
  expect(within(panel()).queryByText("Needs attention")).not.toBeInTheDocument();
  expect(row("Discovery")).not.toBeInTheDocument();
  expect(row("Components")).not.toBeInTheDocument();
});

test("a failed fixture still shows the Fixtures row and the header reason in Advanced", async () => {
  mount({ mode: "advanced", fixtures: [FAILED_HERE] });
  await expand();
  expect(await within(panel()).findByRole("group", { name: "Fixtures" })).toBeInTheDocument();
  expect(within(panel()).getByText("Needs attention")).toBeInTheDocument();
  expect(panel()).toHaveTextContent("1 fixture failed here - ask the assistant");
});

test("in Simple the Sign-in row says Ready, not the recipe's own words", async () => {
  mount({ mode: "simple" });
  await expand();
  const signIn = await within(panel()).findByRole("group", { name: "Sign-in" });
  await waitFor(() => expect(signIn).toHaveTextContent("Ready"));
  expect(signIn).not.toHaveTextContent("Built-in");
  expect(signIn).not.toHaveTextContent("Recipe saved");
});

test("Advanced keeps the Sign-in row's own words", async () => {
  mount({ mode: "advanced" });
  await expand();
  const signIn = await within(panel()).findByRole("group", { name: "Sign-in" });
  await waitFor(() => expect(signIn).toHaveTextContent("Built-in"));
});

test("with no project, Simple keeps the pick-a-project text, the recipe tools and the note", async () => {
  mount({ mode: "simple", project: "" });
  await expand();
  const signIn = await within(panel()).findByRole("group", { name: "Sign-in" });
  expect(signIn).toHaveTextContent("Pick a PBI, or a Home project in Settings, first");
  expect(signIn).not.toHaveTextContent("Needs setting up");
  expect(within(signIn).getByRole("button", { name: "Record sign-in" })).toBeInTheDocument();
  expect(within(signIn).getByRole("button", { name: "Edit sign-in recipe" })).toBeInTheDocument();
  expect(within(panel()).getByText(NOTE)).toBeInTheDocument();
});

test("with no project, the collapsed Simple summary says pick a project, not Needs setting up", async () => {
  mount({ mode: "simple", project: "" });
  const summary = await within(panel()).findByRole("list", { name: "Setup summary" });
  await within(summary).findByText("Sign-in");
  expect(within(summary).queryByText("Needs setting up")).not.toBeInTheDocument();
});

test("a recipe that could not be read blocks a run: Simple shows the Sign-in tools and the note", async () => {
  mount({ mode: "simple", recipeError: true });
  await expand();
  const signIn = await within(panel()).findByRole("group", { name: "Sign-in" });
  await waitFor(() => expect(signIn).toHaveTextContent("Could not be read"));
  expect(within(signIn).getByRole("button", { name: "Record sign-in" })).toBeInTheDocument();
  expect(within(signIn).getByRole("button", { name: "Edit sign-in recipe" })).toBeInTheDocument();
  expect(within(panel()).getByText(NOTE)).toBeInTheDocument();
});

test("Simple offers Release Auto Test browser with no discovery running; Advanced is unchanged", async () => {
  mount({ mode: "simple" });
  await expand();
  expect(row("Discovery")).not.toBeInTheDocument();
  expect(await within(panel()).findByRole("button", { name: "Release Auto Test browser" })).toBeInTheDocument();
});

test("Advanced offers Release Auto Test browser once, in the Discovery row", async () => {
  mount({ mode: "advanced" });
  await expand();
  const discovery = await within(panel()).findByRole("group", { name: "Discovery" });
  expect(within(discovery).getByRole("button", { name: "Release Auto Test browser" })).toBeInTheDocument();
  expect(within(panel()).getAllByRole("button", { name: "Release Auto Test browser" })).toHaveLength(1);
});

test("Simple during a discovery shows Release Auto Test browser once, in the Discovery row", async () => {
  mount({ mode: "simple", discovering: () => true });
  await expand();
  await within(panel()).findByRole("group", { name: "Discovery" });
  expect(within(panel()).getAllByRole("button", { name: "Release Auto Test browser" })).toHaveLength(1);
});

test("the panel renders as Advanced while the mode is still loading", async () => {
  mount({ mode: "loading" });
  await expand();
  for (const name of ["Discovery", "Components", "Known quirks", "Fixtures"]) {
    expect(await within(panel()).findByRole("group", { name })).toBeInTheDocument();
  }
  expect(within(panel()).getByRole("button", { name: "Record sign-in" })).toBeInTheDocument();
  expect(within(panel()).queryByText(NOTE)).not.toBeInTheDocument();
});

test("the collapsed summary puts the blocker note in its own block under the line", async () => {
  mount({ mode: "simple", discovering: () => true });
  const summary = await within(panel()).findByRole("list", { name: "Setup summary" });
  const note = await within(summary).findByText(NOTE);
  const item = note.closest("li")!;
  expect(within(item).getByText("Discovery")).toBeInTheDocument();
  // The note is a sibling block of the line's own flex row, never a flex item
  // inside it, so the label and value keep their line whole.
  const line = within(item).getByText("Discovery").closest("div")!;
  expect(line.parentElement).toBe(item);
  expect(line).not.toContainElement(note);
  expect(note.parentElement).toBe(item);
  expect(note.tagName).toBe("P");
});

// The Known quirks row: a count of the live notes (retired ones are named
// apart, never counted), and a View button that opens the dialog.
test("the Known quirks row counts the live notes and names the retired ones apart", async () => {
  mount({
    mode: "advanced",
    quirks: [
      { id: "q1", text: "the grid paginates at 50 rows", status: "active" },
      { id: "q2", text: "dates render as dd/mm", status: "active" },
      { id: "q3", text: "an old note", status: "retired" },
    ],
  });
  await expand();
  const quirks = await within(panel()).findByRole("group", { name: "Known quirks" });
  await waitFor(() => expect(quirks).toHaveTextContent("2 notes, 1 retired"));
  expect(quirks.querySelector("[data-status-dot]")).not.toBeNull();
});

test("the Known quirks row reads None yet with no notes, and one note is singular", async () => {
  mount({ mode: "advanced" });
  await expand();
  const quirks = await within(panel()).findByRole("group", { name: "Known quirks" });
  await waitFor(() => expect(quirks).toHaveTextContent("None yet"));
  expect(quirks).not.toHaveTextContent("retired");
});

test("the Known quirks row says 1 note, not 1 notes, for a single note", async () => {
  mount({ mode: "advanced", quirks: [{ id: "q1", text: "one", status: "active" }] });
  await expand();
  const one = await within(panel()).findByRole("group", { name: "Known quirks" });
  await waitFor(() => expect(one).toHaveTextContent("1 note"));
  expect(one).not.toHaveTextContent("1 notes");
});

test("only retired notes read just the retired count", async () => {
  mount({
    mode: "advanced",
    quirks: [
      { id: "q1", text: "a", status: "retired" },
      { id: "q2", text: "b", status: "retired" },
    ],
  });
  await expand();
  const quirks = await within(panel()).findByRole("group", { name: "Known quirks" });
  await waitFor(() => expect(quirks).toHaveTextContent("2 retired"));
});

test("View opens the Known quirks dialog, and a note added there updates the row", async () => {
  mount({ mode: "advanced", quirks: [{ id: "q1", text: "the grid paginates at 50 rows", status: "active" }] });
  await expand();
  const quirks = await within(panel()).findByRole("group", { name: "Known quirks" });
  await waitFor(() => expect(quirks).toHaveTextContent("1 note"));
  fireEvent.click(within(quirks).getByRole("button", { name: "View known quirks" }));
  const dialog = await screen.findByRole("dialog", { name: "Known quirks" });
  expect(await within(dialog).findByRole("listitem", { name: "the grid paginates at 50 rows" })).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Known quirks" })).not.toBeInTheDocument());
});

test("Basic mode shows the Known quirks row only like Components: never on its own account", async () => {
  mount({ mode: "simple", quirks: [{ id: "q1", text: "a note", status: "active" }] });
  await expand();
  await waitFor(() => expect(row("Sign-in")).toBeInTheDocument());
  expect(row("Components")).not.toBeInTheDocument();
  expect(row("Known quirks")).not.toBeInTheDocument();
  expect(within(panel()).queryByRole("button", { name: "View known quirks" })).not.toBeInTheDocument();
});

test("a switch while the scripts folder is being picked opens no import", async () => {
  let choose: (path: string) => void = () => {};
  let asked = false;
  mount({ mode: "advanced" });
  await expand();
  const button = within(panel()).getByRole("button", { name: "Import scripts into this environment" });
  await waitFor(() => expect(button).toBeEnabled());
  pickFolder.mockImplementation(() => {
    asked = true;
    return new Promise<string>((r) => (choose = r));
  });
  fireEvent.click(button);
  await waitFor(() => expect(asked).toBe(true));
  act(() => setActiveEnvId("env-other"));
  await act(async () => choose("C:\\scripts"));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(toast.info).toHaveBeenCalledWith(expect.stringMatching(/nothing was imported/i));
});
