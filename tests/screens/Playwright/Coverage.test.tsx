// The new repo's Overview and Coverage: the record shown at once, the
// environment's answers after, what may be said of each, and no listing asked
// for again by itself. Rust is mocked.

import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AppSettings, Coverage, CoverageCase, NewRepoOverview, PwRunning } from "../../../src/bindings";
import { clearCache } from "../../../src/lib/cache";
import Playwright from "../../../src/screens/Playwright/index";
import { openNewTabForTests } from "../../../src/screens/Playwright/NewRepo";

const opened = vi.hoisted(() => vi.fn(async (_url: string) => {}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: opened }));

const CLONE = "C:/repos/new";

beforeEach(() => {
  clearCache();
  openNewTabForTests("coverage");
});
afterEach(() => {
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

const kase = (id: number, title: string, over: Partial<CoverageCase> = {}): CoverageCase => ({
  id,
  title,
  module: ["sl", "admin", "kites"],
  status: "Automated",
  blocked_reason: "",
  tests: [],
  here: null,
  out_of_date: false,
  ...over,
});

/** The record alone, and what an environment `env` answers. */
const RECORD: Coverage = {
  cases: [kase(11, "Fly a kite"), kase(12, "Land a kite", { status: "NotAutomated", blocked_reason: "Waits for wind" })],
  unrecorded: [kase(99, "a stray test", { module: [] })],
  listed: false,
  skipped: 0,
};
const answer = (env: string): Coverage => ({
  cases: [
    kase(11, "Fly a kite", { here: "Yes", tests: [{ file: "specs/a.spec.ts", title: `flies in ${env}`, here: "Yes" }] }),
    kase(12, "Land a kite", { status: "NotAutomated", here: "Missing", blocked_reason: "Waits for wind" }),
  ],
  unrecorded: [kase(99, "a stray test", { module: [], here: "Yes" })],
  listed: true,
  skipped: 0,
});

const OVERVIEW: NewRepoOverview = {
  modules: [
    { path: ["sl", "admin", "kites"], specs: 3 },
    { path: ["sl", "self", "gates"], specs: 1 },
  ],
  specs: 4,
  environments: 2,
  health: [],
};

type Args = Record<string, unknown>;
type Opts = {
  env?: string;
  coverage?: (args: { env: string | null; refresh: boolean }) => unknown;
  overview?: NewRepoOverview;
};

function mount(opts: Opts = {}) {
  const calls: { cmd: string; args: Args }[] = [];
  let settings = {
    playwright_clone: "",
    playwright_new_clone: CLONE,
    playwright_new_env: opts.env ?? "qa_blue",
    playwright_shown: "New",
  } as AppSettings;
  let print = "f1";
  let current: PwRunning | null = null;
  mockIPC(
    (cmd, raw) => {
      const args = (raw ?? {}) as Args;
      calls.push({ cmd, args });
      if (cmd === "get_app_settings") return settings;
      if (cmd === "pw_new_environments")
        return ["qa_blue", "qa_green"].map((name) => ({ name, state: "Ready", version: "7", shared: false }));
      if (cmd === "pw_new_overview") return opts.overview ?? OVERVIEW;
      if (cmd === "pw_repo_specs_status") return { count: 1, fingerprint: print, pipeline: { found: [], missing: [], fingerprint: "" } };
      if (cmd === "pw_new_coverage") {
        const a = args as { env: string | null; refresh: boolean };
        if (opts.coverage) return opts.coverage(a);
        return a.env === null ? RECORD : answer(a.env);
      }
      if (cmd === "pw_repo_running") return current;
      return null;
    },
    { shouldMockEvents: true },
  );
  const client = new QueryClient();
  const draw = () =>
    render(
      <StrictMode>
        <QueryClientProvider client={client}>
          <Playwright org="acme" project="Big Web" />
        </QueryClientProvider>
      </StrictMode>,
    );
  let view = draw();
  return {
    calls,
    client,
    leave: () => view.unmount(),
    comeBack: () => void (view = draw()),
    /** The environment's asks, as `env` and whether they were refreshes. */
    listings: () => calls.filter((c) => c.cmd === "pw_new_coverage" && c.args.env !== null).map((c) => `${c.args.env}${c.args.refresh ? " refresh" : ""}`),
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd),
    setPrint: (p: string) => (print = p),
    setRunning: (r: PwRunning | null) => (current = r),
    setEnv: async (env: string) => {
      settings = { ...settings, playwright_new_env: env };
      await act(() => client.invalidateQueries({ queryKey: ["app-settings"] }));
    },
  };
}

const panel = () => screen.findByRole("region", { name: "Coverage" });
const openTab = (name: string) => fireEvent.click(screen.getByRole("tab", { name }));
const module = (name: RegExp) => screen.findByRole("button", { name });
const KITES = /^sl \/ admin \/ kites/;
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 30))));

test("the record shows at once, and the environment's answers when the list arrives", async () => {
  let release: (c: Coverage) => void = () => {};
  mount({ coverage: (a) => (a.env === null ? RECORD : new Promise((r) => (release = r))) });
  expect(await screen.findByText("Checking which tests run in qa_blue")).toHaveAttribute("role", "status");
  fireEvent.click(await module(KITES));
  expect(screen.getByText("Fly a kite")).toBeInTheDocument();
  expect(screen.queryByText("Runs here")).not.toBeInTheDocument();
  expect(screen.getByText("2 cases · 1 automated · 1 not automated · 0 changed since")).toBeInTheDocument();
  await act(async () => release(answer("qa_blue")));
  expect((await screen.findAllByText("Runs here")).length).toBeGreaterThan(0);
  expect(screen.getByText("No test in this environment's list")).toBeInTheDocument();
  expect(screen.getByText("Blocked: Waits for wind")).toBeInTheDocument();
  expect(screen.getByText("Checked against the tests of qa_blue.")).toBeInTheDocument();
});

test("totals are the record's, and the cases it does not have are counted apart, last", async () => {
  mount();
  const totals = await screen.findByRole("group", { name: "Totals of the record" });
  expect(totals).toHaveTextContent("2cases in the record");
  const apart = await module(/^Not in the coverage record/);
  expect(apart).toHaveTextContent("1 case");
  fireEvent.click(apart);
  expect(screen.getByText("Titles here are test titles.")).toBeInTheDocument();
  const row = screen.getByText("a stray test").closest("li")!;
  expect(within(row).queryByText("Automated")).not.toBeInTheDocument();
  const region = await panel();
  const folds = [...region.querySelectorAll("button[aria-expanded]")];
  expect(folds[folds.length - 1]).toBe(apart);
  expect(screen.queryByText(/could not read/)).not.toBeInTheDocument();
});

test("without an environment nothing is listed, and the cases not in the record are said to need one", async () => {
  const t = mount({ env: "" });
  await module(KITES);
  expect(screen.getByText(/the repo's record only/)).toBeInTheDocument();
  expect(screen.getByText(/choose an environment to see which cases have a test and are not in the record/)).toBeInTheDocument();
  expect(screen.queryByText("a stray test")).not.toBeInTheDocument();
  expect(t.listings()).toEqual([]);
});

test("entries of the record that could not be read are said", async () => {
  mount({ env: "", coverage: () => ({ ...RECORD, skipped: 3 }) });
  expect(await screen.findByText("TCM could not read 3 entries of the coverage record.")).toBeInTheDocument();
});

test("a case number opens the case in Azure DevOps", async () => {
  mount();
  fireEvent.click(await module(KITES));
  fireEvent.click(screen.getByRole("button", { name: "Open test case 11 in Azure DevOps" }));
  expect(opened).toHaveBeenCalledWith("https://dev.azure.com/acme/Big%20Web/_workitems/edit/11");
});

test("a failed listing keeps the record, says why above it, and only Try again lists again", async () => {
  const REFUSED = "npx playwright test is still running. Stop it, or wait for it to finish, before starting another.";
  const t = mount({
    coverage: (a) => {
      if (a.env === null) return RECORD;
      if (!a.refresh) throw REFUSED;
      return answer(a.env);
    },
  });
  expect(await screen.findByRole("alert")).toHaveTextContent(REFUSED);
  fireEvent.click(await module(KITES));
  expect(screen.getByText("Fly a kite")).toBeInTheDocument();
  openTab("Overview");
  openTab("Coverage");
  await settle();
  t.leave();
  t.comeBack();
  await screen.findByRole("alert");
  await settle();
  expect(t.listings()).toEqual(["qa_blue"]);
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await screen.findByText("Checked against the tests of qa_blue.");
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(t.listings()).toEqual(["qa_blue", "qa_blue refresh"]);
});

test("one listing per environment: reopening and switching back ask for none", async () => {
  const t = mount();
  await screen.findByText("Checked against the tests of qa_blue.");
  openTab("Overview");
  openTab("Coverage");
  await settle();
  t.leave();
  t.comeBack();
  await screen.findByText("Checked against the tests of qa_blue.");
  await t.setEnv("qa_green");
  await screen.findByText("Checked against the tests of qa_green.");
  await t.setEnv("qa_blue");
  await screen.findByText("Checked against the tests of qa_blue.");
  await settle();
  expect(t.listings()).toEqual(["qa_blue", "qa_green"]);
});

test("changed specs are listed again when Coverage is next shown, and not while it is hidden", async () => {
  const t = mount();
  await screen.findByText("Checked against the tests of qa_blue.");
  openTab("Overview");
  t.setPrint("f2");
  await t.setEnv("qa_green");
  await settle();
  expect(t.listings()).toEqual(["qa_blue"]);
  await t.setEnv("qa_blue");
  // The settings reach the screen a tick later.
  await settle();
  openTab("Coverage");
  await waitFor(() => expect(t.listings()).toEqual(["qa_blue", "qa_blue"]));
});

test("a record that changed is read into the environment's answer too, with the lists kept", async () => {
  let title = "Fly a kite";
  const titled = (c: Coverage): Coverage => ({ ...c, cases: c.cases.map((k) => (k.id === 11 ? { ...k, title } : k)) });
  const t = mount({ coverage: (a) => titled(a.env === null ? RECORD : answer(a.env)) });
  await screen.findByText("Checked against the tests of qa_blue.");
  fireEvent.click(await module(KITES));
  openTab("Overview");
  title = "Fly two kites";
  openTab("Coverage");
  expect(await screen.findByText("Fly two kites")).toBeInTheDocument();
  expect(screen.getByText("flies in qa_blue")).toBeInTheDocument();
  expect(t.listings()).toEqual(["qa_blue", "qa_blue"]);
});

test("a late answer stays under its own environment", async () => {
  let release: (c: Coverage) => void = () => {};
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : a.env === "qa_blue" ? new Promise((r) => (release = r)) : answer(a.env)) });
  await screen.findByText("Checking which tests run in qa_blue");
  await t.setEnv("qa_green");
  await screen.findByText("Checked against the tests of qa_green.");
  fireEvent.click(await module(KITES));
  await act(async () => release(answer("qa_blue")));
  await settle();
  expect(screen.getByText("flies in qa_green")).toBeInTheDocument();
  expect(screen.queryByText("flies in qa_blue")).not.toBeInTheDocument();
});

test("the listing's output is here, and Stop ends it without another being asked for", async () => {
  let fail: (e: unknown) => void = () => {};
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : new Promise((_, r) => (fail = r))) });
  await screen.findByText("Checking which tests run in qa_blue");
  t.setRunning({ run: 60, label: "npx playwright test", brief: true, kind: "New", env: "qa_blue", repo_run: null });
  await act(async () => void (await emit("pw-output", { run: 60, line: "reading the specs" })));
  await waitFor(() => expect(screen.getByRole("log", { name: "Run output" })).toHaveTextContent("reading the specs"));
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  await waitFor(() => expect(t.of("pw_repo_stop")[0]?.args).toEqual({ run: 60 }));
  await act(async () => fail("The listing was stopped."));
  expect(await screen.findByRole("alert")).toHaveTextContent("The listing was stopped.");
  expect(screen.getByRole("log", { name: "Run output" })).toHaveTextContent("reading the specs");
  await settle();
  expect(t.listings()).toEqual(["qa_blue"]);
});

test("a search opens its matches, the filter keeps only cases with no test, and both are announced", async () => {
  mount();
  await screen.findByText("Checked against the tests of qa_blue.");
  fireEvent.change(screen.getByRole("textbox", { name: "Search test cases" }), { target: { value: "land" } });
  expect(await screen.findByText("Land a kite")).toBeInTheDocument();
  expect(screen.queryByText("Fly a kite")).not.toBeInTheDocument();
  expect(screen.getByText("1 case of the record matches.")).toHaveAttribute("role", "status");
  fireEvent.change(screen.getByRole("textbox", { name: "Search test cases" }), { target: { value: "" } });
  await waitFor(() => expect(screen.queryByText("Land a kite")).not.toBeInTheDocument());
  const filter = screen.getByRole("button", { name: "No test" });
  fireEvent.click(filter);
  expect(filter).toHaveAttribute("aria-pressed", "true");
  expect(await screen.findByText("Land a kite")).toBeInTheDocument();
  expect(screen.queryByText("Fly a kite")).not.toBeInTheDocument();
  expect(screen.queryByText("a stray test")).not.toBeInTheDocument();
});

test("a module shows 50 cases until Show all, and a search does not draw every case", async () => {
  const many = Array.from({ length: 600 }, (_, i) => kase(1000 + i, `Case ${i}`, { module: ["sl", `m${String(i % 10)}`] }));
  mount({ env: "", coverage: () => ({ cases: many, unrecorded: [], listed: false, skipped: 0 }) });
  const rows = () => document.querySelectorAll("[data-case]").length;
  fireEvent.click(await module(/^sl \/ m0/));
  expect(rows()).toBe(50);
  fireEvent.click(screen.getByRole("button", { name: "Show all 60" }));
  expect(rows()).toBe(60);
  fireEvent.change(screen.getByRole("textbox", { name: "Search test cases" }), { target: { value: "case" } });
  await waitFor(() => expect(rows()).toBe(200));
  expect(await module(/^sl \/ m9/)).toHaveAttribute("aria-expanded", "false");
});

test("the Overview lists the modules with their specs, and says what comes later", async () => {
  openNewTabForTests("overview");
  const t = mount();
  const list = await screen.findByRole("list", { name: "Modules and their specs" });
  expect(list).toHaveTextContent("sl / admin / kites3 specs");
  expect(list).toHaveTextContent("sl / self / gates1 spec");
  expect(screen.getByText(/Accounts and Sync for this repo come later/)).toBeInTheDocument();
  expect(await screen.findByText("All good")).toBeInTheDocument();
  expect(t.of("pw_new_coverage")).toHaveLength(0);
});

test("the health line names a missing node_modules and Node, and leaves the environment to its badge", async () => {
  openNewTabForTests("overview");
  mount({ env: "", overview: { ...OVERVIEW, health: ["NoNodeModules", "NoNode", "NoEnvironment"] } });
  const health = await screen.findByRole("status", { name: "Repo health" });
  expect(health).toHaveTextContent("No node_modules");
  expect(health).toHaveTextContent("Node not found");
  expect(health).not.toHaveTextContent("No environment");
  expect(screen.getByText("No environment chosen")).toBeInTheDocument();
});

test("with only the environment missing, the health line does not claim all is good", async () => {
  openNewTabForTests("overview");
  mount({ env: "", overview: { ...OVERVIEW, health: ["NoEnvironment"] } });
  await screen.findByRole("list", { name: "Modules and their specs" });
  expect(screen.queryByRole("status", { name: "Repo health" })).not.toBeInTheDocument();
});
