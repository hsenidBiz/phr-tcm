// The Playwright tab: the clone folder, the health line, what the clone
// holds, and the Export dialog Auto Test's menu item opens here.

import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { StrictMode } from "react";
import { afterEach, expect, test, vi } from "vitest";
import { COUNT_MS } from "../../../src/components/CountTo";
import type { RepoStructure } from "../../../src/bindings";
import { clearPlaywrightExportRequest, playwrightExportSnapshot, requestPlaywrightExport } from "../../../src/lib/playwrightExport";
import { HEALTH_LABEL, HEALTH_TEXT } from "../../../src/screens/Playwright/HealthLine";
import Playwright from "../../../src/screens/Playwright/index";

const pick = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pick, save: vi.fn() }));

afterEach(() => {
  clearPlaywrightExportRequest();
  clearMocks();
  vi.clearAllMocks();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

/** prefers-reduced-motion is on: the summary's numbers are there at once. */
function reduceMotion() {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        matches: query.includes("reduce"),
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: () => {},
        removeEventListener: () => {},
        dispatchEvent: () => false,
      }) as unknown as MediaQueryList,
  );
}

/** The header's Refresh (the Runner and Accounts tabs have their own, named
 * for what they read). */
const headerRefresh = () => screen.getByRole("button", { name: "Refresh everything" });

const HEALTHY: RepoStructure = {
  features: [
    {
      path: ["sl", "admin", "performance", "definition-wizard", "competencies"],
      navigation_key: "definition-wizard/competencies",
      spec_count: 1,
      case_count: 1,
      case_ids: [135300],
    },
    {
      path: ["sl", "admin", "performance", "rating-methods"],
      navigation_key: "performance/rating-methods",
      spec_count: 1,
      case_count: 3,
      case_ids: [135152, 135179, 135180],
    },
    {
      path: ["sl", "self", "smoke", "framework-smoke"],
      navigation_key: "smoke/framework-smoke",
      spec_count: 2,
      case_count: 0,
      case_ids: [],
    },
  ],
  generated_ids: [135152, 135179],
  user_keys: ["A", "B"],
  navigation_keys: ["performance/rating-methods", "definition-wizard/competencies"],
  health: [],
};

const envRow = (id: string, name: string) => ({
  id, name, start_url: "", allowed_origins: [], db_id: "db", test_environment: false, has_default_password: false,
});
const ENV_VIEW = {
  active: "env-0000000a",
  playwright_export: "env-0000000b",
  environments: [envRow("env-0000000a", "Developer"), envRow("env-0000000b", "Automation")],
};

type Call = { cmd: string; args: Record<string, unknown> };

function mount(clone: string, structure: RepoStructure | (() => RepoStructure) = HEALTHY, opts: { listFails?: boolean; exportEnv?: { id: string; name: string; is_active: boolean } | "none" } = {}) {
  const calls: Call[] = [];
  let saved = clone;
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "get_app_settings") return { playwright_clone: saved };
    if (cmd === "choose_playwright_folder") {
      saved = (args as { path: string }).path;
      return { playwright_clone: saved };
    }
    if (cmd === "pw_repo_structure") return typeof structure === "function" ? structure() : structure;
    if (cmd === "pw_export_preview") throw "no preview in this test";
    if (cmd === "pw_list") {
      if (opts.listFails) throw "Playwright did not finish listing the tests.";
      return { tests: [], projects: [], last_report: null, load_errors: [] };
    }
    if (cmd === "env_list") return ENV_VIEW;
    if (cmd === "pw_export_env") {
      if (opts.exportEnv === "none") throw "no environment has been set up yet";
      return opts.exportEnv ?? null;
    }
    if (cmd === "pw_set_export_env") {
      const id = (args as { id: string }).id;
      const e = ENV_VIEW.environments.find((x) => x.id === id)!;
      return { id, name: e.name, is_active: id === ENV_VIEW.active };
    }
    if (cmd === "pw_reports" || cmd === "pw_users_list" || cmd === "pw_sync_states") return [];
    return null;
  });
  const view = render(
    <StrictMode>
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <Playwright org="acme" project="Web" />
      </QueryClientProvider>
    </StrictMode>,
  );
  return Object.assign(calls, { unmount: view.unmount });
}

test("a healthy clone shows one All good badge, and what it holds", async () => {
  reduceMotion();
  const calls = mount("C:/repo");
  const health = await screen.findByRole("status", { name: "Repo health" });
  expect(await within(health).findByText("All good")).toBeInTheDocument();
  expect(screen.getByText("C:/repo")).toHaveAttribute("title", "C:/repo");
  const structure = screen.getByRole("region", { name: "Repo structure" });
  // The summary's tiles, not the tree's counts (which say "specs" too).
  const stat = (label: string) =>
    within(structure).getByText(label, { ignore: "ul *" }).previousElementSibling?.textContent;
  expect(stat("features")).toBe("3");
  expect(stat("specs")).toBe("4");
  expect(stat("test cases")).toBe("4");
  expect(stat("raw specs")).toBe("2");
  expect(stat("accounts")).toBe("2");
  expect(stat("navigation entries")).toBe("2");
  expect(calls.find((c) => c.cmd === "pw_repo_structure")?.args).toEqual({ clone: "C:/repo" });
});

test("the clone row is named for the region and does not repeat the page title as a heading", async () => {
  mount("C:/repo");
  await screen.findByText("All good");
  const row = screen.getByRole("group", { name: "Playwright repository" });
  expect(within(row).getByText("C:/repo")).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Refresh everything" })).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: /^Change/ })).toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Playwright" })).not.toBeInTheDocument();
});

test("the features are a folder tree: each folder under its parent, each feature under its folder", async () => {
  mount("C:/repo");
  await screen.findByText("All good");
  const tree = screen.getByRole("list", { name: "Features" });
  /** The list item a name is the row of. */
  const item = (name: string) => within(tree).getByText(name).closest("li") as HTMLElement;
  /** The names of the items directly under one (or at the top). */
  const under = (li: HTMLElement | null) =>
    [...(li ? (li.querySelector(":scope > ul")?.children ?? []) : tree.children)].map(
      (c) => c.querySelector(":scope > div span[title]")?.textContent,
    );
  expect(under(null)).toEqual(["sl"]);
  expect(under(item("sl"))).toEqual(["admin", "self"]);
  expect(under(item("admin"))).toEqual(["performance"]);
  expect(under(item("performance"))).toEqual(["definition-wizard", "rating-methods"]);
  expect(under(item("definition-wizard"))).toEqual(["competencies"]);
  expect(under(item("self"))).toEqual(["smoke"]);
  expect(under(item("smoke"))).toEqual(["framework-smoke"]);
  expect(under(item("rating-methods"))).toEqual([]);
  // Each row's counts, with what they count for a screen reader; a folder's
  // are the totals under it.
  const counts = (name: string) => item(name).querySelector(":scope > div")?.textContent?.replace(name, "");
  expect(counts("rating-methods")).toBe("1 spec3 test cases");
  expect(counts("framework-smoke")).toBe("2 specs0 test cases");
  expect(counts("performance")).toBe("2 specs4 test cases");
  expect(counts("sl")).toBe("4 specs4 test cases");
  // The full path is on hover.
  expect(within(tree).getByText("competencies")).toHaveAttribute("title", "sl/admin/performance/definition-wizard/competencies");

  // A folder folds and unfolds: its button is named by its full path, and
  // aria-expanded says whether it is open.
  const fold = screen.getByRole("button", { name: "sl/admin/performance" });
  expect(fold).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(fold);
  expect(fold).toHaveAttribute("aria-expanded", "false");
  expect(within(tree).queryByText("rating-methods")).not.toBeInTheDocument();
  expect(within(tree).getByText("framework-smoke")).toBeInTheDocument();
  fireEvent.click(fold);
  expect(fold).toHaveAttribute("aria-expanded", "true");
  expect(within(tree).getByText("rating-methods")).toBeInTheDocument();
  // A feature on its own has nothing to fold.
  expect(screen.queryByRole("button", { name: "sl/admin/performance/rating-methods" })).not.toBeInTheDocument();
});

test("the tree: a feature at the root, folders that share a name, a feature that holds features", async () => {
  const feature = (path: string[], spec_count: number, case_count: number) => ({
    path,
    navigation_key: path.slice(-2).join("/"),
    spec_count,
    case_count,
    case_ids: [],
  });
  mount("C:/repo", {
    ...HEALTHY,
    features: [
      feature([], 1, 1),
      feature(["sl", "admin", "performance"], 1, 2),
      feature(["sl", "self", "performance"], 2, 1),
      feature(["sl", "self", "performance", "goals"], 3, 4),
    ],
  });
  await screen.findByText("All good");
  const tree = screen.getByRole("list", { name: "Features" });
  /** The row of a full path, and the names directly under it. */
  const row = (path: string) => within(tree).getByTitle(path).closest("li") as HTMLElement;
  const under = (li: HTMLElement | null) =>
    [...(li ? (li.querySelector(":scope > ul")?.children ?? []) : tree.children)].map(
      (c) => c.querySelector(":scope > div span[title]")?.getAttribute("title"),
    );
  const counts = (path: string) => {
    const li = row(path);
    const name = li.querySelector(":scope > div span[title]")?.textContent ?? "";
    return li.querySelector(":scope > div")?.textContent?.replace(name, "");
  };

  // A feature that is suites itself is at the root, as "suites".
  expect(under(null)).toEqual(["suites", "sl"]);
  expect(row("suites")).toHaveTextContent("suites");
  expect(counts("suites")).toBe("1 spec1 test case");
  // Two folders called performance, each under its own parent.
  expect(under(row("sl/admin"))).toEqual(["sl/admin/performance"]);
  expect(under(row("sl/self"))).toEqual(["sl/self/performance"]);
  // A feature that holds a feature shows the totals beneath it, and folds.
  expect(under(row("sl/self/performance"))).toEqual(["sl/self/performance/goals"]);
  expect(counts("sl/self/performance")).toBe("5 specs5 test cases");
  expect(counts("sl/self/performance/goals")).toBe("3 specs4 test cases");
  expect(counts("sl/admin/performance")).toBe("1 spec2 test cases");
  expect(counts("sl")).toBe("6 specs7 test cases");
  // Each fold button has its own name, though the folders share one.
  expect(screen.queryByRole("button", { name: "sl/admin/performance" })).not.toBeInTheDocument();
  const fold = screen.getByRole("button", { name: "sl/self/performance" });
  fireEvent.click(fold);
  expect(within(tree).queryByTitle("sl/self/performance/goals")).not.toBeInTheDocument();
  expect(within(tree).getByTitle("sl/admin/performance")).toBeInTheDocument();
});

test("each Refresh is named for what it reads, and all of them read Refresh", async () => {
  mount("C:/repo");
  await screen.findByText("All good");
  expect(headerRefresh()).toHaveTextContent(/^Refresh$/);
  fireEvent.click(screen.getByRole("tab", { name: "Runner" }));
  expect(await screen.findByRole("button", { name: "Refresh the test list" })).toHaveTextContent(/^Refresh$/);
  fireEvent.click(screen.getByRole("tab", { name: "Accounts" }));
  expect(await screen.findByRole("button", { name: "Refresh accounts" })).toHaveTextContent(/^Refresh$/);
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
});

test("the summary counts up from 0 when Overview opens, and again each time it is opened", async () => {
  const frames = new Map<number, FrameRequestCallback>();
  let id = 0;
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => {
    id += 1;
    frames.set(id, cb);
    return id;
  });
  vi.stubGlobal("cancelAnimationFrame", (n: number) => frames.delete(n));
  const run = (at: number) =>
    act(() => {
      const now = [...frames.values()];
      frames.clear();
      for (const cb of now) cb(at);
    });
  mount("C:/repo");
  await screen.findByText("All good");
  const structure = await screen.findByRole("region", { name: "Repo structure" });
  const value = () => within(structure).getByText("features").previousElementSibling as HTMLElement;
  /** The digits on screen, and what a screen reader gets. */
  const seen = () =>
    value().querySelector("[data-roll]")
      ? [...value().querySelectorAll("[data-shown]")].map((n) => n.getAttribute("data-shown")).join("")
      : value().textContent;
  const heard = () => value().querySelector(".sr-only")?.textContent ?? value().textContent;
  expect(seen()).toBe("0");
  expect(heard()).toBe("3");
  run(0);
  run(0);
  expect(seen()).toBe("3");
  await waitFor(() => expect(value().textContent).toBe("3"), { timeout: COUNT_MS + 1500 });
  expect(value().textContent).toBe("3");

  // Away and back: it counts again.
  fireEvent.click(screen.getByRole("tab", { name: "Sync" }));
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
  expect(seen()).toBe("0");
  expect(heard()).toBe("3");
  run(0);
  run(0);
  await waitFor(() => expect(value().textContent).toBe("3"), { timeout: COUNT_MS + 1500 });
  expect(value().textContent).toBe("3");
});

test("the health badges name each issue, with what to do on hover", async () => {
  mount("C:/repo", { ...HEALTHY, health: ["NoNodeModules", "NoNode", "NoQaOptions"] });
  const line = await screen.findByRole("status", { name: "Repo health" });
  for (const issue of ["NoNodeModules", "NoNode", "NoQaOptions"] as const) {
    expect(within(line).getByText(HEALTH_LABEL[issue]).closest("[title]")).toHaveAttribute("title", HEALTH_TEXT[issue]);
  }
  expect(line).not.toHaveTextContent("All good");
  expect(HEALTH_TEXT.NoNodeModules).toContain("npm install");
  expect(HEALTH_TEXT.NoQaOptions).toContain("default");
  // The Runner and Accounts say why they cannot work, in full; a missing
  // qa-options.json does not stop them.
  fireEvent.click(screen.getByRole("tab", { name: "Runner" }));
  const runner = screen.getByRole("tabpanel");
  expect(within(runner).getByText(HEALTH_TEXT.NoNodeModules)).toBeInTheDocument();
  expect(within(runner).getByText(HEALTH_TEXT.NoNode)).toBeInTheDocument();
  expect(within(runner).queryByText(HEALTH_TEXT.NoQaOptions)).not.toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Runner" })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
});

test("the four areas are tabs, and the tab last chosen is kept for the session", async () => {
  const view = mount("C:/repo");
  await screen.findByText("All good");
  // No count beside a tab's name.
  expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(["Overview", "Runner", "Accounts", "Sync"]);
  expect(screen.getByRole("tab", { name: "Overview" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: "Sync" }));
  expect(screen.getByRole("tab", { name: "Sync" })).toHaveAttribute("aria-selected", "true");
  expect(screen.queryByRole("region", { name: "Repo structure" })).not.toBeInTheDocument();
  // The arrow keys move along the tabs.
  fireEvent.keyDown(screen.getByRole("tab", { name: "Sync" }), { key: "ArrowRight" });
  expect(screen.getByRole("tab", { name: "Overview" })).toHaveAttribute("aria-selected", "true");
  fireEvent.keyDown(screen.getByRole("tab", { name: "Overview" }), { key: "ArrowLeft" });
  view.unmount();

  mount("C:/repo");
  await screen.findByText("All good");
  expect(screen.getByRole("tab", { name: "Sync" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
});

test("a folder that is not the repo says so and shows no structure", async () => {
  mount("C:/elsewhere", { ...HEALTHY, features: [], health: ["NotTheRepo"] });
  expect(await screen.findByText(HEALTH_TEXT.NotTheRepo)).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Repo structure" })).not.toBeInTheDocument();
});

test("with no folder chosen nothing is read, and Choose sets one", async () => {
  const calls = mount("");
  expect(await screen.findByText("No folder chosen yet.")).toBeInTheDocument();
  expect(calls.some((c) => c.cmd === "pw_repo_structure")).toBe(false);

  pick.mockResolvedValueOnce("D:/clone");
  fireEvent.click(screen.getByRole("button", { name: "Choose" }));
  expect(await screen.findByText("D:/clone")).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "choose_playwright_folder")?.args).toEqual({ path: "D:/clone" });
  await screen.findByText("All good");
  expect(calls.find((c) => c.cmd === "pw_repo_structure")?.args).toEqual({ clone: "D:/clone" });
  expect(screen.getByRole("button", { name: "Change" })).toBeInTheDocument();
});

test("Auto Test's Export request opens the Export dialog here, and closing it clears the request", async () => {
  mount("C:/repo");
  await screen.findByText("All good");
  expect(screen.queryByRole("heading", { name: "Export to Playwright" })).not.toBeInTheDocument();

  act(() => requestPlaywrightExport({ pbiId: 7, caseIds: [10], modules: [[10, "Wizard"]] }));
  expect(await screen.findByRole("heading", { name: "Export to Playwright" })).toBeInTheDocument();
  expect(screen.getByText(/passing scripts of PBI 7/)).toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("heading", { name: "Export to Playwright" })).not.toBeInTheDocument());
  expect(playwrightExportSnapshot()).toBeNull();
});

test("a request left pending is cleared when the tab unmounts, so it cannot reopen the dialog later", async () => {
  act(() => requestPlaywrightExport({ pbiId: 7, caseIds: [10], modules: [[10, "Wizard"]] }));
  const view = mount("C:/repo");
  // StrictMode mounts, unmounts and mounts again: the request survives that.
  expect(await screen.findByRole("heading", { name: "Export to Playwright" })).toBeInTheDocument();
  expect(playwrightExportSnapshot()).not.toBeNull();

  view.unmount();
  await waitFor(() => expect(playwrightExportSnapshot()).toBeNull());

  mount("C:/repo");
  await screen.findByText("All good");
  expect(screen.queryByRole("heading", { name: "Export to Playwright" })).not.toBeInTheDocument();
});

test("Refresh reads every Playwright query again; nothing is read again unasked", async () => {
  const calls = mount("C:/repo");
  await screen.findByText("All good");
  for (const name of ["Runner", "Accounts", "Sync"]) fireEvent.click(screen.getByRole("tab", { name }));
  const PW = ["pw_repo_structure", "pw_list", "pw_reports", "pw_users_list", "pw_sync_states"];
  await waitFor(() => expect(PW.every((cmd) => calls.some((c) => c.cmd === cmd))).toBe(true));
  const count = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;
  const before = Object.fromEntries(PW.map((cmd) => [cmd, count(cmd)]));

  // Going back and forth between the tabs reads nothing again.
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
  fireEvent.click(screen.getByRole("tab", { name: "Runner" }));
  for (const cmd of PW) expect(count(cmd)).toBe(before[cmd]);

  // Refresh waits for the Accounts tab's counts (a repo command) to end.
  await waitFor(() => expect(headerRefresh()).toBeEnabled());
  fireEvent.click(headerRefresh());
  await waitFor(() => {
    for (const cmd of PW) expect(count(cmd)).toBeGreaterThan(before[cmd]);
  });
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
});

test("a tab is read only once it is opened, and stays mounted after", async () => {
  const calls = mount("C:/repo");
  await screen.findByText("All good");
  expect(screen.getByRole("tab", { name: "Overview" })).toHaveAttribute("aria-selected", "true");
  const read = (cmd: string) => calls.some((c) => c.cmd === cmd);
  for (const cmd of ["pw_list", "pw_reports", "pw_users_list", "pw_sync_states"]) expect(read(cmd)).toBe(false);

  fireEvent.click(screen.getByRole("tab", { name: "Runner" }));
  await waitFor(() => expect(read("pw_list")).toBe(true));
  expect(read("pw_users_list")).toBe(false);
  expect(read("pw_sync_states")).toBe(false);

  // Back to Overview: the Runner stays mounted, hidden.
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
  expect(screen.getByRole("region", { name: "Runner", hidden: true })).toBeInTheDocument();
});

test("pointing at the Runner tab starts its listing; a clone that cannot run is not listed", async () => {
  const calls = mount("C:/repo");
  await screen.findByText("All good");
  const listed = () => calls.filter((c) => c.cmd === "pw_list").length;
  fireEvent.pointerEnter(screen.getByRole("tab", { name: "Accounts" }));
  fireEvent.focus(screen.getByRole("tab", { name: "Sync" }));
  expect(listed()).toBe(0);
  fireEvent.pointerEnter(screen.getByRole("tab", { name: "Runner" }));
  await waitFor(() => expect(listed()).toBe(1));
  expect(calls.find((c) => c.cmd === "pw_list")?.args).toEqual({ clone: "C:/repo", env: null, refresh: false, ask: null });
  // Pointing again asks for nothing more.
  fireEvent.pointerEnter(screen.getByRole("tab", { name: "Runner" }));
  expect(listed()).toBe(1);
  calls.unmount();

  const blocked = mount("C:/repo", { ...HEALTHY, health: ["NoNodeModules"] });
  await screen.findByRole("status", { name: "Repo health" });
  fireEvent.pointerEnter(screen.getByRole("tab", { name: "Runner" }));
  fireEvent.focus(screen.getByRole("tab", { name: "Runner" }));
  expect(blocked.some((c) => c.cmd === "pw_list")).toBe(false);
});

test("after a failed listing, pointing at the Runner tab does not list again", async () => {
  const calls = mount("C:/repo", HEALTHY, { listFails: true });
  await screen.findByText("All good");
  const listed = () => calls.filter((c) => c.cmd === "pw_list").length;
  fireEvent.click(screen.getByRole("tab", { name: "Runner" }));
  expect(await screen.findByText("Playwright did not finish listing the tests.")).toBeInTheDocument();
  expect(listed()).toBe(1);
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
  fireEvent.pointerEnter(screen.getByRole("tab", { name: "Runner" }));
  fireEvent.focus(screen.getByRole("tab", { name: "Runner" }));
  await new Promise((r) => setTimeout(r, 50));
  expect(listed()).toBe(1);
});

test("Refresh waits while an account change or a Runner command is going", async () => {
  let release: () => void = () => {};
  const calls = mount("C:/repo");
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === "get_app_settings") return { playwright_clone: "C:/repo" };
    if (cmd === "pw_repo_structure") return HEALTHY;
    if (cmd === "pw_list") return { tests: [], projects: [], last_report: null, load_errors: [] };
    if (cmd === "pw_users_refs") return new Promise((r) => (release = () => r([])));
    if (cmd === "pw_reports" || cmd === "pw_users_list" || cmd === "pw_sync_states") return [];
    return null;
  });
  await screen.findByText("All good");
  const refresh = headerRefresh;
  expect(refresh()).toBeEnabled();
  // The Accounts tab's counts are a repo command: Refresh waits for it.
  fireEvent.click(screen.getByRole("tab", { name: "Accounts" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "pw_users_refs")).toBe(true));
  await waitFor(() => expect(refresh()).toBeDisabled());
  await act(async () => release());
  await waitFor(() => expect(refresh()).toBeEnabled());
  fireEvent.click(screen.getByRole("tab", { name: "Overview" }));
});

test("the Overview has no New folder button; folders are made from the tree's right-click menu", async () => {
  reduceMotion();
  mount("C:/repo");
  await screen.findByRole("list", { name: "Features" });
  expect(screen.queryByRole("button", { name: "New folder" })).not.toBeInTheDocument();
  expect(screen.queryByRole("group", { name: "New folder" })).not.toBeInTheDocument();
});

test("a clone with no features lists the hint and a right-click on it makes the first folder", async () => {
  reduceMotion();
  const calls = mount("C:/repo", { ...HEALTHY, features: [] });
  const hint = await screen.findByText("No features under suites yet.");
  fireEvent.contextMenu(hint);
  fireEvent.click(await screen.findByRole("menuitem", { name: "New feature folder" }));
  const box = screen.getByRole("textbox", { name: "New folder name under suites" });
  fireEvent.change(box, { target: { value: "sl" } });
  fireEvent.keyDown(box, { key: "Enter" });
  await waitFor(() => expect(calls.some((c) => c.cmd === "pw_repo_create_folder")).toBe(true));
  expect(calls.find((c) => c.cmd === "pw_repo_create_folder")!.args).toEqual({ clone: "C:/repo", path: "sl" });
});

test("shows the export environment and asks before changing it", async () => {
  const calls = mount("C:/repo", HEALTHY, { exportEnv: { id: "env-0000000b", name: "Automation", is_active: false } });
  await screen.findByText("All good");
  expect(await screen.findByText("Exports from Automation")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("combobox", { name: "Change export environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "Developer" }));
  const ask = await screen.findByRole("dialog");
  expect(ask).toHaveTextContent(
    "Make Developer the Playwright export environment? The next Sync compares Developer's scripts with the repo, so cases that differ show as out of date. Nothing is written to the repo until you sync.",
  );
  // Cancelling changes nothing.
  fireEvent.click(within(ask).getByRole("button", { name: "Cancel" }));
  expect(calls.some((c) => c.cmd === "pw_set_export_env")).toBe(false);
  fireEvent.click(screen.getByRole("combobox", { name: "Change export environment" }));
  fireEvent.click(await screen.findByRole("option", { name: "Developer" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Make export environment" }));
  await waitFor(() => expect(calls.find((c) => c.cmd === "pw_set_export_env")?.args).toEqual({ id: "env-0000000a" }));
  expect(await screen.findByText("Exports from Developer")).toBeInTheDocument();
});

test("with no environments yet the export line is a calm note, not a failure", async () => {
  mount("C:/repo", HEALTHY, { exportEnv: "none" });
  await screen.findByText("All good");
  expect(await screen.findByText(/No environment yet/)).toBeInTheDocument();
  expect(document.querySelector(".text-danger")).toBeNull();
});
