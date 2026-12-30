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
import { forgetAsksForTests } from "../../../src/screens/Playwright/asks";
import Playwright from "../../../src/screens/Playwright/index";
import { openNewTabForTests } from "../../../src/screens/Playwright/NewRepo";

const opened = vi.hoisted(() => vi.fn(async (_url: string) => {}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: opened }));

const CLONE = "C:/repos/new";

beforeEach(() => {
  clearCache();
  forgetAsksForTests();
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
  stopAsk?: () => unknown;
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
      if (cmd === "pw_stop_ask") return opts.stopAsk?.() ?? true;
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

test("a failed listing keeps the record, says why above it, and only Refresh lists again", async () => {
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
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await screen.findByText("Checked against the tests of qa_blue.");
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  expect(t.listings()).toEqual(["qa_blue", "qa_blue refresh"]);
});

test("shown again or switched back to, the environment is asked again, never as a refresh", async () => {
  const t = mount();
  await screen.findByText("Checked against the tests of qa_blue.");
  openTab("Overview");
  openTab("Coverage");
  await waitFor(() => expect(t.listings()).toEqual(["qa_blue", "qa_blue"]));
  t.leave();
  t.comeBack();
  await waitFor(() => expect(t.listings()).toEqual(["qa_blue", "qa_blue", "qa_blue"]));
  await t.setEnv("qa_green");
  await screen.findByText("Checked against the tests of qa_green.");
  await t.setEnv("qa_blue");
  await waitFor(() => expect(t.listings()).toEqual(["qa_blue", "qa_blue", "qa_blue", "qa_green", "qa_blue"]));
});

test("a change to the profile alone is seen when Coverage is next shown, and not while it is hidden", async () => {
  let title = "before";
  const t = mount({
    coverage: (a) =>
      a.env === null ? RECORD : { ...answer(a.env), cases: [kase(11, "Fly a kite", { tests: [{ file: "specs/a.spec.ts", title, here: "Yes" }] })] },
  });
  await screen.findByText("Checked against the tests of qa_blue.");
  fireEvent.click(await module(KITES));
  expect(screen.getByText("before")).toBeInTheDocument();
  openTab("Overview");
  // profiles/qa_blue/profile.json changed: no spec file did.
  title = "after";
  await settle();
  expect(t.listings()).toEqual(["qa_blue"]);
  openTab("Coverage");
  expect(await screen.findByText("after")).toBeInTheDocument();
  expect(t.of("pw_repo_specs_status")).toHaveLength(0);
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
  await settle();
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

/** The ask of the latest listing of `env`. */
const askOf = (t: ReturnType<typeof mount>, env: string) => {
  const mine = t.of("pw_new_coverage").filter((c) => c.args.env === env);
  return mine[mine.length - 1].args.ask as string;
};
const say = (run: number, line: string, env: string, ask: string | null) => act(async () => void (await emit("pw-output", { run, line, env, ask })));
const outputLog = () => screen.getByRole("log", { name: "Run output" });
const stops = (t: ReturnType<typeof mount>) => t.of("pw_stop_ask").map((c) => c.args.ask);

test("while listing there is one status and Stop; the output shows after a failure, and Stop ends this view's ask", async () => {
  let fail: (e: unknown) => void = () => {};
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : new Promise((_, r) => (fail = r))) });
  await screen.findByText("Checking which tests run in qa_blue");
  const region = await panel();
  expect(within(region).getAllByRole("status").filter((s) => s.textContent)).toHaveLength(1);
  expect(screen.queryByRole("log", { name: "Run output" })).not.toBeInTheDocument();
  const ask = askOf(t, "qa_blue");
  await say(60, "reading the specs", "qa_blue", ask);
  await say(61, "somebody else's line", "qa_blue", "not-ours");
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  await waitFor(() => expect(stops(t)).toContain(ask));
  expect(new Set(stops(t))).toEqual(new Set([ask]));
  expect(t.of("pw_repo_stop")).toEqual([]);
  await act(async () => fail("The listing was stopped."));
  expect(await screen.findByRole("alert")).toHaveTextContent("The listing was stopped.");
  expect(outputLog()).toHaveTextContent("reading the specs");
  expect(outputLog()).not.toHaveTextContent("somebody else's line");
  // A line that arrives just after the answer is this ask's still.
  await say(60, "the last line", "qa_blue", ask);
  await waitFor(() => expect(outputLog()).toHaveTextContent("the last line"));
  await settle();
  expect(t.listings()).toEqual(["qa_blue"]);
});

test("each environment keeps its own output, back and forth between two that fail", async () => {
  const fail: Record<string, (e: unknown) => void> = {};
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : new Promise((_, r) => (fail[a.env as string] = r))) });
  const failing = async (env: string, run: number) => {
    await screen.findByText(`Checking which tests run in ${env}`);
    await say(run, `output of ${env}`, env, askOf(t, env));
    await act(async () => fail[env](`${env} failed`));
    expect(await screen.findByRole("alert")).toHaveTextContent(`${env} failed`);
  };
  await failing("qa_blue", 60);
  await t.setEnv("qa_green");
  await failing("qa_green", 61);
  expect(outputLog()).toHaveTextContent("output of qa_green");
  expect(outputLog()).not.toHaveTextContent("output of qa_blue");
  await t.setEnv("qa_blue");
  await settle();
  expect(screen.getByRole("alert")).toHaveTextContent("qa_blue failed");
  expect(outputLog()).toHaveTextContent("output of qa_blue");
  expect(outputLog()).not.toHaveTextContent("output of qa_green");
  await t.setEnv("qa_green");
  await settle();
  expect(outputLog()).toHaveTextContent("output of qa_green");
  expect(t.listings()).toEqual(["qa_blue", "qa_green"]);
});

test("a refusal keeps the environment's last good answer under it, marked as from before", async () => {
  let refuse = false;
  mount({
    coverage: (a) => {
      if (a.env === null) return RECORD;
      if (refuse) throw "Refresh to try again.";
      return answer(a.env);
    },
  });
  await screen.findByText("Checked against the tests of qa_blue.");
  fireEvent.click(await module(KITES));
  refuse = true;
  openTab("Overview");
  openTab("Coverage");
  expect(await screen.findByRole("alert")).toHaveTextContent("Refresh to try again.");
  expect(screen.getByText("What is below is from before: qa_blue could not be checked now.")).toBeInTheDocument();
  expect(screen.queryByText(/Checked against/)).not.toBeInTheDocument();
  expect(screen.getByText("flies in qa_blue")).toBeInTheDocument();
  refuse = false;
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  expect(screen.queryByText(/is from before/)).not.toBeInTheDocument();
});

test("a record that cannot be read is said, the last good one kept, and its return reaches the environment", async () => {
  const BROKEN = "coverage-map.json could not be read.";
  let broken = false;
  let title = "Fly a kite";
  const titled = (c: Coverage): Coverage => ({ ...c, cases: c.cases.map((k) => (k.id === 11 ? { ...k, title } : k)) });
  mount({
    coverage: (a) => {
      if (broken) throw BROKEN;
      return titled(a.env === null ? RECORD : answer(a.env));
    },
  });
  await screen.findByText("Checked against the tests of qa_blue.");
  fireEvent.click(await module(KITES));
  broken = true;
  openTab("Overview");
  openTab("Coverage");
  expect(await screen.findByRole("alert")).toHaveTextContent(BROKEN);
  expect(screen.getByText("Fly a kite")).toBeInTheDocument();
  await settle();
  broken = false;
  title = "Fly two kites";
  openTab("Overview");
  openTab("Coverage");
  expect(await screen.findByText("Fly two kites")).toBeInTheDocument();
  expect(screen.getByText("flies in qa_blue")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

test("Show all moves focus to the first case it shows", async () => {
  const many = Array.from({ length: 53 }, (_, i) => kase(100 + i, `case ${i}`));
  mount({ env: "", coverage: () => ({ ...RECORD, cases: many }) });
  fireEvent.click(await module(KITES));
  const all = screen.getByRole("button", { name: "Show all 53" });
  all.focus();
  fireEvent.click(all);
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Open test case 150 in Azure DevOps" }));
});

test("with no list, a search that finds nothing says cases outside the record were not searched", async () => {
  mount({ env: "" });
  await module(KITES);
  fireEvent.change(screen.getByRole("textbox", { name: "Search test cases" }), { target: { value: "99" } });
  expect(await screen.findByText("No case of the record matches. Cases outside the record were not searched.")).toHaveAttribute("role", "status");
  expect(screen.queryByText("No case matches.")).not.toBeInTheDocument();
});

test("shown again while its ask is going, the environment is asked once more when that ends", async () => {
  const release: ((c: Coverage) => void)[] = [];
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : new Promise((r) => release.push(r))) });
  await screen.findByText("Checking which tests run in qa_blue");
  openTab("Overview");
  await settle();
  openTab("Coverage");
  await settle();
  expect(t.listings()).toEqual(["qa_blue"]);
  await act(async () => release[0](answer("qa_blue")));
  await waitFor(() => expect(t.listings()).toEqual(["qa_blue", "qa_blue"]));
  await act(async () => release[1](answer("qa_blue")));
  await settle();
  expect(t.listings()).toEqual(["qa_blue", "qa_blue"]);
});

test("switched away and back while asked, or the screen opened again, it is asked once more too", async () => {
  const release: ((c: Coverage) => void)[] = [];
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : a.env === "qa_blue" ? new Promise((r) => release.push(r)) : answer(a.env)) });
  await screen.findByText("Checking which tests run in qa_blue");
  await t.setEnv("qa_green");
  await screen.findByText("Checked against the tests of qa_green.");
  await t.setEnv("qa_blue");
  await settle();
  t.leave();
  t.comeBack();
  await screen.findByText("Checking which tests run in qa_blue");
  await settle();
  const blue = () => t.listings().filter((l) => l === "qa_blue").length;
  expect(blue()).toBe(1);
  await act(async () => release[0](answer("qa_blue")));
  await waitFor(() => expect(blue()).toBe(2));
});

test("with no list, the count of matches names none outside the record", async () => {
  mount({ env: "", coverage: () => ({ ...RECORD, unrecorded: [kase(99, "a kite stray", { module: [] })] }) });
  await module(KITES);
  fireEvent.change(screen.getByRole("textbox", { name: "Search test cases" }), { target: { value: "kite" } });
  expect(await screen.findByText("2 cases of the record match.")).toHaveAttribute("role", "status");
});

test("the overview is read again when shown", async () => {
  const t = mount();
  await screen.findByText("Checked against the tests of qa_blue.");
  openTab("Overview");
  await settle();
  const before = t.of("pw_new_overview").length;
  openTab("Coverage");
  openTab("Overview");
  await waitFor(() => expect(t.of("pw_new_overview").length).toBe(before + 1));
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

test("left again after being shown mid-ask, coming back asks once", async () => {
  const release: ((c: Coverage) => void)[] = [];
  const t = mount({ coverage: (a) => (a.env === null ? RECORD : new Promise((r) => release.push(r))) });
  await screen.findByText("Checking which tests run in qa_blue");
  for (const tab of ["Overview", "Coverage", "Overview"]) {
    openTab(tab);
    await settle();
  }
  await act(async () => release[0](answer("qa_blue")));
  await settle();
  openTab("Coverage");
  await settle();
  expect(t.listings()).toEqual(["qa_blue", "qa_blue"]);
});

test("a Stop that itself fails says so", async () => {
  const COULD_NOT = "The listing could not be stopped.";
  mount({
    coverage: (a) => (a.env === null ? RECORD : new Promise(() => {})),
    stopAsk: () => Promise.reject(COULD_NOT),
  });
  await screen.findByText("Checking which tests run in qa_blue");
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(COULD_NOT);
});
