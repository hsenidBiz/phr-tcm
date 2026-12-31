// The Playwright tab with a folder of the new repo: the switch, the
// environment, the Runner's rules for it, and that nothing of one repo or
// environment shows under another. Rust is mocked.

import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { AppSettings, ListedTest, PwReport, PwRunning, RepoEnvironment, RepoKind, RunStart } from "../../../src/bindings";
import { CACHE, cacheKeys, cacheRead, cacheStoredKeys, cacheWriteAtForTests, clearCache } from "../../../src/lib/cache";
import Playwright from "../../../src/screens/Playwright/index";
import { forgetAsksForTests } from "../../../src/screens/Playwright/asks";
import { openNewTabForTests } from "../../../src/screens/Playwright/NewRepo";
import { addStoppedRun, resetStoppedRunsForTests } from "../../../src/lib/stoppedRuns";

const pick = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pick, save: vi.fn() }));
const copied = vi.hoisted(() => vi.fn(async (_text: string) => {}));
vi.mock("../../../src/lib/clipboard", () => ({ copyText: copied }));

beforeEach(() => {
  clearCache();
  resetStoppedRunsForTests();
  openNewTabForTests("runner");
  forgetAsksForTests();
});
afterEach(() => {
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

const OLD_CLONE = "C:/repos/current";
const NEW_CLONE = "C:/repos/new";

const ENVS: RepoEnvironment[] = [
  { name: "qa_blue", state: "Ready", version: "7.1", shared: false },
  { name: "qa_green", state: "Ready", version: "7.2", shared: true },
  { name: "qa_grey", state: "NoFile", version: "", shared: false },
  { name: "qa_pink", state: "TwoFiles", version: "", shared: false },
  { name: "qa_teal", state: "BadProfile", version: "", shared: false },
];

function listed(title: string, over: Partial<ListedTest> = {}): ListedTest {
  const file = over.file ?? "specs/sl/admin/kites/kites.spec.ts";
  return {
    id: JSON.stringify([file, title]),
    path: ["sl", "admin", "kites"],
    spec: "kites",
    file,
    title,
    title_path: [title],
    line: 5,
    project: "chromium",
    ado_ids: [],
    not_runnable: null,
    last_result: null,
    ...over,
  };
}

const FLY = listed("flies a kite", { ado_ids: [11, 12] });
const LAND = listed("lands a kite");
const SETTING = listed("changes the wind setting", { not_runnable: "SettingsTest" });
const SIGNIN = listed("signs in at the gate", {
  not_runnable: "SignInTest",
  path: ["sl", "gate"],
  spec: "gate",
  file: "specs/sl/gate/gate.spec.ts",
});
const GREEN_ONLY = listed("counts green kites");
const OLD_TEST = listed("an old repo test", { file: "sl/a/specs/a.spec.ts", path: ["sl", "a"], spec: "a", project: "SL" });

const RUN_ID = "20261230T101500Z-abc123";
const RUN_2 = "20261230T111500Z-def456";
const report = (run_id: string, env: string, setup_failed = false): PwReport => ({
  run_id,
  env,
  stats: { passed: setup_failed ? 0 : 2, failed: 0, flaky: 0, skipped: 0, duration_ms: 1, setup_failed },
});

/** What the app shows for a new-repo run id: its start, in local time. */
function local(y: number, mo: number, d: number, h: number, mi: number, s: number) {
  const t = new Date(Date.UTC(y, mo - 1, d, h, mi, s));
  const two = (n: number) => String(n).padStart(2, "0");
  return `${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())} ${two(t.getHours())}:${two(t.getMinutes())}:${two(t.getSeconds())}`;
}

type Args = Record<string, unknown>;
type Opts = {
  env?: string;
  shown?: RepoKind;
  /** Neither folder but these. */
  folders?: { current?: string; new?: string };
  running?: PwRunning | null;
  start?: (args: Args) => RunStart | Promise<RunStart>;
  list?: (args: Args) => unknown;
  coverage?: (args: Args) => unknown;
  reportList?: () => unknown;
  choose?: (path: string) => Partial<AppSettings>;
  envs?: RepoEnvironment[];
  stopRun?: () => Promise<null>;
  preview?: () => Promise<unknown>;
};

function mount(opts: Opts = {}) {
  const calls: { cmd: string; args: Args }[] = [];
  let settings: AppSettings = {
    playwright_clone: opts.folders ? (opts.folders.current ?? "") : OLD_CLONE,
    playwright_new_clone: opts.folders ? (opts.folders.new ?? "") : NEW_CLONE,
    playwright_new_env: opts.env ?? "",
    playwright_shown: opts.shown ?? "New",
  };
  let reports: PwReport[] = [report("20261229T080000Z-000001", "qa_blue"), report("20261228T070000Z-000002", "qa_green")];
  let current: PwRunning | null = opts.running ?? null;
  let next = 40;
  mockIPC(
    (cmd, raw) => {
      const args = (raw ?? {}) as Args;
      calls.push({ cmd, args });
      if (cmd === "get_app_settings") return settings;
      if (cmd === "set_playwright_shown") return (settings = { ...settings, playwright_shown: args.kind as RepoKind });
      if (cmd === "set_playwright_new_env") return (settings = { ...settings, playwright_new_env: args.env as string });
      if (cmd === "choose_playwright_folder") return (settings = { ...settings, ...opts.choose!(args.path as string) });
      if (cmd === "pw_new_environments") return opts.envs ?? ENVS;
      if (cmd === "pw_repo_stop") return opts.stopRun?.() ?? null;
      if (cmd === "pw_repo_structure") return { features: [], generated_ids: [], user_keys: [], navigation_keys: [], health: [] };
      if (cmd === "pw_repo_specs_status") return { count: 0, fingerprint: "f", pipeline: { found: [], missing: [], fingerprint: "r" } };
      if (cmd === "pw_new_coverage" && opts.coverage && args.env !== null) return opts.coverage(args);
      if (cmd === "pw_list") {
        if (opts.list) return opts.list(args);
        const tests = args.env === null ? [OLD_TEST] : args.env === "qa_green" ? [GREEN_ONLY] : [FLY, LAND, SETTING, SIGNIN];
        return { tests, projects: ["chromium"], last_report: null, load_errors: [] };
      }
      if (cmd === "pw_reports") return opts.reportList?.() ?? (args.clone === NEW_CLONE ? reports : []);
      if (cmd === "pw_run") {
        if (opts.start) return opts.start(args);
        const env = args.env as string | null;
        if (env !== null && !args.confirm)
          return { kind: "ConfirmRun", env, count: (args.picked as string[]).length || 2, shared: env === "qa_green", debug: false, widened: null };
        next += 1;
        return { kind: "Started", run: next, command: "npx playwright test --project=chromium", summary: "1 selected · 1 matched", warnings: [], repo_run: env === null ? null : { run_id: next === 41 ? RUN_ID : RUN_2, env } };
      }
      if (cmd === "pw_preview") return opts.preview?.() ?? { run_list: "# one test", command: "npx playwright test --project=chromium", expected: 1, warnings: [] };
      if (cmd === "pw_cleanup_command") return `node clean.mjs --run ${args.runId as string} --env ${args.env as string}`;
      if (cmd === "pw_stop_ask") return true;
      if (cmd === "pw_repo_running") return current;
      return null;
    },
    { shouldMockEvents: true },
  );
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const draw = () =>
    render(
      <StrictMode>
        <QueryClientProvider client={client}>
          <Playwright org="acme" project="Web" />
        </QueryClientProvider>
      </StrictMode>,
    );
  let view = draw();
  return {
    /** The person leaves the tab, and comes back to it in the same app. */
    leave: () => view.unmount(),
    comeBack: () => void (view = draw()),
    calls,
    client,
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd),
    addReport: (r: PwReport) => (reports = [r, ...reports]),
    setRunning: (r: PwRunning | null) => (current = r),
    setEnv: async (env: string) => {
      settings = { ...settings, playwright_new_env: env };
      await act(() => client.invalidateQueries({ queryKey: ["app-settings"] }));
    },
  };
}

const GREEN_GOING = "A run in qa_green is going. Choose that environment to watch or stop it.";
const commandOf = (id: string, env = "qa_blue") => `node clean.mjs --run ${id} --env ${env}`;
const stoppedIds = () => cacheRead<string[]>(cacheKeys.pwStopped(NEW_CLONE, "qa_blue"), CACHE.picks.ttlMs) ?? [];
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const box = (name: string) => screen.getByRole("checkbox", { name });
const done = (run: number, code: number | null) => act(async () => void (await emit("pw-done", { run, code })));
const openEnvs = async () => {
  const trigger = screen.getByRole("combobox", { name: "Environment" });
  await waitFor(() => expect(trigger).toBeEnabled());
  fireEvent.click(trigger);
};
const chooseEnv = async (label: string) => {
  await openEnvs();
  fireEvent.click(screen.getByRole("option", { name: label }));
};
const newRun = (env: string): PwRunning => ({ run: 70, label: "npx playwright test", brief: false, kind: "New", env, repo_run: { run_id: RUN_ID, env }, ask: null });

/** Ticks the first test of qa_blue and starts it past the confirm. */
async function startRun() {
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Run picked (1)"));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Run in qa_blue" }));
  await waitFor(() => expect(button("Stop")).toBeEnabled());
}

test("the switch shows only with both folders, and is kept", async () => {
  const t = mount({ env: "qa_blue" });
  const group = await screen.findByRole("group", { name: "Repository" });
  expect(within(group).getByRole("button", { name: "New repo" })).toHaveAttribute("aria-pressed", "true");
  await screen.findByText("flies a kite");
  fireEvent.click(within(group).getByRole("button", { name: "Current repo" }));
  await waitFor(() => expect(t.of("set_playwright_shown")[0]?.args).toEqual({ kind: "Current" }));
  expect(await screen.findByRole("tab", { name: "Accounts" })).toBeInTheDocument();
  expect(screen.queryByRole("combobox", { name: "Environment" })).not.toBeInTheDocument();
  expect(screen.queryByText("flies a kite")).not.toBeInTheDocument();
});

test("with one folder there is no switch, whichever it is", async () => {
  mount({ folders: { current: OLD_CLONE }, shown: "New" });
  expect(await screen.findByRole("tab", { name: "Runner" })).toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Repository" })).not.toBeInTheDocument();
  expect(screen.queryByRole("combobox", { name: "Environment" })).not.toBeInTheDocument();
});

test("only the new folder: its own tabs, no Accounts, and no export environment until Sync is opened", async () => {
  const t = mount({ folders: { new: NEW_CLONE }, shown: "Current" });
  expect(await screen.findByRole("combobox", { name: "Environment" })).toBeInTheDocument();
  expect(screen.getByText(NEW_CLONE)).toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "Repository" })).not.toBeInTheDocument();
  expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Overview", "Runner", "Coverage", "Sync"]);
  expect(t.of("pw_repo_structure")).toHaveLength(0);
  expect(t.of("pw_repo_specs_status")).toHaveLength(0);
  expect(t.of("pw_export_env")).toHaveLength(0);
});

test("Choose saves the folder as whichever repo it is; a refusal changes nothing", async () => {
  pick.mockResolvedValue("D:/picked");
  const refusal = "That folder is not a Playwright repo the app knows.";
  let refuse = true;
  const t = mount({
    folders: { current: OLD_CLONE },
    choose: () => {
      if (refuse) throw refusal;
      return { playwright_new_clone: NEW_CLONE, playwright_shown: "New" };
    },
  });
  await screen.findByRole("tab", { name: "Runner" });
  fireEvent.click(button("Change"));
  expect(await screen.findByText(refusal)).toBeInTheDocument();
  expect(screen.getByText(OLD_CLONE)).toBeInTheDocument();
  refuse = false;
  fireEvent.click(button("Change"));
  expect(await screen.findByRole("combobox", { name: "Environment" })).toBeInTheDocument();
  expect(t.of("choose_playwright_folder")[1].args).toEqual({ path: "D:/picked" });
  expect(t.of("set_playwright_clone")).toHaveLength(0);
});

test("with no environment the Runner says to choose one and lists nothing", async () => {
  const t = mount();
  expect(await screen.findByText("Choose an environment above to list its tests.")).toBeInTheDocument();
  expect(screen.getByText("No environment chosen")).toBeInTheDocument();
  expect(button("Run all")).toBeDisabled();
  expect(button("Re-run failures")).toBeDisabled();
  expect(t.of("pw_list")).toHaveLength(0);
  expect(screen.queryByText(local(2026, 12, 29, 8, 0, 0))).not.toBeInTheDocument();
});

test("the environment list: unusable ones disabled with why; shared and version of the chosen one", async () => {
  const t = mount();
  await screen.findByText("Choose an environment above to list its tests.");
  await openEnvs();
  for (const name of ["qa_grey (not set up here)", "qa_pink (two settings files)", "qa_teal (profile cannot be read)"]) {
    expect(await screen.findByRole("option", { name })).toBeDisabled();
  }
  fireEvent.click(screen.getByRole("option", { name: "qa_green" }));
  await waitFor(() => expect(t.of("set_playwright_new_env")[0]?.args).toEqual({ env: "qa_green" }));
  expect(await screen.findByText("Shared with other people")).toBeInTheDocument();
  expect(screen.getByText("Version 7.2")).toBeInTheDocument();
  expect(await screen.findByText("counts green kites")).toBeInTheDocument();
  await chooseEnv("qa_blue");
  expect(await screen.findByText("flies a kite")).toBeInTheDocument();
  expect(screen.queryByText("counts green kites")).not.toBeInTheDocument();
  expect(screen.queryByText("Shared with other people")).not.toBeInTheDocument();
});

test("ticks and reports are kept per environment", async () => {
  // The same test is listed in both, as it is in the repo.
  mount({ env: "qa_blue", list: () => ({ tests: [FLY], projects: [], last_report: null, load_errors: [] }) });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  expect(button("Run picked (1)")).toBeEnabled();
  expect(await screen.findByText(local(2026, 12, 29, 8, 0, 0))).toBeInTheDocument();
  expect(screen.queryByText(local(2026, 12, 28, 7, 0, 0))).not.toBeInTheDocument();
  await chooseEnv("qa_green");
  await screen.findByText(local(2026, 12, 28, 7, 0, 0));
  await screen.findByText("flies a kite");
  expect(button("Run picked (0)")).toBeDisabled();
  expect(await screen.findByText(local(2026, 12, 28, 7, 0, 0))).toBeInTheDocument();
  expect(screen.queryByText(local(2026, 12, 29, 8, 0, 0))).not.toBeInTheDocument();
  await chooseEnv("qa_blue");
  await screen.findByText("flies a kite");
  await waitFor(() => expect(button("Run picked (1)")).toBeEnabled());
});

test("the ticks key names the environment, and the current repo's is unchanged", () => {
  expect(cacheKeys.pwTicks("C:/r")).toBe("pw-ticks:C:/r");
  expect(cacheKeys.pwTicks("C:/r", "qa_blue")).not.toBe(cacheKeys.pwTicks("C:/r", "qa_green"));
  expect(cacheKeys.pwTicks("C:/r", "qa_blue")).not.toBe(cacheKeys.pwTicks("C:/r"));
});

test("a list that answers after the environment changed stays under its own", async () => {
  let release: (v: unknown) => void = () => {};
  mount({
    env: "qa_blue",
    list: (a) =>
      a.env === "qa_blue"
        ? new Promise((r) => (release = r))
        : { tests: [GREEN_ONLY], projects: [], last_report: null, load_errors: [] },
  });
  await screen.findByText("Listing the tests…");
  await chooseEnv("qa_green");
  await screen.findByText("counts green kites");
  await act(async () => release({ tests: [FLY], projects: [], last_report: null, load_errors: [] }));
  expect(screen.queryByText("flies a kite")).not.toBeInTheDocument();
  expect(screen.getByText("counts green kites")).toBeInTheDocument();
});

test("a test that cannot be run alone is disabled with why, and ticks skip it", async () => {
  mount({ env: "qa_blue" });
  await screen.findByText("flies a kite");
  expect(box("Tick changes the wind setting")).toHaveAttribute("aria-disabled", "true");
  expect(screen.getByText("Changes a setting for the whole environment, so it cannot be run from here")).toBeInTheDocument();
  expect(screen.getByText("Signs in by itself, so it cannot be run from here")).toBeInTheDocument();
  // A branch with nothing runnable in it has nothing to tick.
  expect(box("Tick Gate")).toHaveAttribute("aria-disabled", "true");
  fireEvent.click(box("Tick SL"));
  expect(button("Run picked (2)")).toBeEnabled();
  expect(box("Tick SL")).toHaveAttribute("aria-checked", "true");
  expect(within(box("Tick SL").parentElement!).getByText("2/2")).toBeInTheDocument();
  expect(box("Tick changes the wind setting")).toHaveAttribute("aria-checked", "false");
  fireEvent.click(button("Clear"));
  fireEvent.click(button("Tick all"));
  expect(button("Run picked (2)")).toBeEnabled();
  // Not only hidden from the count: never ticked at all.
  expect(cacheRead<string[]>(cacheKeys.pwTicks(NEW_CLONE, "qa_blue"), CACHE.picks.ttlMs)?.sort()).toEqual([FLY.id, LAND.id].sort());
});

test("no run without the confirm; it names the environment, the number, the effect and sharing", async () => {
  const t = mount({ env: "qa_green" });
  await screen.findByText("counts green kites");
  fireEvent.click(box("Tick counts green kites"));
  fireEvent.click(button("Run picked (1)"));
  const dialog = await screen.findByRole("dialog", { name: "Run in qa_green?" });
  expect(dialog).toHaveTextContent("This runs 1 test in qa_green.");
  expect(dialog).toHaveTextContent("may end other people's sessions on them");
  expect(dialog).toHaveTextContent("can create and remove data there");
  expect(dialog).toHaveTextContent("Other people use qa_green too.");
  expect(t.of("pw_run").map((c) => [c.args.env, c.args.confirm])).toEqual([["qa_green", false]]);
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(t.of("pw_run")).toHaveLength(1);
  expect(button("Stop")).toBeDisabled();

  fireEvent.click(button("Run picked (1)"));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Run in qa_green" }));
  await waitFor(() => expect(t.of("pw_run").map((c) => c.args.confirm)).toEqual([false, false, true]));
  const log = screen.getByRole("log", { name: "Run output" });
  await waitFor(() => expect(log).toHaveTextContent("Environment: qa_green"));
});

test("an environment change closes the confirm, and nothing runs", async () => {
  const t = mount({ env: "qa_blue" });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Run picked (1)"));
  await screen.findByRole("dialog");
  await t.setEnv("qa_green");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(t.of("pw_run")).toHaveLength(1);
});

test("the switch and the environment wait for this Runner's run", async () => {
  mount({ env: "qa_blue" });
  await startRun();
  expect(button("Current repo")).toBeDisabled();
  expect(screen.getByRole("combobox", { name: "Environment" })).toBeDisabled();
  await done(41, 0);
  await waitFor(() => expect(button("Current repo")).toBeEnabled());
  expect(screen.getByRole("combobox", { name: "Environment" })).toBeEnabled();
});

test("a stopped run shows the clean-up command to copy, and keeps it for that environment only", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  await done(41, null);
  const command = `node clean.mjs --run ${RUN_ID} --env qa_blue`;
  expect(await screen.findByText(command)).toBeInTheDocument();
  expect(t.of("pw_cleanup_command")[0].args).toEqual({ runId: RUN_ID, env: "qa_blue" });
  expect(screen.getByText(/A stopped run also leaves no results, so Re-run failures uses the run before it/)).toBeInTheDocument();
  fireEvent.click(button(/^Copy the clean-up command/));
  await waitFor(() => expect(copied).toHaveBeenCalledWith(command));
  await chooseEnv("qa_green");
  await screen.findByText("counts green kites");
  expect(screen.queryByText(command)).not.toBeInTheDocument();
  expect(screen.queryByText("The run was stopped.")).not.toBeInTheDocument();
  await chooseEnv("qa_blue");
  expect(await screen.findByText(command)).toBeInTheDocument();
});

test("a failed sign-in says no test ran", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  t.addReport(report(RUN_ID, "qa_blue", true));
  await done(41, 1);
  const said = await screen.findAllByText("Sign-in or another setup step failed, so no test ran.");
  expect(said[0]).toHaveClass("text-danger");
  // Its report row says the same, not "0 passed".
  expect(said).toHaveLength(2);
  expect(screen.queryByText(/0 passed/)).not.toBeInTheDocument();
  await waitFor(() => expect(t.of("pw_open_report")[0]?.args).toEqual({ clone: NEW_CLONE, runId: RUN_ID }));
});

test("a preview names the environment and offers no copy", async () => {
  mount({ env: "qa_blue" });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Preview"));
  const preview = await screen.findByLabelText("Preview");
  expect(preview).toHaveTextContent("Would run 1 in qa_blue.");
  expect(preview).toHaveTextContent("For information");
  expect(within(preview).queryByRole("button")).not.toBeInTheDocument();
});

test("a refusal is shown as written", async () => {
  const refusal = "qa_blue is not set up here: the repo has no settings file for it.";
  mount({
    env: "qa_blue",
    start: () => {
      throw refusal;
    },
  });
  await screen.findByText("flies a kite");
  fireEvent.click(button("Run all"));
  expect(await screen.findByText(refusal)).toBeInTheDocument();
});

test("this environment's run, already going, is taken on", async () => {
  const t = mount({ env: "qa_blue", running: newRun("qa_blue") });
  await waitFor(() => expect(button("Stop")).toBeEnabled());
  await act(async () => void (await emit("pw-output", { run: 70, line: "blue line" })));
  await waitFor(() => expect(screen.getByRole("log", { name: "Run output" })).toHaveTextContent("blue line"));
  await done(70, null);
  expect(await screen.findByText(`node clean.mjs --run ${RUN_ID} --env qa_blue`)).toBeInTheDocument();
  expect(t.of("pw_cleanup_command")).toHaveLength(1);
});

test("another environment's run is not taken on", async () => {
  const t = mount({ env: "qa_blue", running: newRun("qa_green") });
  expect(await screen.findByText(GREEN_GOING)).toBeInTheDocument();
  await screen.findByText("flies a kite");
  for (const name of [/^Run picked/, "Run all", "Re-run failures", "Preview", "Stop"]) expect(button(name)).toBeDisabled();
  await act(async () => void (await emit("pw-output", { run: 70, line: "green line" })));
  await new Promise((r) => setTimeout(r, 30));
  expect(screen.getByRole("log", { name: "Run output" })).not.toHaveTextContent("green line");
  // The person can still go and look at it.
  expect(screen.getByRole("combobox", { name: "Environment" })).toBeEnabled();
  expect(button("Current repo")).toBeEnabled();
  t.setRunning(null);
  await done(70, 1);
  await waitFor(() => expect(button("Run all")).toBeEnabled());
  expect(screen.queryByText(/The run/)).not.toBeInTheDocument();
  expect(screen.queryByText(GREEN_GOING)).not.toBeInTheDocument();
});

for (const [shown, running, mine] of [
  ["New", { run: 70, label: "npx playwright test", brief: false, kind: "Current", env: null, repo_run: null, ask: null } as PwRunning, "flies a kite"],
  ["Current", newRun("qa_blue"), "Tests"],
] as const) {
  test(`the ${shown.toLowerCase()} repo's Runner does not take on the other repo's run`, async () => {
    mount({ env: "qa_blue", shown, running });
    if (shown === "Current") fireEvent.click(await screen.findByRole("tab", { name: "Runner" }));
    expect(await screen.findByText("A run in the other repo is going.")).toBeInTheDocument();
    await screen.findAllByText(mine, { exact: false });
    expect(button("Run all")).toBeDisabled();
    expect(button("Stop")).toBeDisabled();
    await act(async () => void (await emit("pw-output", { run: 70, line: "foreign line" })));
    await new Promise((r) => setTimeout(r, 30));
    expect(screen.getByRole("log", { name: "Run output" })).not.toHaveTextContent("foreign line");
  });
}

test("another environment's listing shows none of its output, and locks no switch", async () => {
  const t = mount({ env: "qa_blue", running: { run: 60, label: "npx playwright test", brief: true, kind: "New", env: "qa_green", repo_run: null, ask: null } });
  await screen.findByText("flies a kite");
  await waitFor(() => expect(button("Run all")).toBeDisabled());
  await act(async () => void (await emit("pw-output", { run: 60, line: "other listing" })));
  await new Promise((r) => setTimeout(r, 30));
  expect(screen.getByRole("log", { name: "Run output" })).not.toHaveTextContent("other listing");
  expect(screen.getByRole("combobox", { name: "Environment" })).toBeEnabled();
  t.setRunning(newRun("qa_green"));
  await done(60, 0);
  expect(await screen.findByText(GREEN_GOING)).toBeInTheDocument();
});

const listing = (env: string, ask: string | null = null, run = 60): PwRunning => ({ run, label: "npx playwright test", brief: true, kind: "New", env, repo_run: null, ask });
const line = (run: number, text: string, ask: string | null = null) => act(async () => void (await emit("pw-output", { run, line: text, ask, env: "qa_blue" })));
/** The ask of the first listing the screen made. */
const listAsk = (t: ReturnType<typeof mount>) => t.of("pw_list")[0].args.ask as string;
const outputLog = () => screen.getByRole("log", { name: "Run output" });
const LIST_FAILED = "Playwright could not list the tests (exit 1). The output panel shows what it said.";

test("the output of this environment's first listing reaches the panel, also when it fails", async () => {
  let fail: (e: unknown) => void = () => {};
  const t = mount({ env: "qa_blue", list: () => new Promise((_, r) => (fail = r)) });
  await screen.findByText("Listing the tests…");
  await waitFor(() => expect(t.of("pw_list").length).toBeGreaterThan(0));
  await line(60, "Error: the config cannot load", listAsk(t));
  await waitFor(() => expect(outputLog()).toHaveTextContent("Error: the config cannot load"));
  await act(async () => fail(LIST_FAILED));
  expect(await screen.findByText(LIST_FAILED)).toBeInTheDocument();
  // A line that arrives just after the answer is this ask's still.
  await line(60, "at the second line", listAsk(t));
  await waitFor(() => expect(outputLog()).toHaveTextContent("at the second line"));
});

test("another ask's output is not shown while this one's list is waited for, and Stop leaves it", async () => {
  const t = mount({ env: "qa_blue", list: () => new Promise(() => {}) });
  await screen.findByText("Listing the tests…");
  await waitFor(() => expect(t.of("pw_list").length).toBeGreaterThan(0));
  // Coverage's listing of the same environment holds the slot.
  t.setRunning(listing("qa_blue", "coverage-ask"));
  await line(60, "coverage output", "coverage-ask");
  await new Promise((r) => setTimeout(r, 50));
  expect(outputLog()).not.toHaveTextContent("coverage output");
  fireEvent.click(button("Stop"));
  await waitFor(() => expect(t.of("pw_stop_ask").length).toBeGreaterThan(0));
  expect(new Set(t.of("pw_stop_ask").map((c) => c.args.ask))).toEqual(new Set([listAsk(t)]));
  expect(t.of("pw_repo_stop")).toEqual([]);
});

test("this environment's listing still unanswered on return is this screen's own", async () => {
  const t = mount({ env: "qa_blue", list: () => new Promise(() => {}) });
  await screen.findByText("Listing the tests…");
  await waitFor(() => expect(t.of("pw_list").length).toBeGreaterThan(0));
  t.leave();
  t.setRunning(listing("qa_blue", listAsk(t)));
  t.comeBack();
  await waitFor(() => expect(button("Stop")).toBeEnabled());
  await line(60, "listing this environment", listAsk(t));
  await waitFor(() => expect(outputLog()).toHaveTextContent("listing this environment"));
  expect(screen.queryByText("Tests are being listed elsewhere.")).not.toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Environment" })).toBeDisabled());
  fireEvent.click(button("Stop"));
  await waitFor(() => expect(t.of("pw_stop_ask").map((c) => c.args.ask)).toContain(listAsk(t)));
});

test("Coverage's Stop, while the Runner lists, stops Coverage's ask alone", async () => {
  const t = mount({ env: "qa_blue", list: () => new Promise(() => {}), coverage: () => new Promise(() => {}) });
  await screen.findByText("Listing the tests…");
  await waitFor(() => expect(t.of("pw_list").length).toBeGreaterThan(0));
  fireEvent.click(screen.getByRole("tab", { name: "Coverage" }));
  await screen.findByText("Checking which tests run in qa_blue");
  fireEvent.click(within(screen.getByRole("region", { name: "Coverage" })).getByRole("button", { name: "Stop" }));
  await waitFor(() => expect(t.of("pw_stop_ask").length).toBeGreaterThan(0));
  const theirs = t.of("pw_new_coverage").filter((c) => c.args.env === "qa_blue")[0].args.ask;
  expect(new Set(t.of("pw_stop_ask").map((c) => c.args.ask))).toEqual(new Set([theirs]));
  expect(theirs).not.toBe(listAsk(t));
});

test("Stop while the reports are still being read starts no run", async () => {
  let read: (r: PwReport[]) => void = () => {};
  const t = mount({ env: "qa_blue", reportList: () => new Promise<PwReport[]>((r) => (read = r)) });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Run picked (1)"));
  await waitFor(() => expect(button("Stop")).toBeEnabled());
  fireEvent.click(button("Stop"));
  await waitFor(() => expect(t.of("pw_stop_ask")).toHaveLength(1));
  await act(async () => read([]));
  expect(await screen.findByText("The run was stopped.")).toBeInTheDocument();
  expect(t.of("pw_run")).toEqual([]);
});

// ---- Stopped runs ------------------------------------------------------------

test("a later run keeps the earlier stopped run's command, and a second stop adds to it", async () => {
  mount({ env: "qa_blue" });
  await startRun();
  fireEvent.click(button("Stop"));
  // Recorded when Stop is accepted, before the end arrives.
  expect(await screen.findByText(commandOf(RUN_ID))).toBeInTheDocument();
  await done(41, null);

  fireEvent.click(button("Run picked (1)"));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Run in qa_blue" }));
  await waitFor(() => expect(button("Stop")).toBeEnabled());
  expect(screen.getByText(commandOf(RUN_ID))).toBeInTheDocument();
  fireEvent.click(button("Stop"));
  expect(await screen.findByText(commandOf(RUN_2))).toBeInTheDocument();
  await done(42, null);
  expect(screen.getByText(commandOf(RUN_ID))).toBeInTheDocument();
  expect(stoppedIds()).toEqual([RUN_2, RUN_ID]);
});

test("leaving right after Stop, before anything answers, loses nothing", async () => {
  let accept: (v: null) => void = () => {};
  const t = mount({ env: "qa_blue", stopRun: () => new Promise((r) => (accept = r)) });
  await startRun();
  fireEvent.click(button("Stop"));
  await waitFor(() => expect(t.of("pw_repo_stop")).toHaveLength(1));
  t.leave();
  await act(async () => accept(null));
  expect(stoppedIds()).toEqual([RUN_ID]);
  t.comeBack();
  expect(await screen.findByText(commandOf(RUN_ID))).toBeInTheDocument();
});

test("what the cache holds is shown, newest first, until each is dismissed; another environment or folder is apart", async () => {
  addStoppedRun(NEW_CLONE, "qa_blue", RUN_ID);
  addStoppedRun(NEW_CLONE, "qa_blue", RUN_2);
  addStoppedRun(NEW_CLONE, "qa_green", "20261230T121500Z-aaaaaa");
  addStoppedRun("C:/repos/another", "qa_blue", "20261230T131500Z-bbbbbb");
  mount({ env: "qa_blue" });
  const note = await screen.findByRole("region", { name: "Stopped runs" });
  expect(within(note).getByRole("status")).toHaveTextContent(/^A stopped run in qa_blue does not reach/);
  await within(note).findByText(commandOf(RUN_2));
  expect(within(note).getAllByRole("listitem").map((li) => li.querySelector("code")?.textContent)).toEqual([commandOf(RUN_2), commandOf(RUN_ID)]);
  expect(note).not.toHaveTextContent("aaaaaa");
  expect(note).not.toHaveTextContent("bbbbbb");
  fireEvent.click(within(note).getAllByRole("button", { name: /^Done/ })[0]);
  await waitFor(() => expect(screen.queryByText(commandOf(RUN_2))).not.toBeInTheDocument());
  expect(screen.getByText(commandOf(RUN_ID))).toBeInTheDocument();
  expect(stoppedIds()).toEqual([RUN_ID]);
});

test("only the newest twenty stopped runs are kept", () => {
  for (let i = 0; i < 25; i++) addStoppedRun(NEW_CLONE, "qa_blue", `run-${i}`);
  expect(stoppedIds()).toHaveLength(20);
  expect(stoppedIds()[0]).toBe("run-24");
});

test("a Stop that came too late takes its entry away again", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  fireEvent.click(button("Stop"));
  await screen.findByText(commandOf(RUN_ID));
  t.addReport(report(RUN_ID, "qa_blue"));
  await done(41, 0);
  await waitFor(() => expect(screen.queryByText(commandOf(RUN_ID))).not.toBeInTheDocument());
  expect(stoppedIds()).toEqual([]);
});

// ---- Runs that end while the person is elsewhere -----------------------------

test("a run that ended while the person was away is listed on return", async () => {
  const t = mount({ env: "qa_blue" });
  await screen.findByText(local(2026, 12, 29, 8, 0, 0));
  t.leave();
  t.addReport(report(RUN_ID, "qa_blue", true));
  t.comeBack();
  expect(await screen.findByText(local(2026, 12, 30, 10, 15, 0))).toBeInTheDocument();
  expect(screen.getByText("Sign-in or another setup step failed, so no test ran.")).toBeInTheDocument();
});

test("another run ending reads the reports again", async () => {
  const t = mount({ env: "qa_blue", running: newRun("qa_green") });
  await screen.findByText(GREEN_GOING);
  await screen.findByText(local(2026, 12, 29, 8, 0, 0));
  t.addReport(report(RUN_ID, "qa_blue", true));
  t.setRunning(null);
  await done(70, 1);
  expect(await screen.findByText(local(2026, 12, 30, 10, 15, 0))).toBeInTheDocument();
});

// ---- Locks and their reasons -------------------------------------------------

const FOLDER_LOCKED = "A run of the new repo is going. The folder can be changed when it ends.";
const CHOICE_LOCKED = "The repo and environment can be changed when what is going here has finished.";
const BOTH_LOCKED = "The folder, repo and environment can be changed when what is going here has finished.";

test("Change waits for a new-repo run, and says why, as does the locked choice", async () => {
  mount({ env: "qa_blue" });
  await startRun();
  expect(button("Change")).toBeDisabled();
  // One line for both locks.
  expect(button("Change")).toHaveAccessibleDescription(BOTH_LOCKED);
  expect(screen.getByRole("combobox", { name: "Environment" })).toHaveAccessibleDescription(BOTH_LOCKED);
  expect(screen.getAllByText(BOTH_LOCKED)).toHaveLength(1);
  expect(screen.queryByText(CHOICE_LOCKED)).not.toBeInTheDocument();
  await done(41, 0);
  await waitFor(() => expect(button("Change")).toBeEnabled());
  expect(screen.queryByText(BOTH_LOCKED)).not.toBeInTheDocument();
});

test("Change waits for a new-repo run of another environment too", async () => {
  mount({ env: "qa_blue", running: newRun("qa_green") });
  await screen.findByText(GREEN_GOING);
  expect(button("Change")).toBeDisabled();
});

test("Change opens no folder picker while a new-repo run goes that this screen has not seen", async () => {
  const t = mount({ env: "qa_blue", shown: "Current", running: newRun("qa_blue") });
  await screen.findByRole("tab", { name: "Overview" });
  fireEvent.click(button("Change"));
  expect(await screen.findByText(FOLDER_LOCKED)).toBeInTheDocument();
  expect(pick).not.toHaveBeenCalled();
  expect(t.of("choose_playwright_folder")).toHaveLength(0);
});

for (const [shown, kind, said] of [
  ["New", "Current", "The other repo's tests are being listed."],
  ["New", "New", "Tests are being listed elsewhere."],
] as const) {
  test(`a listing elsewhere is named (${kind})`, async () => {
    mount({ env: "qa_blue", shown, running: { run: 60, label: "npx playwright test", brief: true, kind, env: kind === "New" ? "qa_green" : null, repo_run: null, ask: null } });
    expect(await screen.findByText(said)).toHaveAttribute("role", "status");
  });
}

test("an environment that is gone counts as none chosen", async () => {
  const t = mount({ env: "qa_removed" });
  expect(await screen.findByText("No environment chosen")).toBeInTheDocument();
  expect(await screen.findByText("Choose an environment above to list its tests.")).toBeInTheDocument();
  expect(button("Run all")).toBeDisabled();
  expect(t.of("set_playwright_new_env")).toHaveLength(0);
});

test("with no environment ready, one line says so", async () => {
  mount({ envs: ENVS.filter((e) => e.state !== "Ready") });
  expect(await screen.findByText("No environment of the repo is ready here. Each one says why in the list.")).toBeInTheDocument();
});

test("the result, the stopped runs and an error are announced", async () => {
  mount({
    env: "qa_blue",
    start: () => {
      throw "Refused.";
    },
  });
  await screen.findByText("flies a kite");
  fireEvent.click(button("Run all"));
  expect(await screen.findByText("Refused.")).toHaveAttribute("role", "alert");
});

test("the result line is announced", async () => {
  mount({ env: "qa_blue" });
  await startRun();
  await done(41, 0);
  expect(await screen.findByText("The run passed.")).toHaveAttribute("role", "status");
});

for (const how of ["Cancel", "Escape"]) {
  test(`${how} in the confirm returns focus to the button that opened it`, async () => {
    let ask: (r: RunStart) => void = () => {};
    mount({ env: "qa_blue", start: () => new Promise<RunStart>((r) => (ask = r)) });
    await screen.findByText("flies a kite");
    const opener = button("Run all");
    opener.focus();
    fireEvent.click(opener);
    await waitFor(() => expect(opener).toBeDisabled());
    // A browser drops focus from a button that is disabled; jsdom does not.
    // (jsdom will not blur a disabled button, so focus is taken off it by way
    // of another field.)
    const elsewhere = document.body.appendChild(document.createElement("input"));
    elsewhere.focus();
    elsewhere.remove();
    expect(document.activeElement).toBe(document.body);
    await act(async () => ask({ kind: "ConfirmRun", env: "qa_blue", count: 2, shared: false, debug: false, widened: null }));
    const dialog = await screen.findByRole("dialog");
    if (how === "Cancel") fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    else fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(document.activeElement).toBe(button("Run all")));
  });
}

test("a box that cannot be ticked points at its reason", async () => {
  mount({ env: "qa_blue" });
  await screen.findByText("flies a kite");
  expect(box("Tick changes the wind setting")).toHaveAccessibleDescription(
    "Changes a setting for the whole environment, so it cannot be run from here",
  );
});

test("a ticked test that later cannot run alone is not counted or sent", async () => {
  let changed = false;
  const t = mount({
    env: "qa_blue",
    list: () => ({
      tests: [FLY, changed ? { ...LAND, not_runnable: "SettingsTest" } : LAND],
      projects: [],
      last_report: null,
      load_errors: [],
    }),
  });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(box("Tick lands a kite"));
  expect(button("Run picked (2)")).toBeEnabled();
  changed = true;
  fireEvent.click(button("Refresh the test list"));
  await waitFor(() => expect(button("Run picked (1)")).toBeEnabled());
  expect(box("Tick lands a kite")).toHaveAttribute("aria-checked", "false");
  fireEvent.click(button("Run picked (1)"));
  await screen.findByRole("dialog");
  expect(t.of("pw_run")[0].args.picked).toEqual([FLY.id]);
});

test("the current repo still shows a list refused while another command runs", async () => {
  let busy = false;
  const refusal = "npx playwright test is still running. Stop it, or wait for it to finish, before starting another.";
  const t = mount({
    shown: "Current",
    list: () => {
      if (busy) throw refusal;
      return { tests: [OLD_TEST], projects: [], last_report: null, load_errors: [] };
    },
  });
  fireEvent.click(await screen.findByRole("tab", { name: "Runner" }));
  await screen.findByText("an old repo test");
  busy = true;
  await act(() => t.client.invalidateQueries({ queryKey: ["pw-tests"] }));
  expect(await screen.findByText(refusal)).toBeInTheDocument();
});

test("a preview locks the choice with its reason, and no line moves the header", async () => {
  mount({ env: "qa_blue", preview: () => new Promise(() => {}) });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Preview"));
  await waitFor(() => expect(button("Current repo")).toBeDisabled());
  expect(button("Current repo")).toHaveAccessibleDescription(CHOICE_LOCKED);
  expect(screen.getByRole("combobox", { name: "Environment" })).toHaveAccessibleDescription(CHOICE_LOCKED);
  await new Promise((r) => setTimeout(r, 1200));
  expect(screen.getByText(CHOICE_LOCKED)).toHaveClass("sr-only");
});

test("a listing that lasts gets the visible line", async () => {
  let hold = false;
  mount({
    env: "qa_blue",
    list: () => (hold ? new Promise(() => {}) : { tests: [FLY], projects: [], last_report: null, load_errors: [] }),
  });
  await screen.findByText("flies a kite");
  hold = true;
  fireEvent.click(button("Refresh the test list"));
  await waitFor(() => expect(button("Current repo")).toBeDisabled());
  expect(screen.getByText(CHOICE_LOCKED)).toHaveClass("sr-only");
  await waitFor(() => expect(screen.getByText(CHOICE_LOCKED)).not.toHaveClass("sr-only"), { timeout: 3000 });
});

test("asking before a run shows no line while it is asked", async () => {
  mount({ env: "qa_blue", start: () => new Promise<RunStart>(() => {}) });
  await screen.findByText("flies a kite");
  fireEvent.click(button("Run all"));
  await waitFor(() => expect(button("Change")).toBeDisabled());
  expect(button("Change")).toHaveAccessibleDescription(BOTH_LOCKED);
  expect(screen.getByText(BOTH_LOCKED)).toHaveClass("sr-only");
});

test("the refusal to change folder goes when that run ends", async () => {
  const t = mount({ env: "qa_blue", shown: "Current", running: newRun("qa_blue") });
  await screen.findByRole("tab", { name: "Overview" });
  fireEvent.click(button("Change"));
  expect(await screen.findByText(FOLDER_LOCKED)).toBeInTheDocument();
  t.setRunning(null);
  await done(70, 0);
  await waitFor(() => expect(screen.queryByText(FOLDER_LOCKED)).not.toBeInTheDocument());
});

test("the environment list is read again when the new repo becomes the one shown", async () => {
  const t = mount({ env: "qa_blue" });
  await screen.findByText("flies a kite");
  fireEvent.click(button("Current repo"));
  await screen.findByRole("tab", { name: "Overview" });
  const before = t.of("pw_new_environments").length;
  await waitFor(() => expect(button("New repo")).toBeEnabled());
  fireEvent.click(button("New repo"));
  await waitFor(() => expect(t.of("pw_new_environments").length).toBe(before + 1));
});

test("a stopped run kept for more than a year is still shown", async () => {
  cacheWriteAtForTests(cacheKeys.pwStopped(NEW_CLONE, "qa_blue"), [RUN_ID], Date.now() - 800 * 24 * 60 * 60 * 1000);
  mount({ env: "qa_blue" });
  expect(await screen.findByText(commandOf(RUN_ID))).toBeInTheDocument();
});

test("with the cache off (sample data) a stopped run is still shown, and nothing is stored", async () => {
  localStorage.setItem("tcm-v2-dev-demo", "on");
  mount({ env: "qa_blue" });
  await startRun();
  await done(41, null);
  expect(await screen.findByText(commandOf(RUN_ID))).toBeInTheDocument();
  expect(cacheStoredKeys().filter((k) => k.startsWith("pw-stopped:"))).toEqual([]);
});

// A run cut off by closing the app, an update or a crash never says it ended,
// so its clean-up command is kept from the moment it starts.

const notes = () => screen.queryByRole("region", { name: "Stopped runs" });
/** Waits until a screen just opened has had what it needs to show notes. */
const settled = async (t: ReturnType<typeof mount>) => {
  await screen.findByText("flies a kite");
  await waitFor(() => expect(t.of("pw_repo_running").length).toBeGreaterThan(0));
  await act(() => new Promise((r) => setTimeout(r, 20)));
};
const shownNote = async (run = RUN_ID, env = "qa_blue") =>
  within(await screen.findByRole("region", { name: "Stopped runs" })).findByText(commandOf(run, env));

test("a run is kept as soon as it starts, and a restart shows its clean-up command", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  expect(stoppedIds()).toEqual([RUN_ID]);
  expect(notes()).not.toBeInTheDocument();

  t.leave();
  resetStoppedRunsForTests();
  t.client.clear();
  t.comeBack();
  await shownNote();
});

test.each([
  ["passed", 0],
  ["failed", 1],
])("a run that %s leaves no note", async (_name, code) => {
  mount({ env: "qa_blue" });
  await startRun();
  await done(41, code as number);
  await waitFor(() => expect(stoppedIds()).toEqual([]));
  expect(notes()).not.toBeInTheDocument();
});

test("a run still going when the screen comes back shows no note, then or after it ends", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  t.leave();
  t.setRunning({ ...newRun("qa_blue"), run: 41 });
  t.comeBack();
  await settled(t);
  await waitFor(() => expect(button("Stop")).toBeEnabled());
  expect(notes()).not.toBeInTheDocument();
  t.setRunning(null);
  await done(41, 0);
  await waitFor(() => expect(stoppedIds()).toEqual([]));
  expect(notes()).not.toBeInTheDocument();
});

test("no note shows before the first answer about what is running", async () => {
  addStoppedRun(NEW_CLONE, "qa_blue", RUN_ID);
  let answer!: (r: PwRunning | null) => void;
  const t = mount({ env: "qa_blue" });
  t.setRunning(new Promise<PwRunning | null>((r) => (answer = r)) as unknown as PwRunning);
  await settled(t);
  expect(notes()).not.toBeInTheDocument();
  await act(async () => answer(null));
  await shownNote();
});

test("a run that failed in sign-in while the screen was away shows no note", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  t.leave();
  t.addReport(report(RUN_ID, "qa_blue", true));
  t.comeBack();
  await settled(t);
  await waitFor(() => expect(stoppedIds()).toEqual([]));
  expect(notes()).not.toBeInTheDocument();
});

test("a run found going and then lost, as after a window reload, keeps its command", async () => {
  const t = mount({ env: "qa_blue", running: { ...newRun("qa_blue"), run: 41 } });
  await waitFor(() => expect(stoppedIds()).toEqual([RUN_ID]));
  expect(notes()).not.toBeInTheDocument();
  t.leave();
  t.setRunning(null);
  t.comeBack();
  await shownNote();
});

test("a cut-off run's note stays with its own environment", async () => {
  const t = mount({ env: "qa_blue" });
  await startRun();
  t.leave();
  await t.setEnv("qa_green");
  t.comeBack();
  await screen.findByText("counts green kites");
  await act(() => new Promise((r) => setTimeout(r, 20)));
  expect(notes()).not.toBeInTheDocument();
  expect(cacheRead<string[]>(cacheKeys.pwStopped(NEW_CLONE, "qa_green"), CACHE.picks.ttlMs)).toBeNull();
  await t.setEnv("qa_blue");
  await shownNote();
});

/** Presses Run, past the confirm, with the start left unanswered. */
async function pressRun() {
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Run picked (1)"));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Run in qa_blue" }));
}

/** A first press answers with the confirm; the confirmed one waits for `answer`. */
function heldStart() {
  let answer!: () => void;
  const held = new Promise<RunStart>((r) => {
    answer = () => r({ kind: "Started", run: 41, command: "npx playwright test", summary: "1 selected · 1 matched", warnings: [], repo_run: { run_id: RUN_ID, env: "qa_blue" } });
  });
  const start = (args: Args): RunStart | Promise<RunStart> =>
    args.confirm ? held : { kind: "ConfirmRun", env: "qa_blue", count: 1, shared: false, debug: false, widened: null };
  return { start, answer: () => act(async () => answer()) };
}

test("Stop before the run answers, then leaving at once, still keeps the command", async () => {
  const h = heldStart();
  const t = mount({ env: "qa_blue", start: h.start });
  await pressRun();
  await waitFor(() => expect(t.of("pw_run")).toHaveLength(2));
  fireEvent.click(button("Stop"));
  t.leave();
  await h.answer();
  expect(stoppedIds()).toEqual([RUN_ID]);
  t.comeBack();
  await shownNote();
});

test("a run whose start answers after the screen came back shows no note", async () => {
  const h = heldStart();
  const t = mount({ env: "qa_blue", start: h.start });
  await pressRun();
  await waitFor(() => expect(t.of("pw_run")).toHaveLength(2));
  t.leave();
  t.comeBack();
  await settled(t);
  t.setRunning({ ...newRun("qa_blue"), run: 41 });
  await h.answer();
  await waitFor(() => expect(button("Stop")).toBeEnabled());
  await act(() => new Promise((r) => setTimeout(r, 20)));
  expect(notes()).not.toBeInTheDocument();
});

test("a run that ends by itself does not push out a note still to be done", async () => {
  const old = Array.from({ length: 20 }, (_, i) => `20261201T0000${String(i).padStart(2, "0")}Z-aaaaaa`);
  for (const id of old) addStoppedRun(NEW_CLONE, "qa_blue", id);
  mount({ env: "qa_blue" });
  await startRun();
  await done(41, 0);
  await waitFor(() => expect(stoppedIds()).not.toContain(RUN_ID));
  expect([...stoppedIds()].sort()).toEqual(old);
});

const WHY = "a picked title contains > and Playwright can only run its whole file";

test.each([
  ["Run picked (1)", `You picked 1 test. This runs 12, because ${WHY}.`, WHY],
  ["Re-run failures", "1 test failed. This runs 12, because a failed test's title contains > and Playwright can only run its whole file.", "a failed test's title contains > and Playwright can only run its whole file"],
])("a widened run asks with both numbers and why: %s", async (press, said, reason) => {
  const t = mount({
    env: "qa_blue",
    start: (args) =>
      args.confirm
        ? { kind: "Started", run: 41, command: "npx playwright test", summary: "12 selected", warnings: [], repo_run: { run_id: RUN_ID, env: "qa_blue" } }
        : { kind: "ConfirmRun", env: "qa_blue", count: 12, shared: false, debug: false, widened: { picked: 1, reason } },
  });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button(press));
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveTextContent(said);
  expect(t.of("pw_run").map((c) => c.args.confirm)).toEqual([false]);
  fireEvent.click(within(dialog).getByRole("button", { name: "Run in qa_blue" }));
  await waitFor(() => expect(t.of("pw_run").map((c) => c.args.confirm)).toEqual([false, true]));
});

test("a preview says when more would run than was picked", async () => {
  mount({
    env: "qa_blue",
    preview: async () => ({ run_list: "# a file", command: "npx playwright test", expected: 12, warnings: [], widened: { picked: 1, reason: WHY } }),
  });
  await screen.findByText("flies a kite");
  fireEvent.click(box("Tick flies a kite"));
  fireEvent.click(button("Preview"));
  expect(await screen.findByLabelText("Preview")).toHaveTextContent(`You picked 1 test. This runs 12, because ${WHY}.`);
});
