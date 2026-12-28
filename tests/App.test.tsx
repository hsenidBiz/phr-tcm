import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "../src/App";
import { TOUR_STEPS } from "../src/tour/tourScript";
import { START_TOUR_EVENT } from "../src/tour/tourState";
import { TOUR_ORG } from "../src/tour/tourData";
import { getThemeChoice, setThemeChoice } from "../src/lib/theme";
import { commands } from "../src/bindings";
import { saveDbWrites, saveSelectedDb } from "../src/lib/dbServer";
import { saveApiWrites } from "../src/lib/apiTemplates";
import { saveNetworkTools } from "../src/lib/networkTools";
import { setActiveEnvId } from "../src/lib/activeEnv";
import { cacheKeys, cacheStoredKeys, claimCacheFor } from "../src/lib/cache";
import { resetForTests as resetNotifications } from "../src/lib/notifications";
import { extrasUnlockedSnapshot, resetExtrasStore } from "../src/lib/extras";
import { resetAppSimpleModeStore } from "../src/lib/appSimpleMode";
import { ALL_MODULES, modulesSnapshot, resetModulesStore } from "../src/lib/modules";
import { resetSplashForTests } from "../src/lib/splash";
import { CHANGELOG } from "../src/lib/changelog";
import { flagSessionExpired } from "../src/lib/sessionExpired";
import { allProjectsSnapshot, saveAllProjects } from "../src/lib/projectScope";
import { toast } from "../src/lib/toast";
import { clearWorkAlerts, workAlertsSnapshot } from "../src/lib/workAlerts";

// Every test here mounts the WHOLE app - sidebar, context bar, screens,
// queries - and several walk the tour across most of its stops. Idle, they
// land between 2 and 4.5 seconds; sharing a laptop with the other 90 test
// files they routinely cross vitest's 5s default, and it arrives as a bare
// timeout on a test whose assertions are all fine. Two different tests
// have failed that way on three full runs, which makes the suite useless
// as a release gate - and a gate people learn to wave through is worse
// than no gate.
//
// Raised for this file only: the 5s default still holds for the ~90 files
// of unit tests, so a genuinely hung one there still fails fast. A timeout
// is for catching a hang, and nothing in this file takes 15s honestly.
vi.setConfig({ testTimeout: 15_000 });

// A SECOND clock, and the one that actually bit: Testing Library's
// `findBy*` gives up after 1s by default, which vitest's testTimeout above
// does nothing about. Under full-suite load this app's first render can
// take longer than that, so a `findByText` for something that does arrive
// fails at 1s - and reports "Unable to find an element", which reads like
// a broken assertion rather than the machine being busy. That cost a real
// diagnosis: the failure moved between tests run to run and vanished when
// the file ran alone.
configure({ asyncUtilTimeout: 5_000 });

// The one-time "projects now show together" notice is told to an existing
// install on its first launch; every test but its own starts after it.
beforeEach(() => {
  localStorage.setItem("tcm-v2-all-projects-notice", "1");
  // The seasonal switch reads the real clock (initTheme), so a run in a
  // season's dates would restyle the page. Both seasons' records are pinned
  // as done instead of freezing the date (fake timers upset this file's
  // async waits): a done record means nothing switches, whatever the date.
  const done = JSON.stringify({ switchedAt: 0, prevTheme: null, prevAccent: null, themeState: "done", accentState: "done" });
  localStorage.setItem("tcm-v2-season-halloween-2026", done);
  localStorage.setItem(`tcm-v2-season-christmas-${new Date().getFullYear()}`, done);
});

afterEach(() => {
  clearMocks();
  localStorage.clear();
  // The notification store keeps an in-memory copy per org; clearing
  // storage alone would leave one test's bell items in the next one.
  resetNotifications();
  // This machine's optional extras switch is a module-level store: a
  // failed assertion mid-test must not leave it unlocked for later tests.
  resetExtrasStore();
  // The modules store is module-level too.
  resetModulesStore();
  resetAppSimpleModeStore();
});

function renderApp() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const result = render(
    <QueryClientProvider client={qc}>
      <App />
    </QueryClientProvider>,
  );
  // Most tests never need the client back; the ones that force a refetch
  // (e.g. flipping auth mid-test) grab it off the return value.
  return { ...result, qc };
}

/** Rust's answer to modules_get for tests that want every screen: all five
 * on, as a machine with everything switched on (a fresh install has none). */
const EVERY_MODULE = [...ALL_MODULES];

function signedInMocks(extra: (cmd: string, args: unknown) => unknown = () => undefined) {
  mockIPC((cmd, args) => {
    if (cmd === "modules_get") return EVERY_MODULE;
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    return extra(cmd, args);
  });
}

test("signed out: sign-in view only, no sidebar tabs", async () => {
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") return null;
  });
  renderApp();
  expect(
    await screen.findByRole("button", { name: /sign in with microsoft/i }),
  ).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Manual Entry" })).not.toBeInTheDocument();
});

// Rust owns this machine's optional extras switch; App has to ask for it on
// mount, or a restarted release build that is unlocked in Rust shows no
// Auto Test until someone happens to open Settings (the only other caller).
// A signed-out mount is cheap - it waits on none of the lazily loaded
// screens that make this file's other tests slow - so this pins the
// startup call without touching the flaky paths.
test("the app asks for this machine's optional extras switch at startup", async () => {
  const calls: string[] = [];
  mockIPC((cmd) => {
    calls.push(cmd);
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") return null;
    if (cmd === "get_extras_unlocked") return true;
  });
  renderApp();
  await waitFor(() => expect(extrasUnlockedSnapshot()).toBe(true));
  expect(calls.filter((c) => c === "get_extras_unlocked")).toHaveLength(1);
});

// The same for the modules: App asks Rust once at startup, and a fresh
// install (none on) shows no Auto Test, API Templates or Playwright row.
test("the app asks which modules are on at startup, and shows only those", async () => {
  const calls: string[] = [];
  mockIPC((cmd) => {
    calls.push(cmd);
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") return null;
    if (cmd === "modules_get") return ["db_access", "auto_run"];
  });
  renderApp();
  await waitFor(() => expect([...modulesSnapshot()].sort()).toEqual(["auto_run", "db_access"]));
  expect(calls.filter((c) => c === "modules_get")).toHaveLength(1);
});

test("with no module on, the rail has neither Auto Test, API Templates nor Playwright", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "modules_get") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");
  expect(screen.getByRole("button", { name: "Suite Management" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Auto Test/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "API Templates" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Playwright" })).not.toBeInTheDocument();
  // Ctrl+6 is Search Suites then: the order closes up around the hidden rows.
  fireEvent.keyDown(window, { key: "6", ctrlKey: true });
  expect(await screen.findByRole("heading", { name: "Search Suites" })).toBeInTheDocument();
});

// A saved last tab of an off module is redirected only once the modules have
// loaded: a machine with Auto Test on keeps it across a restart, and one with
// it off lands on Manual Entry rather than a heading over a blank body.
test("a saved Auto Test tab is kept when its module is on, and left once it is off", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "proj", section: "autorun", pbi: null, workMode: false }),
  );
  let on = true;
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "modules_get") return on ? EVERY_MODULE : [];
  });
  const first = renderApp();
  expect(await screen.findByRole("heading", { name: "Auto Test" })).toBeInTheDocument();
  first.unmount();
  resetModulesStore();

  on = false;
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "proj", section: "autorun", pbi: null, workMode: false }),
  );
  renderApp();
  expect(await screen.findByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Auto Test/ })).not.toBeInTheDocument();
});

// Basic mode adds the five hidden screens to the redirect: a remembered one
// opens Auto Test once both the modules and the setting have loaded.
test("a remembered hidden screen opens Auto Test in Basic mode, and stays put when it is off", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const prefs = JSON.stringify({ org: "acme", project: "proj", section: "import", pbi: null, workMode: false });
  localStorage.setItem("tcm-v2-prefs", prefs);
  signedInMocks((cmd) => {
    if (cmd === "get_app_settings") return { app_simple_mode: true };
  });
  const first = renderApp();
  expect(await screen.findByRole("heading", { name: "Auto Test" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Import Test Cases" })).not.toBeInTheDocument();
  first.unmount();
  resetModulesStore();
  resetAppSimpleModeStore();

  localStorage.setItem("tcm-v2-prefs", prefs);
  signedInMocks((cmd) => {
    if (cmd === "get_app_settings") return { app_simple_mode: false };
  });
  renderApp();
  expect(await screen.findByRole("heading", { name: "Import Test Cases" })).toBeInTheDocument();
});

// The loading screen (index.html's #splash) covers the launch until the app
// knows whether someone is signed in. Taken away any earlier, a signed-in
// person first sees the sign-in screen flash past, then the app.
test("the loading screen stays until the app knows whether you are signed in", async () => {
  const splash = document.createElement("div");
  splash.id = "splash";
  document.body.appendChild(splash);
  let answer!: (v: unknown) => void;
  const auth = new Promise((r) => {
    answer = r;
  });
  mockIPC((cmd) => {
    if (cmd === "resume_session") return auth;
    if (cmd === "check_update") return null;
  });
  try {
    renderApp();
    await act(() => new Promise((r) => setTimeout(r, 150)));
    expect(document.getElementById("splash")).not.toBeNull();
    answer({ signed_in: false, account: null });
    await waitFor(() => expect(document.getElementById("splash")).toBeNull());
  } finally {
    splash.remove();
    resetSplashForTests();
  }
});

test("sidebar shows the v1 tabs and switches screens", async () => {
  // A returning user: the first-run tour opens after sign-in and locks the
  // rail, and these tests wait for each lazily loaded screen, which gives
  // it time to arrive before the next tab click.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_plans_with_suites") return [];
  });
  renderApp();
  expect(await screen.findByText("a@b.com")).toBeInTheDocument();
  expect(await screen.findByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();

  for (const tab of ["Import Test Cases", "Update Test Cases", "Run Tests", "Search Suites"]) {
    fireEvent.click(screen.getByRole("button", { name: tab }));
    expect(await screen.findByRole("heading", { name: tab })).toBeInTheDocument();
  }
});

test("settings opens from the gear, not the sidebar", async () => {
  // A returning user: the first-run tour opens after sign-in and locks the
  // rail, and these tests wait for each lazily loaded screen, which gives
  // it time to arrive before the next tab click.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks();
  renderApp();
  await screen.findByText("a@b.com");
  const { within } = await import("@testing-library/react");
  const nav = screen.getByRole("navigation");
  expect(within(nav).queryByRole("button", { name: "Settings" })).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText("Settings"));
  expect(await screen.findByRole("heading", { name: "Settings" })).toBeInTheDocument();
  expect(screen.getByText("Appearance")).toBeInTheDocument();

  // Clicking the gear again exits settings, back to the previous tab.
  fireEvent.click(screen.getByLabelText("Close settings"));
  expect(screen.queryByRole("heading", { name: "Settings" })).not.toBeInTheDocument();
  expect(await screen.findByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
});

test("work pill toggles the board and a tab click returns", async () => {
  // A returning user: the first-run tour opens after sign-in and locks the
  // rail, and these tests wait for each lazily loaded screen, which gives
  // it time to arrive before the next tab click.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "fetch_board") return { items: [], states_by_type: {} };
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    if (cmd === "list_repos") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.click(screen.getByRole("button", { name: /Work Manager/ }));
  expect(await screen.findByRole("heading", { name: "Board" })).toBeInTheDocument();

  // Work Manager swaps the rail: its own sections, no test-case tabs.
  expect(screen.getByRole("button", { name: "Pull Requests" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Run Tests" })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Pull Requests" }));
  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();

  // The pill is the way back, and it lands on the case tabs again.
  fireEvent.click(screen.getByRole("button", { name: /Test Case Manager/ }));
  expect(screen.getByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Run Tests" })).toBeInTheDocument();
});

/// The bell is a deep link: clicking a pull request notification crosses
/// into the Work Manager and lands on its Pull Requests section, rather
/// than handing the user to the browser.
test("a pull request notification opens the Pull Requests panel in the app", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }),
  );
  // This account has already claimed the cache (an existing sign-in, not a
  // fresh one) - otherwise App's own claim on first render would read as a
  // brand-new account and clear the bell seeded just below.
  claimCacheFor("a@b.com");
  localStorage.setItem(
    "tcm-v2-notifications:acme",
    JSON.stringify([
      {
        id: "pr-review:web:7",
        kind: "pr-review",
        title: "PR #7 is waiting for your review",
        body: "Add report (web)",
        at: new Date().toISOString(),
        read: false,
        href: "https://x/7",
        target: { kind: "pr", repo: "web", id: 7, project: "Web" },
      },
    ]),
  );
  resetNotifications(); // the store caches per org in memory
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    if (cmd === "list_repos") return [];
    if (cmd === "fetch_board") return { items: [], states_by_type: {} };
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.click(screen.getByRole("button", { name: /Notifications/ }));
  fireEvent.click(screen.getByRole("button", { name: "PR #7 is waiting for your review" }));

  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();
  // Work Manager's own rail is up: its sections, not the test-case tabs.
  expect(screen.getByRole("button", { name: "Pull Requests" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Run Tests" })).not.toBeInTheDocument();
});

/// A notification raised while looking at one project can point at another -
/// the poll that found it ran against whatever project was current then.
/// Opening it has to take the context bar there too, not just the drawer,
/// or the screen underneath the notification would still read the old one.
test("a notification for another project switches the project before opening", async () => {
  // Switching the project is the one-project-at-a-time behaviour.
  localStorage.setItem("tcm-v2-all-projects", "0");
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }),
  );
  // This account has already claimed the cache (an existing sign-in, not a
  // fresh one) - otherwise App's own claim on first render would read as a
  // brand-new account and clear the bell seeded just below.
  claimCacheFor("a@b.com");
  localStorage.setItem(
    "tcm-v2-notifications:acme",
    JSON.stringify([
      {
        id: "pr-review:mobile:7",
        kind: "pr-review",
        title: "PR #7 is waiting for your review",
        body: "Add report (mobile)",
        at: new Date().toISOString(),
        read: false,
        href: "https://x/7",
        target: { kind: "pr", repo: "mobile", id: 7, project: "Mobile" },
      },
    ]),
  );
  resetNotifications(); // the store caches per org in memory
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Mobile" },
      ];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    if (cmd === "list_repos") return [];
    if (cmd === "fetch_board") return { items: [], states_by_type: {} };
  });
  renderApp();
  await screen.findByText("a@b.com");
  // The themed Select is a button whose label text is the chosen option,
  // not a native <select> - toHaveValue does not apply to it. The list of
  // projects is fetched, so the label arrives on its own tick.
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Project" })).toHaveTextContent("Web"),
  );

  fireEvent.click(screen.getByRole("button", { name: /Notifications/ }));
  fireEvent.click(screen.getByRole("button", { name: "PR #7 is waiting for your review" }));

  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();
  expect(screen.getByRole("combobox", { name: "Project" })).toHaveTextContent("Mobile");
});

test("prefs restore section, scope and selected PBI", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "run",
      pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item" },
      workMode: false,
    }),
  );
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "ensure_pbi_suite") return { plan_id: 9, plan_name: "Plan", suite_id: 91 };
    if (cmd === "list_test_points") return [];
  });
  renderApp();
  expect(await screen.findByRole("heading", { name: "Run Tests" })).toBeInTheDocument();
  // The chosen PBI is restored into the context bar chip.
  expect(await screen.findByText("Login flow")).toBeInTheDocument();
});

test("Ctrl+2 jumps to Import Test Cases; Ctrl+Shift+M toggles Work Manager", async () => {
  // A returning user: the first-run tour opens after sign-in and locks the
  // rail, and these tests wait for each lazily loaded screen, which gives
  // it time to arrive before the next tab click.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "fetch_board") return { items: [], states_by_type: {} };
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.keyDown(window, { key: "2", ctrlKey: true });
  expect(await screen.findByRole("heading", { name: "Import Test Cases" })).toBeInTheDocument();

  fireEvent.keyDown(window, { key: "m", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("heading", { name: "Board" })).toBeInTheDocument();

  fireEvent.keyDown(window, { key: "m", ctrlKey: true, shiftKey: true });
  expect(await screen.findByRole("heading", { name: "Import Test Cases" })).toBeInTheDocument();
});

// The sidebar's numbered CASE_ITEMS order is manual, import, edit, view,
// run, suites, manage, ai, then the Tools group's autorun (9 rows) - the
// Ctrl+N shortcut order must match it row for row, or a number opens the
// wrong screen and the last row loses its shortcut entirely.
test("Ctrl+6 jumps to Search Suites, Ctrl+7 to Suite Management, Ctrl+8 to AI Bridge and Ctrl+9 to Auto Test", async () => {
  // A returning user: the first-run tour opens after sign-in and locks the
  // rail, and these tests wait for each lazily loaded screen, which gives
  // it time to arrive before the next tab click.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks();
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.keyDown(window, { key: "6", ctrlKey: true });
  expect(await screen.findByRole("heading", { name: "Search Suites" })).toBeInTheDocument();
  // Search Suites is finished, so it carries no pill.
  expect(screen.queryByText("In Development")).not.toBeInTheDocument();

  fireEvent.keyDown(window, { key: "7", ctrlKey: true });
  expect(await screen.findByRole("heading", { name: "Suite Management" })).toBeInTheDocument();
  // Suite Management is finished too: no pill.
  expect(screen.queryByText("In Development")).not.toBeInTheDocument();

  fireEvent.keyDown(window, { key: "8", ctrlKey: true });
  expect(await screen.findByRole("heading", { name: "AI Bridge" })).toBeInTheDocument();

  fireEvent.keyDown(window, { key: "9", ctrlKey: true });
  expect(await screen.findByRole("heading", { name: "Auto Test" })).toBeInTheDocument();
  // No In Development pill beside the heading.
  expect(screen.queryByText("In Development")).not.toBeInTheDocument();
});

// API Templates comes after AI Bridge with no number of its own. Like Auto
// Run, it no longer carries an In Development pill.
test("the API Templates tab opens from the rail with no In Development pill", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "api_templates_overview") return { origin: null, templates: [] };
    return undefined;
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.click(screen.getByRole("button", { name: "API Templates" }));
  expect(await screen.findByRole("heading", { name: "API Templates" })).toBeInTheDocument();
  expect(screen.queryByText("In Development")).not.toBeInTheDocument();
});

// Resetting the extras while API Templates is open (a release build) is in
// App.release.test.tsx: it needs the whole app loaded as a release build,
// and resetting modules in THIS file would hand every screen lazily loaded
// afterwards a second copy of the stores (the tour's among them).

test("the bridge push carries the Auto Test mode the settings hold", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  localStorage.setItem("tcm-v2-prefs", JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }));
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "get_app_settings") return { autorun_mode: "simple" };
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({ switches: expect.objectContaining({ autorunMode: "simple" }) }),
  );
});

test("the bridge push carries the app Basic mode the settings hold", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  localStorage.setItem("tcm-v2-prefs", JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }));
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "get_app_settings") return { app_simple_mode: true };
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({ switches: expect.objectContaining({ appSimpleMode: true }) }),
  );
});

test("signing in starts the AI bridge and pushes org/project context", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  let bridgeStarted = 0;
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "manual",
      pbi: null,
      workMode: false,
    }),
  );
  // Otherwise the first-run tour auto-starts 800ms after sign-in and takes
  // tourOpen true, which starves the debounced push this test asserts on
  // a second time below.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") {
      bridgeStarted += 1;
      return { port: 1, mcp_exe: "x" };
    }
  });
  localStorage.setItem("tcm-v2-working-dir", "D:\\repo");
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));
  expect(pushes[pushes.length - 1]).toMatchObject({
    organization: "acme",
    project: "Web",
    workingDir: "D:\\repo",
    // Off by default - never undefined, which the command would refuse.
    // The writing style is not a switch here: the guide reads it from disk.
    switches: { dbWrites: false, apiWrites: false, networkTools: false },
  });
  // The bridge must come up WITHOUT visiting the AI Bridge tab - an AI
  // tool connecting right after sign-in gets a live listener.
  expect(bridgeStarted).toBeGreaterThan(0);

  // Turning the switch on re-pushes it, the same as the database write
  // switch does - the change reaches an assistant on its next call rather
  // than after a restart.
  act(() => saveApiWrites(true));
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({ switches: expect.objectContaining({ apiWrites: true }) }),
  );
  // No environment known in this test: the push says so, and Rust then
  // keeps every write off whatever the switches say.
  expect(pushes[pushes.length - 1].switches).toEqual({ dbWrites: false, apiWrites: true, networkTools: false, envId: "", allProjects: true, autorunMode: null, appSimpleMode: false, pbi: null, suite: null });

  // The Network tools switch reaches the push as true too: dropping it from
  // the effect or the switches object would leave every assertion above
  // green and the tools off for good.
  act(() => saveNetworkTools(true));
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1].switches).toEqual({ dbWrites: false, apiWrites: true, networkTools: true, envId: "", allProjects: true, autorunMode: null, appSimpleMode: false, pbi: null, suite: null }),
  );
  act(() => saveNetworkTools(false));
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1].switches).toEqual({ dbWrites: false, apiWrites: true, networkTools: false, envId: "", allProjects: true, autorunMode: null, appSimpleMode: false, pbi: null, suite: null }),
  );
});

const ENV = (id: string, name: string) => ({
  id, name, start_url: "", allowed_origins: [], db_id: "dev-read", test_environment: false,
  test_prefix: "AUTOTEST", has_default_password: false, db_auto_approve: false,
});

/// The switches belong to the active environment, and every push says
/// which one it carries: App learns it at start - the AI Bridge tab need
/// never be opened - and a switch of environment re-pushes the new one's
/// switches tagged with it.
test("the bridge context carries the active environment's switches and names it", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }),
  );
  localStorage.setItem("tcm-v2-tour-done", "yes");
  // What an older version kept, for the whole app.
  localStorage.setItem("tcm-v2-api-writes", "1");
  const A = ENV("env-0000000a", "Default");
  const B = ENV("env-0000000b", "QA");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "env_list") return { active: A.id, environments: [A, B] };
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]?.switches).toEqual({ dbWrites: false, apiWrites: true, networkTools: false, envId: A.id, allProjects: true, autorunMode: null, appSimpleMode: false, pbi: null, suite: null }),
  );

  // At once, not after the pause a burst of edits waits for (400ms): Rust
  // holds every write off from the switch until this push arrives.
  act(() => setActiveEnvId(B.id));
  await vi.waitFor(
    () => expect(pushes[pushes.length - 1].switches).toEqual({ dbWrites: false, apiWrites: false, networkTools: false, envId: B.id, allProjects: true, autorunMode: null, appSimpleMode: false, pbi: null, suite: null }),
    { timeout: 300 },
  );
});

// ---- Treat all projects as one: the home project and the effective project ----

const PAYROLL_PBI = { id: 7, title: "Pay run", work_item_type: "Product Backlog Item", project: "Payroll" };

function savedPrefs(over: Record<string, unknown> = {}) {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false, ...over }),
  );
}
const storedPrefs = () => JSON.parse(localStorage.getItem("tcm-v2-prefs") ?? "{}");

/** Type into the context bar's PBI search and pick the hit titled `title`. */
async function pickPbiFromBar(query: string, title: RegExp) {
  const input = await screen.findByLabelText("Find PBI");
  fireEvent.change(input, { target: { value: query } });
  fireEvent.keyDown(input, { key: "Enter" });
  fireEvent.click(await screen.findByText(title));
}

test("combined mode shows no project selector", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const asked: string[] = [];
  signedInMocks((cmd) => {
    asked.push(cmd);
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(asked).toContain("list_projects"));
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();
  expect(screen.getByLabelText("Find PBI")).toBeInTheDocument();
});

test("a PBI picked from another project becomes the effective project", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const deleteAsks: Array<Record<string, unknown>> = [];
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "search_pbis_all") return [PAYROLL_PBI];
    if (cmd === "can_delete_test_cases") {
      deleteAsks.push(args as Record<string, unknown>);
      return true;
    }
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(deleteAsks.map((a) => a.project)).toContain("Web"));

  await pickPbiFromBar("pay", /Pay run/);
  // Every PBI-scoped call is aimed at the PBI's own project...
  await vi.waitFor(() => expect(deleteAsks.map((a) => a.project)).toContain("Payroll"));
  // ...while the home project is what was saved, untouched.
  await vi.waitFor(() => expect(storedPrefs().pbi?.project).toBe("Payroll"));
  expect(storedPrefs().project).toBe("Web");
});

test("a fresh install takes its home project from the first PBI", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Ledger" },
      ];
    if (cmd === "search_pbis_all")
      return [{ id: 9, title: "Login flow", work_item_type: "Product Backlog Item", project: "Ledger" }];
  });
  renderApp();
  await screen.findByText("a@b.com");

  await pickPbiFromBar("login", /Login flow/);
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Ledger"));
  expect(storedPrefs().pbi?.id).toBe(9);
});

// The home project decides where Auto Test, API Templates and Playwright keep
// their files, so the pick that silently sets it says so.
test("the first PBI that becomes the home project says so", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const info = vi.spyOn(toast, "info");
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects")
        return [
          { id: "p1", name: "Web" },
          { id: "p2", name: "Ledger" },
        ];
      if (cmd === "search_pbis_all")
        return [{ id: 9, title: "Login flow", work_item_type: "Product Backlog Item", project: "Ledger" }];
    });
    renderApp();
    await screen.findByText("a@b.com");
    await pickPbiFromBar("login", /Login flow/);
    await vi.waitFor(() => expect(storedPrefs().project).toBe("Ledger"));
    const told = info.mock.calls.filter((c) => String(c[0]).startsWith("Home project set to"));
    expect(told).toHaveLength(1);
    expect(told[0][0]).toBe("Home project set to Ledger. Change it in Settings.");
  } finally {
    info.mockRestore();
  }
});

test("a home project that was already set is not announced when a PBI is picked", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const info = vi.spyOn(toast, "info");
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects")
        return [
          { id: "p1", name: "Web" },
          { id: "p2", name: "Payroll" },
        ];
      if (cmd === "search_pbis_all") return [PAYROLL_PBI];
    });
    renderApp();
    await screen.findByText("a@b.com");
    await pickPbiFromBar("pay", /Pay run/);
    await vi.waitFor(() => expect(storedPrefs().pbi?.project).toBe("Payroll"));
    expect(info.mock.calls.filter((c) => String(c[0]).startsWith("Home project set to"))).toHaveLength(0);
  } finally {
    info.mockRestore();
  }
});

test("a fresh install with Auto Test files in one project takes that project as home", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const probes: Array<Record<string, unknown>> = [];
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Ledger" },
      ];
    if (cmd === "projects_with_autorun_files") {
      probes.push(args as Record<string, unknown>);
      return ["Ledger"];
    }
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Ledger"));
  expect(probes).toHaveLength(1);
  expect(probes[0]).toEqual({ organization: "acme", projects: ["Web", "Ledger"] });
});

test("an install that already has a home project is not asked about Auto Test files", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const asked: string[] = [];
  signedInMocks((cmd) => {
    asked.push(cmd);
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "HRM" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(asked).toContain("list_projects"));
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50));
  });
  expect(asked).not.toContain("projects_with_autorun_files");
  expect(storedPrefs().project).toBe("Web");
});

test("a fresh install with an HRM project takes it as home, whatever the case", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: " Hrm " },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(storedPrefs().project).toBe(" Hrm "));
});

test("a saved home project stays when HRM is there too", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const asked: string[] = [];
  signedInMocks((cmd) => {
    asked.push(cmd);
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "HRM" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(asked).toContain("list_projects"));
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50));
  });
  expect(storedPrefs().project).toBe("Web");
});

test("with no HRM the single Auto Test files project is still the default home", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "projects_with_autorun_files") return ["Payroll"];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Payroll"));
});

test("exactly one project is chosen for you", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Only" }];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Only"));
});

test("switched off, exactly one project is chosen for you and its selector is hidden", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.setItem("tcm-v2-all-projects", "0");
  savedPrefs({ project: "Old" });
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Only" }];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Only"));
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();
});

test("an existing install is told once that projects show together", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.removeItem("tcm-v2-all-projects-notice");
  const info = vi.spyOn(toast, "info");
  const told = () => info.mock.calls.filter((c) => c[0] === "Projects now show together");
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects")
        return [
          { id: "p1", name: "Web" },
          { id: "p2", name: "Payroll" },
        ];
    });
    const first = renderApp();
    await screen.findByText("a@b.com");
    expect(await screen.findByText("Projects now show together")).toBeInTheDocument();
    expect(told()).toHaveLength(1);
    expect(String(told()[0][1]?.description)).toContain("Treat all projects as one");
    first.unmount();

    renderApp();
    await screen.findByText("a@b.com");
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(told()).toHaveLength(1);
  } finally {
    info.mockRestore();
  }
});

// With one project there is nothing to show together, so the notice would only
// puzzle. The key is still written, so a project added later is not announced.
test("an existing install with one project is not told, and the notice is spent", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.removeItem("tcm-v2-all-projects-notice");
  const info = vi.spyOn(toast, "info");
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    });
    renderApp();
    await screen.findByText("a@b.com");
    await vi.waitFor(() => expect(localStorage.getItem("tcm-v2-all-projects-notice")).toBe("1"));
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(info.mock.calls.filter((c) => c[0] === "Projects now show together")).toHaveLength(0);
  } finally {
    info.mockRestore();
  }
});

test("the notice says only what the projects do together now", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.removeItem("tcm-v2-all-projects-notice");
  const info = vi.spyOn(toast, "info");
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects")
        return [
          { id: "p1", name: "Web" },
          { id: "p2", name: "Payroll" },
        ];
    });
    renderApp();
    await screen.findByText("a@b.com");
    expect(await screen.findByText("Projects now show together")).toBeInTheDocument();
    const text = String(info.mock.calls.find((c) => c[0] === "Projects now show together")?.[1]?.description);
    expect(text).toContain("PBIs from every project");
    expect(text).toContain("home project");
    expect(text).toContain("turn off Treat all projects as one in Settings, under General");
    // The boards, suites and pull requests are still one project at a time.
    expect(text).not.toMatch(/boards|suites|pull requests|test cases/i);
  } finally {
    info.mockRestore();
  }
});

test("a fresh install is not told that projects show together", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.removeItem("tcm-v2-all-projects-notice");
  const info = vi.spyOn(toast, "info");
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    });
    renderApp();
    await screen.findByText("a@b.com");
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(info.mock.calls.filter((c) => c[0] === "Projects now show together")).toHaveLength(0);
  } finally {
    info.mockRestore();
  }
});

test("turning the switch off keeps the PBI and selects its project", async () => {
  savedPrefs({ pbi: PAYROLL_PBI });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  expect(await screen.findByText("Pay run")).toBeInTheDocument();

  act(() => saveAllProjects(false));

  // The selector comes back pre-filled with the PBI's project, and the PBI stays.
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Project" })).toHaveTextContent("Payroll"),
  );
  expect(screen.getByText("Pay run")).toBeInTheDocument();
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Payroll"));
  expect(storedPrefs().pbi?.id).toBe(7);
});

test("turning the switch off with the PBI in the home project changes nothing", async () => {
  savedPrefs({ pbi: { ...PAYROLL_PBI, project: "Web" } });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  expect(await screen.findByText("Pay run")).toBeInTheDocument();

  act(() => saveAllProjects(false));
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Project" })).toHaveTextContent("Web"),
  );
  expect(screen.getByText("Pay run")).toBeInTheDocument();
  expect(storedPrefs().project).toBe("Web");
});

test("turning the switch on again changes nothing else", async () => {
  localStorage.setItem("tcm-v2-all-projects", "0");
  savedPrefs({ pbi: { ...PAYROLL_PBI, project: "Web" } });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  expect(await screen.findByText("Pay run")).toBeInTheDocument();

  act(() => saveAllProjects(true));
  await waitFor(() => expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument());
  expect(screen.getByText("Pay run")).toBeInTheDocument();
  expect(storedPrefs().project).toBe("Web");
});

// The walkthrough runs on sample data and must not change a real choice: the
// switch is refused while it is up, so the home project cannot follow it.
test("the switch is refused while the tour runs", async () => {
  savedPrefs({ pbi: PAYROLL_PBI });
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await startTour();

  act(() => saveAllProjects(false));
  expect(allProjectsSnapshot()).toBe(true);
  expect(localStorage.getItem("tcm-v2-all-projects")).toBeNull();
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();

  // Ending the tour puts everything back: the home project is still the one
  // that was saved, and so is the PBI.
  fireEvent.click(screen.getByText("Skip tour"));
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Interface tour" })).not.toBeInTheDocument());
  expect(await screen.findByText("Pay run")).toBeInTheDocument();
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(storedPrefs().project).toBe("Web");
  expect(storedPrefs().pbi?.id).toBe(7);
  expect(allProjectsSnapshot()).toBe(true);
});

// Settings' General card holds the switch and the Home project picker. The
// switch is the store's own setter (so the tour refuses it); the picker moves
// the home project that Auto Test and the other per-project files use.
test("the Settings switch turns the projects off and the bar gets its Project selector", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  savedPrefs();
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();

  fireEvent.click(screen.getByLabelText("Settings"));
  const toggle = await screen.findByRole("switch", { name: "Treat all projects as one" });
  expect(toggle).toBeChecked();
  fireEvent.click(toggle);

  expect(localStorage.getItem("tcm-v2-all-projects")).toBe("0");
  await waitFor(() => expect(screen.getByRole("switch", { name: "Treat all projects as one" })).not.toBeChecked());
  expect(screen.queryByRole("combobox", { name: "Home project" })).not.toBeInTheDocument();
  expect(await screen.findByRole("combobox", { name: "Project" })).toHaveTextContent("Web");
});

test("the Settings Home project picker changes the home project", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  savedPrefs();
  signedInMocks((cmd) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.click(screen.getByLabelText("Settings"));
  const picker = await screen.findByRole("combobox", { name: "Home project" });
  expect(picker).toHaveTextContent("Web");
  fireEvent.click(picker);
  fireEvent.click(screen.getByRole("option", { name: "Payroll" }));

  await waitFor(() => expect(storedPrefs().project).toBe("Payroll"));
  expect(screen.getByRole("combobox", { name: "Home project" })).toHaveTextContent("Payroll");
});

/// Together, the Pull Requests screen lists the whole organization, so the
/// project it stands for only fills in for a pull request that names none.
/// This one names none, which makes the screen's own project visible: its
/// threads are read in it. (A pull request that names a project is read in
/// that one - see "in combined mode a pull request notification opens in its
/// own project without switching".)
const PROJECTLESS_PR = {
  id: 8,
  title: "Tidy the docs",
  repo: "docs",
  repo_id: "repo-docs",
  project: "",
  status: "active",
  closed: "",
  merge_commit: "",
  author: "Sam",
  source_branch: "feature/docs",
  target_branch: "main",
  created: "2026-07-18T01:00:00Z",
  description: "",
  is_draft: false,
  has_conflicts: false,
  my_vote: 0,
  reviewers: [],
  web_url: "https://example.invalid/pr/8",
};

/// What the screen is asked while the projects show together. Records the
/// project each pull request's threads are read in.
function togetherPrAnswers(
  asked: Array<{ organization: string; project: string }>,
  cmd: string,
  args: unknown,
): unknown {
  if (cmd === "pr_overview_all")
    return { awaiting: [], mine: [PROJECTLESS_PR], coverage: { shown: 0, total: 0 } };
  if (cmd === "list_repos_all") return [];
  if (cmd === "pr_threads") {
    asked.push(args as { organization: string; project: string });
    return [];
  }
  return undefined;
}

/// Search Suites hands a set of work item ids to Update Test Cases. The ids
/// belong to one project, so a PBI of another project (which moves the
/// effective project) drops them, exactly as a project change does; a PBI of
/// the same project leaves them alone.
async function handSuiteCasesToEdit(search: unknown[], prefs: Record<string, unknown> = {}) {
  savedPrefs({ section: "suites", ...prefs });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    // Only Web has a plan: Search Suites lists every project together.
    if (cmd === "list_plans_with_suites")
      return (args as { project: string }).project !== "Web"
        ? []
        : [
            {
              plan: { id: 9, name: "Auth - Test Plan", area_path: "Proj\\Auth", root_suite_id: 90 },
              suites: [{ id: 95, name: "Regression", suite_type: "staticTestSuite", requirement_id: null, parent_id: null }],
            },
          ];
    if (cmd === "list_test_points")
      return [
        {
          point_id: 7,
          test_case_id: 201,
          test_case_name: "Valid login",
          config_name: "W10",
          tester: "",
          last_outcome: "",
          last_run_id: null,
          last_result_id: null, tags: "",
        },
      ];
    if (cmd === "search_pbis_all") return search;
  });
  renderApp();
  await screen.findByText("a@b.com");
  await screen.findByText("Regression");
  fireEvent.click(screen.getAllByText("Edit cases")[0]);
  expect(await screen.findByText(/Showing cases handed over from Search Suites/)).toBeInTheDocument();
}

test("a PBI of another project drops the cases handed over from Search Suites", async () => {
  await handSuiteCasesToEdit([PAYROLL_PBI]);
  await pickPbiFromBar("pay", /Pay run/);
  await waitFor(() =>
    expect(screen.queryByText(/Showing cases handed over from Search Suites/)).not.toBeInTheDocument(),
  );
});

// Switched off, a PBI of another project can be held with the home project
// unchanged (Import File's shared-draft switch does it). Turning the switch on
// then moves the effective project to the PBI's, so the work item ids of the
// home project go, the same rule a PBI pick follows.
test("turning the switch on drops the cases handed over when the project moves", async () => {
  localStorage.setItem("tcm-v2-all-projects", "0");
  await handSuiteCasesToEdit([], { pbi: PAYROLL_PBI });
  act(() => saveAllProjects(true));
  await waitFor(() =>
    expect(screen.queryByText(/Showing cases handed over from Search Suites/)).not.toBeInTheDocument(),
  );
});

test("turning the switch on keeps the cases handed over when the project stays", async () => {
  localStorage.setItem("tcm-v2-all-projects", "0");
  await handSuiteCasesToEdit([], { pbi: { ...PAYROLL_PBI, project: "Web" } });
  act(() => saveAllProjects(true));
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(screen.getByText(/Showing cases handed over from Search Suites/)).toBeInTheDocument();
});

/// A static suite's Run Tests opens Run Tests on that folder (no PBI needed);
/// its x goes back to the PBI's Run Tests, or to Test plans with none.
async function openFolderInRunTests(prefs: Record<string, unknown>) {
  savedPrefs({ section: "suites", ...prefs });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "ensure_pbi_suite") return { plan_id: 8, plan_name: "PBI plan", suite_id: 81 };
    if (cmd === "list_plans_with_suites")
      return [
        {
          plan: { id: 9, name: "Auth - Test Plan", area_path: "Proj\Auth", root_suite_id: 90 },
          suites: [{ id: 95, name: "Regression", suite_type: "staticTestSuite", requirement_id: null, parent_id: null }],
        },
      ];
    if (cmd === "list_test_points") return [];
  });
  renderApp();
  await screen.findByText("Regression");
  fireEvent.click(screen.getByRole("button", { name: "More actions for Regression" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Run Tests" }));
  expect(await screen.findByRole("heading", { name: "Run tests for Regression" })).toBeInTheDocument();
}

test("a folder's Run Tests goes back to the PBI's Run Tests", async () => {
  await openFolderInRunTests({ pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item" } });
  fireEvent.click(screen.getByRole("button", { name: "Back to PBI #42" }));
  expect(await screen.findByRole("heading", { name: "Run tests for #42" })).toBeInTheDocument();
});

test("a folder's Run Tests with no PBI goes back to Test plans", async () => {
  await openFolderInRunTests({});
  fireEvent.click(screen.getByRole("button", { name: "Back to Test plans" }));
  expect(await screen.findByRole("heading", { name: "Search Suites" })).toBeInTheDocument();
});

test("a PBI of the same project keeps the cases handed over from Search Suites", async () => {
  await handSuiteCasesToEdit([{ ...PAYROLL_PBI, project: "Web" }]);
  // The effective project is the home project (Web) before and after.
  await pickPbiFromBar("pay", /Pay run/);
  await screen.findByText("Pay run");
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(screen.getByText(/Showing cases handed over from Search Suites/)).toBeInTheDocument();
});

// The cases belong to the project of the plan they were listed from. With no
// PBI the effective project is the home project (Web), so Update Test Cases
// has to aim its own calls at Payroll - the permission to delete, and with it
// every delete, edit and tag.
test("handed-over cases from another project are edited in their own project", async () => {
  savedPrefs({ section: "suites" });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const deleteAsks: Array<Record<string, unknown>> = [];
  const pointReads: Array<Record<string, unknown>> = [];
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "list_plans_with_suites")
      return (args as { project: string }).project === "Payroll"
        ? [
            {
              plan: { id: 12, name: "Payslip - Test Plan", area_path: "Payroll\\Slips", root_suite_id: 120 },
              suites: [
                { id: 121, name: "Slip regression", suite_type: "staticTestSuite", requirement_id: null, parent_id: null },
              ],
            },
          ]
        : [];
    if (cmd === "list_test_points") {
      pointReads.push(args as Record<string, unknown>);
      return [
        {
          point_id: 7,
          test_case_id: 301,
          test_case_name: "Pay a slip",
          config_name: "W10",
          tester: "",
          last_outcome: "",
          last_run_id: null,
          last_result_id: null, tags: "",
        },
      ];
    }
    if (cmd === "can_delete_test_cases") {
      deleteAsks.push(args as Record<string, unknown>);
      return true;
    }
    if (cmd === "test_cases_by_ids") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await screen.findByText("Slip regression");
  fireEvent.click(screen.getAllByText("Edit cases")[0]);
  expect(await screen.findByText(/Showing cases handed over from Search Suites/)).toBeInTheDocument();

  // The ids were read in Payroll, and the screen asks about deleting there.
  expect(pointReads.map((a) => a.project)).toEqual(["Payroll"]);
  await vi.waitFor(() => expect(deleteAsks.map((a) => a.project)).toContain("Payroll"));
  // The home project is untouched by the hand-over.
  expect(storedPrefs().project).toBe("Web");
});

// Manage hands over the suite and its plan's project: Suite Management opens
// the plan in Payroll and reads and writes the suite there, though the home
// project (and so the effective project, with no PBI) is Web.
test("a suite managed from another project's plan is opened in its own project", async () => {
  savedPrefs({ section: "suites" });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const entryReads: Array<Record<string, unknown>> = [];
  const planReads: string[] = [];
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "list_plans_with_suites") {
      planReads.push((args as { project: string }).project);
      return (args as { project: string }).project === "Payroll"
        ? [
            {
              plan: { id: 12, name: "Payslip - Test Plan", area_path: "Payroll\\Slips", root_suite_id: 120 },
              suites: [
                { id: 121, name: "Slip regression", suite_type: "staticTestSuite", requirement_id: null, parent_id: null },
              ],
            },
          ]
        : [];
    }
    if (cmd === "list_suite_entries") {
      entryReads.push(args as Record<string, unknown>);
      return [{ id: 301, sequence_number: 1, entry_type: "testCase" }];
    }
    if (cmd === "list_test_points")
      return [
        {
          point_id: 7,
          test_case_id: 301,
          test_case_name: "Pay a slip",
          config_name: "W10",
          tester: "",
          last_outcome: "",
          last_run_id: null,
          last_result_id: null, tags: "",
        },
      ];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await screen.findByText("Slip regression");
  fireEvent.click(screen.getByRole("button", { name: "More actions for Slip regression" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Manage" }));

  expect(await screen.findByText("Showing the suite you picked in Search Suites.")).toBeInTheDocument();
  expect(await screen.findByRole("list", { name: "Test cases in Slip regression" })).toBeInTheDocument();
  expect(entryReads.map((a) => a.project)).toEqual(["Payroll"]);
  // Nothing was read for the home project's plans beyond the one combined walk.
  expect(planReads.filter((p) => p === "Payroll")).toHaveLength(1);
  expect(storedPrefs().project).toBe("Web");
});

// The probe for Auto Test files is a local check that can answer after the
// person has moved to another organization: its answer belongs to the old one.
test("a late Auto Test files answer for an old organization is ignored", async () => {
  savedPrefs({ project: "" });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  let answerFirst: (v: string[]) => void = () => {};
  let probes = 0;
  // Two organizations (signedInMocks answers with one), so the picker shows.
  mockIPC((cmd) => {
    if (cmd === "modules_get") return EVERY_MODULE;
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "list_orgs")
      return [
        { name: "acme", url: "" },
        { name: "other", url: "" },
      ];
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Ledger" },
      ];
    if (cmd === "projects_with_autorun_files") {
      probes += 1;
      if (probes === 1) return new Promise<string[]>((res) => (answerFirst = res));
      return [];
    }
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(probes).toBe(1));

  // Move to the other organization while the first probe is still out.
  const orgBox = await screen.findByRole("combobox", { name: "Organization" });
  fireEvent.click(orgBox);
  fireEvent.click(await screen.findByRole("option", { name: "other" }));
  await vi.waitFor(() => expect(storedPrefs().org).toBe("other"));
  await vi.waitFor(() => expect(probes).toBe(2));

  await act(async () => {
    answerFirst(["Ledger"]);
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(storedPrefs().org).toBe("other");
  expect(storedPrefs().project).toBe("");
});

test("the bridge is pushed the home project and the switch", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  savedPrefs({ pbi: PAYROLL_PBI });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));
  const last = pushes[pushes.length - 1];
  // The PBI is in Payroll; the assistant's default stays the home project.
  expect(last.project).toBe("Web");
  expect(last.switches).toMatchObject({ allProjects: true });
});

test("a PBI from another project is not pushed to the bridge as the project", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "search_pbis_all") return [PAYROLL_PBI];
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));

  await pickPbiFromBar("pay", /Pay run/);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 600));
  });
  expect(pushes.every((p) => p.project === "Web")).toBe(true);
});

test("combined mode copies the home project's recent PBIs to the organization-wide list", async () => {
  const old = JSON.stringify([{ id: 5, title: "Older", work_item_type: "Product Backlog Item" }]);
  localStorage.setItem("tcm-v2-recent-pbis:acme/Web", old);
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(localStorage.getItem("tcm-v2-recent-pbis:acme/*")).not.toBeNull());
  const seeded = JSON.parse(localStorage.getItem("tcm-v2-recent-pbis:acme/*")!);
  expect(seeded).toEqual([{ id: 5, title: "Older", work_item_type: "Product Backlog Item", project: "Web" }]);
  // The per-project list is exactly as it was.
  expect(localStorage.getItem("tcm-v2-recent-pbis:acme/Web")).toBe(old);
});

test("switched off, nothing is copied to the organization-wide recents", async () => {
  localStorage.setItem("tcm-v2-all-projects", "0");
  localStorage.setItem(
    "tcm-v2-recent-pbis:acme/Web",
    JSON.stringify([{ id: 5, title: "Older", work_item_type: "Product Backlog Item" }]),
  );
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50));
  });
  expect(localStorage.getItem("tcm-v2-recent-pbis:acme/*")).toBeNull();
});

/// The old trial switch on the AI Bridge tab is gone: when an older version
/// left it on, App saves the starting writing style switched on, once, at
/// start - the AI Bridge tab need never be opened - and drops the key.
test("App moves an old trial switch that was on into the writing style at start", async () => {
  const saves: unknown[] = [];
  localStorage.setItem("tcm-v2-risk-tiered-guide", "1");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [];
    if (cmd === "writing_style_get") return { enabled: false, text: "## Rules" };
    if (cmd === "writing_style_save") {
      saves.push((args as { style: unknown }).style);
      return null;
    }
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(saves).toEqual([{ enabled: true, text: "## Rules" }]));
  await vi.waitFor(() => expect(localStorage.getItem("tcm-v2-risk-tiered-guide")).toBeNull());
});

test("App saves no writing style when there is no old trial switch", async () => {
  let saves = 0;
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [];
    if (cmd === "writing_style_get") return { enabled: false, text: "## Rules" };
    if (cmd === "writing_style_save") {
      saves += 1;
      return null;
    }
  });
  renderApp();
  await screen.findByText("a@b.com");
  expect(saves).toBe(0);
});

/// Who each database signs in as - what `db_databases` answers. The login
/// never reaches the webview, only the user name the write rule reads.
const DB_VIEWS = [
  {
    id: "dev-read", label: "Dev - read only", shipped: true, server: "s", port: null, database: "d",
    user: "sgdev01db02_readonly", trust_cert: true, has_password: true, customised: false,
  },
  {
    id: "dev-login", label: "Dev - dev login", shipped: true, server: "s", port: null, database: "d",
    user: "sgdev01db01_devlogin", trust_cert: true, has_password: true, customised: false,
  },
];

/// The write switch is only half the permission - the Rust side also
/// requires the server to have said the database's login may write, and
/// refuses a write when either is missing. What reaches the assistant has to
/// say so too: pushing the raw switch would claim writes are allowed on a
/// read-only database, which is not true.
test("db_writes pushed to the bridge is the switch AND the server's verdict, not the raw switch", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }),
  );
  // Otherwise the first-run tour auto-starts 800ms after sign-in and takes
  // over org/project with its own sample data, which would confound this
  // test's later assertions with an unrelated effect.
  localStorage.setItem("tcm-v2-tour-done", "yes");
  saveSelectedDb("dev-read");
  saveDbWrites(true); // the switch is ON, but the server says this database's login cannot write
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "db_databases") return DB_VIEWS;
    // What the server said: only the dev login's account may write (a name
    // proves nothing - the verdict is what counts).
    if (cmd === "db_write_verdicts") {
      const check = (can_write: boolean) => ({ can_write, checked_at: 1795000000000, reason: "" });
      return [
        { id: "dev-read", check: check(false) },
        { id: "dev-login", check: check(true) },
      ];
    }
    
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));
  expect(pushes[pushes.length - 1]).toMatchObject({
    dbId: "dev-read",
    switches: expect.objectContaining({ dbWrites: false }),
  });

  // The switch never moved - only the database did, to one the server lets write.
  // The same switch state must now push true.
  act(() => saveSelectedDb("dev-login"));
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({
      dbId: "dev-login",
      switches: expect.objectContaining({ dbWrites: true }),
    }),
  );
});

/// Choosing databases in quick succession is a burst of store changes, and
/// each used to push a `set_bridge_context` + `bridge_status` IPC pair.
/// App debounces that push - and what it pushes is the chosen database's
/// ID. Rust resolves the login; a connection string must never cross here.
test("database choices are debounced into one bridge-context push carrying the id", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }),
  );
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "db_databases") return DB_VIEWS;
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));
  // Nothing chosen yet: the bridge is told "none", not an empty string.
  expect(pushes[pushes.length - 1]).toMatchObject({ dbId: null });
  const afterSignIn = pushes.length;

  vi.useFakeTimers();
  try {
    act(() => {
      saveSelectedDb("dev-read");
      saveSelectedDb("own");
      saveSelectedDb("dev-read");
    });
    // Still inside the debounce window - nothing pushed for any of the
    // three yet.
    expect(pushes.length).toBe(afterSignIn);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    // Exactly one push for the whole burst, carrying the LAST choice.
    expect(pushes.length).toBe(afterSignIn + 1);
    const last = pushes[pushes.length - 1];
    expect(last.dbId).toBe("dev-read");
    expect(String(last.dbId)).not.toContain("=");
  } finally {
    vi.useRealTimers();
  }
});

/// The assistants start from the PBI the person picked in the top bar
/// (`get_current_pbi`), so the bridge is told it - and told when it goes.
test("the selected PBI is pushed to the bridge and cleared when the person clears it", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "manual",
      pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item", project: "Web" },
      workMode: false,
    }),
  );
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));
  expect(pushes[pushes.length - 1]).toMatchObject({
    switches: expect.objectContaining({ pbi: { id: 42, title: "Login flow", project: "Web" } }),
  });

  fireEvent.click(await screen.findByLabelText("Clear PBI"));
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({ switches: expect.objectContaining({ pbi: null }) }),
  );
});

/// A PBI belongs to its org: switching org must take it off the bridge at
/// once, even while no project is chosen yet (nothing else is pushed then).
test("an org switch clears the PBI on the bridge before any project is chosen", async () => {
  const cleared: number[] = [];
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "manual",
      pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item", project: "Web" },
      workMode: false,
    }),
  );
  localStorage.setItem("tcm-v2-tour-done", "yes");
  mockIPC((cmd) => {
    if (cmd === "modules_get") return EVERY_MODULE;
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }, { name: "beta", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }, { id: "p2", name: "Api" }];
    if (cmd === "clear_bridge_pbi") {
      cleared.push(Date.now());
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  const before = cleared.length;
  fireEvent.click(await screen.findByRole("combobox", { name: "Organization" }));
  fireEvent.click(await screen.findByRole("option", { name: "beta" }));
  await vi.waitFor(() => expect(cleared.length).toBeGreaterThan(before));
});

test("a project switch pushes the PBI as cleared", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  saveAllProjects(false);
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "manual",
      pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item", project: "Web" },
      workMode: false,
    }),
  );
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }, { id: "p2", name: "Api" }];
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({ switches: expect.objectContaining({ pbi: { id: 42, title: "Login flow", project: "Web" } }) }),
  );
  fireEvent.click(await screen.findByRole("combobox", { name: "Project" }));
  fireEvent.click(await screen.findByRole("option", { name: "Api" }));
  await vi.waitFor(() =>
    expect(pushes[pushes.length - 1]).toMatchObject({ project: "Api", switches: expect.objectContaining({ pbi: null }) }),
  );
});

test("signed out, the bridge's PBI is cleared", async () => {
  const cleared: number[] = [];
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") return null;
    if (cmd === "clear_bridge_pbi") {
      cleared.push(1);
      return null;
    }
  });
  renderApp();
  await screen.findByRole("button", { name: /sign in with microsoft/i });
  await vi.waitFor(() => expect(cleared.length).toBeGreaterThan(0));
});

/// A connection string saved before databases had ids moves into Rust at
/// start, BEFORE the bridge is told anything - so the first push already
/// names the database it became, and the string leaves the webview.
test("a legacy connection string is migrated before the first bridge push", async () => {
  const pushes: Array<Record<string, unknown>> = [];
  const imported: string[] = [];
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Web", section: "manual", pbi: null, workMode: false }),
  );
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.setItem(
    "tcm-v2-db-mcp",
    JSON.stringify({
      exe_path: "",
      db_type: "mssql",
      schema_filter: "",
      connection_string: "Server=s;Database=d;User Id=sgdev01db02_readonly;Password=p;",
    }),
  );
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "db_databases") return DB_VIEWS;
    if (cmd === "import_legacy_db_connection") {
      imported.push((args as { connectionString: string }).connectionString);
      // Slower than the push's 400ms debounce: an App that did not wait
      // for the move would push "none" first.
      return new Promise((resolve) => setTimeout(() => resolve("dev-read"), 700));
    }
    if (cmd === "set_bridge_context") {
      pushes.push(args as Record<string, unknown>);
      return null;
    }
    if (cmd === "bridge_status") return { port: 1, mcp_exe: "x" };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await vi.waitFor(() => expect(pushes.length).toBeGreaterThan(0));
  expect(imported).toHaveLength(1);
  expect(pushes[0]).toMatchObject({ dbId: "dev-read" });
  // The string has left the webview, and the key it sat under with it.
  expect(localStorage.getItem("tcm-v2-db-mcp")).toBeNull();
});

/// The last manual step in the AI loop. `begin_test_case_writing` already
/// makes the developer say where the JSON goes, so the app can start
/// watching that path before the assistant has written a line - and the
/// existing watcher then folds the file in by itself.
test("the path from begin_test_case_writing starts being watched", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "ai",
      pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item" },
      workMode: false,
    }),
  );
  // `shouldMockEvents` is the supported way to make the mock's `emit` reach
  // handlers registered by `listen`; without it the two never connect, and
  // `plugin:event|listen` must be left to the mock rather than stubbed here.
  mockIPC(
    (cmd) => {
      if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
      if (cmd === "check_update") return null;
      if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
      if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
      if (cmd === "list_test_case_fields") return [];
      return undefined;
    },
    { shouldMockEvents: true },
  );

  renderApp();
  await screen.findByText("a@b.com");

  // Nothing is watched until intake settles on a path.
  expect(localStorage.getItem("tcm-v2-watch:acme/42")).toBeNull();

  const { emit } = await import("@tauri-apps/api/event");
  const deliver = (path: string) =>
    act(async () => {
      await emit("intake-output-path", { path });
    });

  await deliver("C:/drafts/login-cases.json");
  await vi.waitFor(() => {
    const raw = localStorage.getItem("tcm-v2-watch:acme/42");
    expect(raw).toBeTruthy();
    expect(JSON.parse(raw as string)).toEqual([
      { path: "C:/drafts/login-cases.json", stamp: "", snapshot: [] },
    ]);
  });

  // Re-running begin with the same answers must not reset a file already
  // being followed: that would drop its snapshot, and the next edit would
  // read as though every case in the file were new.
  localStorage.setItem(
    "tcm-v2-watch:acme/42",
    JSON.stringify([
      { path: "C:/drafts/login-cases.json", stamp: "abc", snapshot: [{ title: "kept" }] },
    ]),
  );
  await deliver("C:/drafts/login-cases.json");
  const after = JSON.parse(localStorage.getItem("tcm-v2-watch:acme/42") as string);
  expect(after[0].stamp).toBe("abc");
  expect(after[0].snapshot).toHaveLength(1);
});
// Review C1 (feat/local-answers): a queued upload for the feature's own PBI
// announced its file while the bar still held another PBI, and the watch was
// saved under the bar's PBI - so the cases later imported into the wrong one.
test("a queue file announced for another PBI is watched under that PBI, not the bar's", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "ai",
      pbi: { id: 42, title: "Login flow", work_item_type: "Product Backlog Item" },
      workMode: false,
    }),
  );
  mockIPC(
    (cmd) => {
      if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
      if (cmd === "check_update") return null;
      if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
      if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
      if (cmd === "list_test_case_fields") return [];
      return undefined;
    },
    { shouldMockEvents: true },
  );
  renderApp();
  await screen.findByText("a@b.com");
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("intake-output-path", { path: "C:/work/upload/pbi-170204.json", pbi: 170204 });
  });
  await vi.waitFor(() => {
    const raw = localStorage.getItem("tcm-v2-watch:acme/170204");
    expect(raw).toBeTruthy();
    expect(JSON.parse(raw as string)).toEqual([{ path: "C:/work/upload/pbi-170204.json", stamp: "", snapshot: [] }]);
  });
  expect(localStorage.getItem("tcm-v2-watch:acme/42")).toBeNull();
});
test("update banner appears when a newer version exists", async () => {
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") return { available: "0.5.0", blocked: null };
  });
  renderApp();
  expect(await screen.findByText(/Version 0.5.0 is available/)).toBeInTheDocument();
});

// The apply happens after the app has exited, so a failed one used to be
// invisible: the app restarted on the old version and the banner just came
// back, as if the click had done nothing. When the backend reports that the
// last attempt did not land, the banner says WHY - files in use - and what
// to do about it, instead of blandly re-offering the same version.
test("a failed update attempt is explained, not silently re-offered", async () => {
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update")
      return { available: "0.5.0", blocked: null, failed_attempt: "0.5.0" };
  });
  renderApp();
  expect(await screen.findByText(/couldn't finish - another program was using/)).toBeInTheDocument();
  // The way out is still one click away.
  expect(screen.getByRole("button", { name: /restart to update/i })).toBeInTheDocument();
  expect(screen.queryByText(/Version 0.5.0 is available/)).not.toBeInTheDocument();
});

/// The app is left open for days, so a launch-only check means a release
/// lands and nobody hears about it until they next restart. It re-checks
/// every hour, and silently: nothing appears until there is something to
/// say, and the banner is still the only thing that says it.
test("a release published while the app is open is noticed within the hour", async () => {
  // Only the scheduling primitives. Faking microtasks/rAF/performance as
  // well deadlocks React's scheduler against `act`, which reads as a
  // five-second timeout with no clue attached.
  vi.useFakeTimers({
    toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"],
  });
  let checks = 0;
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") {
      checks += 1;
      // Nothing on launch; a release lands between the first and second.
      return checks === 1 ? { available: null, blocked: null } : { available: "9.9.9", blocked: null };
    }
  });
  // The clock is driven by hand rather than by `findBy*`: under fake
  // timers those two both want to own it and neither makes progress.
  const tick = async (ms: number) => {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });
  };
  try {
    renderApp();
    await tick(50);
    expect(screen.getByRole("button", { name: /sign in/i })).toBeInTheDocument();
    expect(checks).toBe(1);
    expect(screen.queryByText(/is available/)).not.toBeInTheDocument();

    await tick(60 * 60 * 1000 + 1_000);
    expect(checks).toBeGreaterThan(1);
    expect(screen.getByText(/Version 9.9.9 is available/)).toBeInTheDocument();
  } finally {
    vi.useRealTimers();
  }
});

/// The download is the part of an update that takes real time, and a
/// spinner says nothing about how much of it is left. The bar and the byte
/// pair both come from the SAME event - so what is checked here is that a
/// progress event reaches the screen, and that the two states either side
/// of it (nothing yet, finished) do not read as bytes that never arrived.
test("the update banner shows how much of the package has downloaded", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "resume_session") return { signed_in: false, account: null };
      if (cmd === "check_update") return { available: "0.5.0", blocked: null };
      // Never resolves: the download is still in flight for the whole test,
      // which is exactly the window the bar exists for.
      if (cmd === "apply_update") return new Promise(() => {});
    },
    { shouldMockEvents: true },
  );
  renderApp();
  fireEvent.click(await screen.findByRole("button", { name: /restart to update/i }));

  // Before the first event there is no size to report - and 0% would be a
  // claim, not a measurement.
  const bar = await screen.findByRole("progressbar");
  expect(bar).not.toHaveAttribute("aria-valuenow");
  expect(screen.getByText("Preparing…")).toBeInTheDocument();

  // The bar replaces the offer text on the same row: once the button is
  // clicked, "is available" has been answered, and the banner should not
  // grow a second line mid-download.
  expect(screen.queryByText(/is available/)).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /updating/i })).toBeDisabled();

  const { emit } = await import("@tauri-apps/api/event");
  const send = (percent: number, downloaded: number, total: number) =>
    act(async () => {
      await emit("update-progress", { percent, downloaded, total });
    });

  await send(35, 8_678_112, 24.8 * 1024 ** 2);
  await vi.waitFor(() => {
    expect(screen.getByText("8.3 MB of 24.8 MB")).toBeInTheDocument();
  });
  expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "35");

  // At 100% the bytes are all in and the wait is the install, not a
  // download - saying "24.8 MB of 24.8 MB" while nothing moves reads as a
  // stall.
  await send(100, 24.8 * 1024 ** 2, 24.8 * 1024 ** 2);
  await vi.waitFor(() => {
    expect(screen.getByText("Installing…")).toBeInTheDocument();
  });
});

// Azure DevOps throttles per user, not per app - the same slowdown can be
// hitting the person's browser tabs with no explanation, so the app has to
// say so when it happens. `note_server_delay` only re-fires the backing
// Rust event for a hold that is new or longer, but that guard lives on the
// Rust side; the frontend gets no such promise from the wire and must not
// assume it - a long import can still deliver two events close together
// (e.g. a slightly shorter one racing a longer one that already logged),
// so the toast itself has to debounce.
test("a slowdown toast appears once, and is debounced against a second event", async () => {
  mockIPC(
    (cmd) => {
      if (cmd === "resume_session") return { signed_in: false, account: null };
      if (cmd === "check_update") return null;
    },
    { shouldMockEvents: true },
  );
  renderApp();
  await screen.findByRole("button", { name: /sign in/i });

  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("slowdown-requested", { secs: 12 });
  });

  expect(await screen.findByText(/asked this app to slow down/i)).toBeInTheDocument();
  expect(screen.getByText(/12s/)).toBeInTheDocument();
  expect(screen.getByText(/Azure DevOps request rate/)).toBeInTheDocument();

  // A second event straight after must not produce a second toast.
  await act(async () => {
    await emit("slowdown-requested", { secs: 5 });
  });
  expect(screen.getAllByText(/asked this app to slow down/i)).toHaveLength(1);
});

/// A check that could not run is not the same as being up to date, and the
/// banner must not treat it as either - it has nothing to offer. The
/// difference is told to the person who ASKED, in the toast.
test("a failed update check shows no banner", async () => {
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: false, account: null };
    if (cmd === "check_update") return { available: null, blocked: "Could not reach the update feed" };
  });
  renderApp();
  await screen.findByRole("button", { name: /sign in/i });
  expect(screen.queryByText(/is available/)).not.toBeInTheDocument();
  expect(screen.queryByText(/Could not reach/)).not.toBeInTheDocument();
});

/** The tour has to be visibly running before we assert on it. */
async function startTour() {
  await act(async () => {
    window.dispatchEvent(new Event(START_TOUR_EVENT));
  });
  await screen.findByRole("dialog", { name: "Interface tour" });
}

/** The way on. A stop carrying a control of its own says "Continue" rather
 * than "Next" - the reader has just been handed something to do. */
const next = () =>
  fireEvent.click(screen.getByRole("button", { name: /^(Next|Continue)$/ }));

/** The tour never moves the app: a stop that lives somewhere else waits
 * for the user to click their way there. */
const tourWaiting = () =>
  screen.getByRole("dialog", { name: "Interface tour" }).getAttribute("data-waiting") === "true";

/** The ONE control the tour has left live - a rail row, or, for the two
 * destinations the rail cannot reach, a button in the context bar: the
 * pill that crosses into the Work Manager, or the Settings gear. Throws if
 * the lock has leaked. */
function liveControl(): HTMLElement {
  const nav = screen.getByRole("navigation");
  const rows = within(nav)
    .getAllByRole("button")
    .filter((b) => !(b as HTMLButtonElement).disabled);
  if (rows.length > 1) throw new Error(`${rows.length} rail controls are live, expected one`);
  if (rows.length === 1) return rows[0];
  const chrome = [
    ...screen.getAllByRole("button", { name: /^(Work Manager|Test Case Manager)$/ }),
    ...screen.getAllByRole("button", { name: /^(Settings|Close settings)$/ }),
  ].filter((b) => !(b as HTMLButtonElement).disabled);
  if (chrome.length !== 1)
    throw new Error(`${chrome.length} context bar controls are live, expected one`);
  return chrome[0];
}

/** Next when the tour offers it, otherwise the click it is waiting for. */
const advance = () => (tourWaiting() ? fireEvent.click(liveControl()) : next());

/** Walk the tour to stop `n` (1-based), doing whatever each stop asks. */
async function walkToStop(n: number) {
  const label = `${n} / ${TOUR_STEPS.length}`;
  for (let guard = 0; guard < 3 * TOUR_STEPS.length; guard++) {
    if (screen.queryByText(label) && !tourWaiting()) return;
    advance();
    await act(async () => {});
  }
  throw new Error(`the tour never reached stop ${n}`);
}

// Stop 5 rings the queue, and the queue is the one area on the route that
// is NOT fed by a command the tour stands in for - it comes off the saved
// draft, which is empty for everyone. The stop drew a ~12px ring around
// nothing. This walks the whole route and checks each ringed area is
// there AND has something in it.
//
// jsdom does no layout, so "an area with non-zero size" cannot be measured
// here: every element reports 0x0 whatever it holds. The honest proxy is
// content - an anchor wrapping a component that returned null renders
// empty, which is exactly the shape of the bug this catches.
test("every stop rings an area that is there, with something in it", async () => {
  // Every call that got past the tour's stand-ins and reached the real
  // IPC layer, for the "nothing about the sample org leaves the app"
  // assertion at the end.
  const calls: Array<{ cmd: string; args: unknown }> = [];
  signedInMocks((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await startTour();

  for (let i = 0; i < TOUR_STEPS.length; i++) {
    const step = TOUR_STEPS[i];
    const at = `stop ${i + 1} ("${step.title}")`;
    // Walking is the user's job now: a stop that lives elsewhere asks, and
    // this clicks the one control it left live.
    await walkToStop(i + 1);
    if (step.anchor) {
      await waitFor(() => {
        const found = document.querySelector(`[data-tour="${step.anchor}"]`);
        expect(found, `${at} rings nothing - no [data-tour="${step.anchor}"] on screen`).not.toBeNull();
        const el = found as HTMLElement;
        // The gear is the one anchor with no words in it by design.
        if (step.anchor === "settings") {
          expect(el.querySelector("svg"), `${at} rings an EMPTY box`).not.toBeNull();
        } else {
          expect(el.textContent?.trim(), `${at} rings an EMPTY box`).not.toBe("");
        }
      });
    }
  }

  // Every screen the tour opens must run on `tourBackend`'s stand-ins. A
  // command it does not stand in for reaches the real one with the SAMPLE
  // organisation in its arguments - a request to an organisation that does
  // not exist, made on the user's behalf. Suite Management's per-plan
  // "may I create suites here?" was exactly that, and nothing else in the
  // route would have noticed.
  const leaked = calls.filter((c) => JSON.stringify(c.args ?? {}).includes(TOUR_ORG));
  expect(
    [...new Set(leaked.map((c) => c.cmd))],
    "these commands were called with the tour's sample organisation - stand them in",
  ).toEqual([]);

  fireEvent.click(screen.getByText("Skip tour"));
  // Twenty-two stops, each waiting for a screen to mount: comfortably
  // under the 5s default on its own, but not while the whole suite is
  // running.
}, 45_000);

// A fresh install starts with no module on, and the tour runs for new users:
// the stop for a card that is not there is skipped, not described. (With
// every module on, the route test above rings the Database Access card.)
test("the tour skips the Database Access stop while Database Access is off", async () => {
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    if (cmd === "modules_get") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await startTour();

  const total = TOUR_STEPS.length - 1;
  const seen: string[] = [];
  for (let guard = 0; guard < 4 * total; guard++) {
    const dialog = screen.getByRole("dialog", { name: "Interface tour" });
    seen.push(dialog.textContent ?? "");
    if (screen.queryByText(`${total} / ${total}`) && !tourWaiting()) break;
    advance();
    await act(async () => {});
  }
  expect(screen.queryByText(`${total} / ${total}`)).toBeInTheDocument();
  expect(seen.join(" | ")).not.toContain("Database Access");
  fireEvent.click(screen.getByText("Skip tour"));
}, 45_000);

/// The theme stop is the one the person is meant to ACT on, and the whole
/// point of moving it out of the card is that they use the real swatches.
/// That cannot work while the shell below is inert - inert is inherited,
/// so every control under it is dead. It lifts for that stop only.
///
/// jsdom implements no hit testing and does not enforce `inert` either, so
/// this holds the attribute and the wiring; that the four swallow pieces
/// really leave a hole exactly over the ring is a hand check.
test("the theme stop hands the real swatches back, and the shell locks again after it", async () => {
  const was = getThemeChoice();
  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
      if (cmd === "list_plans_with_suites") return [];
      if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    });
    renderApp();
    await screen.findByText("a@b.com");

    // Open Settings the ordinary way FIRST, so there is a real answer to
    // "where does closing Settings take me back to" for the tour's own
    // click on the gear to leave alone.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await screen.findByText("Appearance");

    await startTour();
    const themeStop = TOUR_STEPS.findIndex((s) => s.act) + 1;
    expect(themeStop, "no stop is marked act - the theme stop has moved").toBeGreaterThan(0);
    await walkToStop(themeStop);

    // The shell around the screens is live again, just for this stop.
    const shell = () => screen.getByRole("main").parentElement as HTMLElement;
    expect(shell().hasAttribute("inert")).toBe(false);

    // ...and the swatches on the REAL Settings screen answer a click.
    fireEvent.click(await screen.findByRole("button", { name: "Theme Light" }));
    expect(getThemeChoice()).toBe("light");

    // The next stop is an ordinary one: the shell locks again.
    next();
    await waitFor(() => expect(shell().hasAttribute("inert")).toBe(true));

    fireEvent.click(screen.getByText("Skip tour"));
    await screen.findByText("Appearance");

    // The tour clicked the gear itself on its way to that stop. That must
    // not have overwritten where closing Settings takes the user back to -
    // which is where they were before the tour, not the sample tab the
    // tour happened to be on.
    fireEvent.click(screen.getByRole("button", { name: "Close settings" }));
    expect(await screen.findByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
  } finally {
    setThemeChoice(was);
  }
}, 45_000);

// The queue is served from a draft in storage, not from a command, so the
// tour has to hand it sample cases itself - and it must do that WITHOUT
// reading, writing or clearing the user's own draft. This proves both:
// the sample queue is on screen at the Manual Entry stop, and the real
// draft is byte-identical afterwards - including at every instant in
// between, which is where a seed-plus-guard would have clobbered it.
test("the tour's queue is populated and the real draft is never touched", async () => {
  const draft = [
    {
      title: "My own queued case",
      steps: [{ action: "Open the app", expected: "It opens" }],
      tags: "smoke",
      automation_status: "Not Automated",
      module_value: "",
      preconditions: "",
      update_id: null,
    },
  ];
  const REAL_KEY = "tcm-v2-draft:acme/99";
  const raw = JSON.stringify(draft);
  localStorage.setItem(REAL_KEY, raw);
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Payments",
      section: "manual",
      pbi: { id: 99, title: "Checkout", work_item_type: "Product Backlog Item" },
      workMode: false,
    }),
  );

  // Every value the real key is ever given, not just the one it ends on.
  const writes: string[] = [];
  const setItem = Storage.prototype.setItem;
  const removeItem = Storage.prototype.removeItem;
  const spy = vi
    .spyOn(Storage.prototype, "setItem")
    .mockImplementation(function (this: Storage, k: string, v: string) {
      if (k === REAL_KEY) writes.push(v);
      setItem.call(this, k, v);
    });
  const rmSpy = vi
    .spyOn(Storage.prototype, "removeItem")
    .mockImplementation(function (this: Storage, k: string) {
      if (k === REAL_KEY) writes.push("<removed>");
      removeItem.call(this, k);
    });

  try {
    signedInMocks((cmd) => {
      if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
      if (cmd === "list_plans_with_suites") return [];
      if (cmd === "ensure_pbi_suite") return { plan_id: 9, plan_name: "Plan", suite_id: 91 };
      if (cmd === "pbi_test_cases") return [];
      if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    });
    renderApp();
    await screen.findByText("a@b.com");
    // The user's own queue is on screen before the tour starts.
    expect(await screen.findByText(/Queue for PBI #99/)).toBeInTheDocument();

    await startTour();
    // Welcome, scope, item, form, batch - stop 5 is the queue.
    await walkToStop(5);

    const queue = await waitFor(() => {
      const el = document.querySelector('[data-tour="queue"]') as HTMLElement;
      expect(el?.textContent ?? "").toContain("Queue for PBI #4821");
      return el;
    });
    // A batch worth showing: several cases, and at least one update, so
    // the main button has both halves of its wording to say.
    expect(queue.textContent).toMatch(/Review \d+ test cases/);
    expect(queue.textContent).toContain("Update #");

    fireEvent.click(screen.getByText("Skip tour"));
    await screen.findByRole("heading", { name: "Manual Entry" });
    // The user's own queue is back - waited for, because the reload lands
    // a render after the scope changes (which is precisely why the save
    // has to sit that render out).
    expect(await screen.findByText("My own queued case")).toBeInTheDocument();
    // Awaited, not read synchronously: the heading and the case body do
    // not necessarily land in the same render, so a sync query here races
    // the one above. And given longer than this file's 5s query budget,
    // because this is the heaviest test in the suite - it walks the whole
    // tour and then waits on a teardown that restores the stand-in calls,
    // three overrides, seven pieces of state and a reloaded draft. Under
    // full-suite load that has taken over five seconds. The failure reads
    // as "the queue never came back" rather than "the machine was busy",
    // which has misdiagnosed this suite more than once.
    expect(
      await screen.findByText(/Queue for PBI #99/, undefined, { timeout: 8_000 }),
    ).toBeInTheDocument();

    // The sample queue was never saved anywhere...
    expect(localStorage.getItem("tcm-v2-draft:Northwind/4821")).toBeNull();
    // ...and the user's own draft came back exactly as it went in - at no
    // point did it hold anything else. Asserted with the spies still on,
    // so a late write would be caught too.
    expect(localStorage.getItem(REAL_KEY)).toBe(raw);
    for (const v of writes) expect(v).toBe(raw);
  } finally {
    spy.mockRestore();
    rmSpy.mockRestore();
  }
});

test("the tour shows sample data, then hands the app back untouched", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({ org: "acme", project: "Payments", section: "manual", pbi: null, workMode: false }),
  );
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  const realOrgs = commands.listOrgs;
  renderApp();
  await screen.findByText("a@b.com");

  await startTour();
  // Walk to the seventh stop (Update Test Cases), where the sample cases
  // are on screen: welcome, scope, item, form, batch, import, update.
  // The last two live on other tabs, so the tour asks instead of moving -
  // walkToStop clicks whichever row it left live.
  await walkToStop(7);
  expect(await screen.findByRole("heading", { name: "Update Test Cases" })).toBeInTheDocument();
  expect(await screen.findByText(/Guest checkout - a guest can pay by card/)).toBeInTheDocument();

  // Keep going, through View Test Cases, to Run Tests (ninth stop) - the
  // screen with its own suite-seed writer (RunPanel), separate from the
  // one App gates in its own warm-up effect. A walk that stopped short of
  // here is exactly what let that second writer go unnoticed.
  await walkToStop(9);
  expect(await screen.findByRole("heading", { name: "Run Tests" })).toBeInTheDocument();

  fireEvent.click(screen.getByText("Skip tour"));

  // Everything is back: real calls, real scope, and the saved context was
  // never overwritten with the sample one.
  expect(commands.listOrgs).toBe(realOrgs);
  expect(await screen.findByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
  expect(screen.queryByText(/Guest checkout/)).not.toBeInTheDocument();
  expect(JSON.parse(localStorage.getItem("tcm-v2-prefs")!)).toMatchObject({
    org: "acme",
    project: "Payments",
    pbi: null,
    workMode: false,
  });
  expect(localStorage.getItem("tcm-v2-repositories")).toBeNull();
  // Update Test Cases (the screen this walk passed through) reads its own
  // module/preconditions field refs straight from org/project props, not
  // through anything App gates - the guard has to be in saveFieldPrefs
  // itself, and this proves it held from here too. (A real
  // tcm-v2-fields:acme/Payments entry is fine - that one was written for
  // the actual scope, before the tour ever started.)
  expect(localStorage.getItem("tcm-v2-fields:Northwind/Website")).toBeNull();
  // Run Tests resolves and caches a plan/suite for the PBI on screen -
  // RunPanel writes that seed directly, not through anything App gates,
  // so this is the assertion that would have caught it.
  expect(cacheStoredKeys()).not.toContain(cacheKeys.suiteSeed("Northwind", 4821));
});

// The first-run tour opens itself 800 ms after sign-in. A tour opened by
// hand and skipped inside that window marked itself seen - and the timer,
// set before that, still fired and opened it again, sample queue and all.
// Whether a test walked the tour faster than 800 ms was down to machine
// load, which is how this surfaced: as a flake in the test above.
test("a tour skipped before the first-run timer fires stays closed", async () => {
  // Only the scheduling primitives, as in the update-check test below.
  vi.useFakeTimers({
    toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"],
  });
  const tick = async (ms: number) => {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });
  };
  try {
    localStorage.setItem(
      "tcm-v2-prefs",
      JSON.stringify({ org: "acme", project: "Payments", section: "manual", pbi: null, workMode: false }),
    );
    signedInMocks((cmd) => {
      if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
      if (cmd === "list_plans_with_suites") return [];
      if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    });
    renderApp();
    await tick(50);
    expect(screen.getByText("a@b.com")).toBeInTheDocument();

    await act(async () => {
      window.dispatchEvent(new Event(START_TOUR_EVENT));
    });
    expect(screen.getByRole("dialog", { name: "Interface tour" })).toBeInTheDocument();
    fireEvent.click(screen.getByText("Skip tour"));

    await tick(2_000);
    expect(screen.queryByRole("dialog", { name: "Interface tour" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Guest checkout/)).not.toBeInTheDocument();
  } finally {
    vi.useRealTimers();
  }
});

// The walk above starts from Manual Entry, which stop 2 navigates to
// anyway - so it never actually asked whether the section is put back.
// Settings is where most people press "Show UI tour", which makes it the
// section that most often has to come back.
test("the tour hands the app back to the section it was started from", async () => {
  signedInMocks((cmd) => {
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.click(screen.getByLabelText("Settings"));
  expect(screen.getByRole("heading", { name: "Settings" })).toBeInTheDocument();

  // Started the way a user starts it: Settings' own button.
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Show UI tour" }));
  });
  await screen.findByRole("dialog", { name: "Interface tour" });

  // Stop 2 lives on Manual Entry, and the app is on Settings - so the tour
  // asks for that click rather than making it. Nothing moves until it comes.
  next();
  await waitFor(() => expect(tourWaiting()).toBe(true));
  expect(screen.getByRole("heading", { name: "Settings" })).toBeInTheDocument();

  // Far enough in that the app has been walked somewhere else.
  await walkToStop(4);
  expect(await screen.findByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();

  fireEvent.click(screen.getByText("Skip tour"));
  expect(await screen.findByRole("heading", { name: "Settings" })).toBeInTheDocument();
});

// Search Suites can hand a set of cases to Update Test Cases; that handoff
// is App state, not a saved preference, and the tour clears it on its way
// through (every "cases" stop does). It is captured and put back with
// everything else - which nothing was asserting.
test("the tour gives the Search Suites handoff back", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Payments",
      section: "suites",
      pbi: null,
      workMode: false,
    }),
  );
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Payments" }];
    if (cmd === "list_plans_with_suites")
      return [
        {
          plan: { id: 9, name: "Auth - Test Plan", area_path: "Proj", root_suite_id: 90 },
          suites: [
            {
              id: 95,
              name: "Regression",
              suite_type: "staticTestSuite",
              requirement_id: null,
              parent_id: null,
            },
          ],
        },
      ];
    if (cmd === "list_test_points")
      return (args as { suiteId: number }).suiteId === 95
        ? [
            {
              point_id: 7,
              test_case_id: 201,
              test_case_name: "Valid login",
              config_name: "W10",
              tester: "",
              last_outcome: "",
              last_run_id: null,
              last_result_id: null, tags: "",
            },
          ]
        : [];
    if (cmd === "test_cases_by_ids") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await screen.findByText("Regression");

  fireEvent.click(screen.getAllByText("Edit cases")[0]);
  const handedOver = "Showing cases handed over from Search Suites.";
  expect(await screen.findByText(handedOver)).toBeInTheDocument();

  await startTour();
  // Stop 7 is Update Test Cases - the same screen, on the sample data, so
  // the handoff really has to have been cleared and then restored. Getting
  // there means clicking the tabs the tour asks for, one at a time.
  await walkToStop(7);
  expect(await screen.findByRole("heading", { name: "Update Test Cases" })).toBeInTheDocument();
  expect(screen.queryByText(handedOver)).not.toBeInTheDocument();

  fireEvent.click(screen.getByText("Skip tour"));
  expect(await screen.findByText(handedOver)).toBeInTheDocument();
});

// Use as current PBI resolves the suite's PBI through search_pbis and hands
// it to the app as the current PBI - the person stays on Search Suites, the
// context bar chip is what changes.
test("Search Suites: Use as current PBI updates the context bar without leaving the screen", async () => {
  localStorage.setItem(
    "tcm-v2-prefs",
    JSON.stringify({
      org: "acme",
      project: "Web",
      section: "suites",
      pbi: null,
      workMode: false,
    }),
  );
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return [{ id: "p1", name: "Web" }];
    if (cmd === "list_plans_with_suites")
      return [
        {
          plan: { id: 9, name: "Auth - Test Plan", area_path: "Proj", root_suite_id: 90 },
          suites: [
            {
              id: 91,
              name: "PBI 42 suite",
              suite_type: "requirementTestSuite",
              requirement_id: 42,
              parent_id: null,
            },
          ],
        },
      ];
    if (cmd === "search_pbis") return [{ id: 42, title: "Real PBI title", work_item_type: "Product Backlog Item" }];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await screen.findByText("PBI 42 suite");

  fireEvent.click(screen.getByRole("button", { name: "More actions for PBI 42 suite" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Use as current PBI" }));

  expect(await screen.findByText("Real PBI title")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Search Suites" })).toBeInTheDocument();
});

test("the app is locked while the tour runs", async () => {
  signedInMocks((cmd) => {
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await startTour();

  // Stops 1-5 all live on Manual Entry, where the app already is; stop 6
  // lives on Import Test Cases, so the tour stops and asks for that one click.
  await walkToStop(5);
  next();
  await waitFor(() => expect(tourWaiting()).toBe(true));

  // The screens are inert, so nothing under the overlay can be reached.
  // jsdom does not implement inert semantics (a click still "reaches" a
  // button inside one) - this only proves the attribute made it onto the
  // DOM; the disabled-row and Ctrl+2 assertions below are what actually
  // prove the shell is unusable.
  const main = document.querySelector("main")!;
  expect(main.closest("[inert]")).not.toBeNull();
  // The rail deliberately sits OUTSIDE that region - `inert` is inherited,
  // so a hole cannot be punched through it for the row being asked for.
  // It locks itself instead, which is what the next block checks.
  const nav = screen.getByRole("navigation");
  expect(nav.closest("[inert]")).toBeNull();

  // Exactly one row answers: the one the stop is waiting for. Every other
  // row - and the collapse toggle - is disabled, and a disabled button
  // does not run its handler however it is pressed.
  const row = (name: string) => within(nav).getByRole("button", { name });
  expect(row("Import Test Cases")).toBeEnabled();
  expect(row("Update Test Cases")).toBeDisabled();
  expect(row("Manual Entry")).toBeDisabled();
  expect(within(nav).getByRole("button", { name: "Close sidebar" })).toBeDisabled();
  expect(liveControl()).toBe(row("Import Test Cases"));

  fireEvent.click(row("Update Test Cases"));
  await act(async () => {});
  expect(screen.getByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
  // ...and the tour did not take that for the click it was waiting for.
  expect(tourWaiting()).toBe(true);
  expect(screen.getByText(`6 / ${TOUR_STEPS.length}`)).toBeInTheDocument();

  // And the tab shortcuts are off: Ctrl+2 would normally open Import Test Cases.
  // The click above is the only way past this stop - a shortcut must not
  // skip the sequence it enforces.
  await act(async () => {
    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
  });
  expect(screen.getByRole("heading", { name: "Manual Entry" })).toBeInTheDocument();
  expect(tourWaiting()).toBe(true);

  // The command palette is the third lock surface - Ctrl+K must not open
  // it either.
  await act(async () => {
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
  });
  expect(screen.queryByPlaceholderText(/Type a command/)).not.toBeInTheDocument();

  fireEvent.click(screen.getByText("Skip tour"));
  await act(async () => {
    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
  });
  expect(await screen.findByRole("heading", { name: "Import Test Cases" })).toBeInTheDocument();
});

// The other half of the lock: the one row it does leave live has to
// actually work, and the tour has to pick itself up when the app arrives.
test("clicking the tab the tour asks for moves the app and carries the tour on", async () => {
  signedInMocks((cmd) => {
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  await startTour();

  await walkToStop(5);
  next();
  await waitFor(() => expect(tourWaiting()).toBe(true));
  // While it waits, the card asks for the row by the name the rail shows.
  expect(screen.getByText("Go to Import Test Cases")).toBeInTheDocument();
  // ...and takes Next away, so the ask cannot be shrugged off.
  expect(screen.queryByRole("button", { name: "Next" })).not.toBeInTheDocument();

  fireEvent.click(within(screen.getByRole("navigation")).getByRole("button", { name: "Import Test Cases" }));

  expect(await screen.findByRole("heading", { name: "Import Test Cases" })).toBeInTheDocument();
  await waitFor(() => expect(tourWaiting()).toBe(false));
  expect(screen.getByText("Bring cases in from a file")).toBeInTheDocument();
  // Arrived, so Next is back.
  expect(screen.getByRole("button", { name: "Next" })).toBeInTheDocument();

  fireEvent.click(screen.getByText("Skip tour"));
});

// The overlay only renders `tourOpen && signedIn` - a session that ends
// mid-tour (an expired token noticed on reconnect, a manual sign-out)
// makes it vanish on its own, taking the Skip button with it while the
// shell stayed locked. Nothing short of a restart used to clear that.
test("signing out mid-tour ends the tour and unlocks the app", async () => {
  let signedIn = true;
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: signedIn, account: signedIn ? "a@b.com" : null };
    if (cmd === "check_update") return null;
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "list_plans_with_suites") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  const { qc } = renderApp();
  await screen.findByText("a@b.com");
  await startTour();

  signedIn = false;
  await act(async () => {
    await qc.invalidateQueries({ queryKey: ["auth"] });
  });

  // The overlay is gone, and so is everything it was holding: no dialog,
  // no inert shell, and the sign-in screen is reachable rather than stuck
  // behind a lock nothing can lift. The cache updates a beat before the
  // component re-renders off it, so this waits for that rather than
  // asserting on the instant right after the invalidate settles.
  const signInButton = await screen.findByRole("button", { name: /sign in with microsoft/i });
  expect(signInButton).toBeInTheDocument();
  expect(screen.queryByRole("dialog", { name: "Interface tour" })).not.toBeInTheDocument();
  expect(document.querySelector("[inert]")).toBeNull();
});

// Task 3 (help site): a dev-only capture mode for the screenshot script.
// `isCaptureMode()` reads `import.meta.env.DEV` directly (true by default
// under vitest) so this needs no env
// stubbing - only the "tcm-v2-dev-capture" flag. Sidebar's own gate (Auto
// Run) is covered in Sidebar.test.tsx; this covers the gates that live in
// App itself. The flag is never set in any other test in this file, so
// their continuing to pass is the "off: dev behaviour is unchanged" half of
// the brief - this test is the "on: everything is suppressed" half.
test("capture mode suppresses the tour, the what's new modal, the update banner and the session-expired prompt", async () => {
  localStorage.setItem("tcm-v2-dev-capture", "on");
  // A pending changelog entry (an older "seen" version than CHANGELOG[0])
  // and an available update, so both would show if capture mode did not
  // suppress them.
  localStorage.setItem("tcm-v2-changelog-seen", "1.25.28");
  mockIPC((cmd) => {
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return { available: "9.9.9", blocked: null, failed_attempt: null };
    if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plugin:app|version") return "1.25.29";
  });
  renderApp();
  await screen.findByText("a@b.com");
  // The update banner and the what's new check both settle on mount; the
  // tour's own timer needs a real wait (see the 800ms comment on its effect).
  await act(() => new Promise((r) => setTimeout(r, 900)));

  expect(screen.queryByRole("dialog", { name: "Interface tour" })).not.toBeInTheDocument();
  expect(screen.queryByText(`Version ${CHANGELOG[0].version}`)).not.toBeInTheDocument();
  expect(screen.queryByText(/is available/)).not.toBeInTheDocument();

  act(() => flagSessionExpired());
  expect(screen.queryByRole("heading", { name: /session expired/i })).not.toBeInTheDocument();
});

// The entries load on demand (only a launch after an update needs them), so
// this is the whole path: the version check, the import, the modal, and
// remembering the version once it is dismissed.
test("after an update, What's new lists what changed and is remembered once dismissed", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const [current, previous] = CHANGELOG;
  localStorage.setItem("tcm-v2-changelog-seen", previous.version);
  signedInMocks((cmd) => {
    if (cmd === "plugin:app|version") return current.version;
  });
  renderApp();
  const heading = await screen.findByRole("heading", { name: "What's new" });
  const dialog = heading.closest<HTMLElement>('[role="dialog"]')!;
  const titles = within(dialog)
    .getAllByRole("heading", { level: 3 })
    .map((h) => h.textContent ?? "");
  expect(titles).toHaveLength(1);
  // One entry: the one installed, not the one already seen.
  expect(titles[0].startsWith(`Version ${current.version}`)).toBe(true);
  fireEvent.click(within(dialog).getByRole("button", { name: "Got it" }));
  await waitFor(() => expect(localStorage.getItem("tcm-v2-changelog-seen")).toBe(current.version));
  await waitFor(() => expect(screen.queryByRole("heading", { name: "What's new" })).not.toBeInTheDocument());
});

// The DEV BUILD panel is additionally gated on `import.meta.env.MODE !==
// "test"` (DEV_TOOLS), which is fixed at module load - vitest's own mode is
// "test", so this file's other renders never reach it regardless of capture
// mode. Forcing a fresh module graph with MODE stubbed to something else
// reproduces a real `tauri dev` build closely enough to pin the gate.
test("capture mode hides the DEV BUILD panel in a forced dev build; off, it shows", async () => {
  const devMocks = () =>
    mockIPC((cmd) => {
      if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
      if (cmd === "check_update") return null;
      if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
      if (cmd === "list_test_case_fields") return [];
      if (cmd === "plugin:event|listen") return 1;
    });

  vi.stubEnv("DEV", true);
  vi.stubEnv("MODE", "development");
  vi.resetModules();
  const dev = await import("../src/App");
  localStorage.setItem("tcm-v2-dev-capture", "on");
  devMocks();
  const qc1 = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const mounted1 = render(
    <QueryClientProvider client={qc1}>
      <dev.default />
    </QueryClientProvider>,
  );
  await mounted1.findByText("a@b.com");
  expect(mounted1.queryByText("DEV BUILD")).not.toBeInTheDocument();
  mounted1.unmount();
  clearMocks();

  // Same forced dev build, capture mode off: dev behaviour is unchanged.
  localStorage.removeItem("tcm-v2-dev-capture");
  devMocks();
  const qc2 = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const mounted2 = render(
    <QueryClientProvider client={qc2}>
      <dev.default />
    </QueryClientProvider>,
  );
  expect(await mounted2.findByText("DEV BUILD")).toBeInTheDocument();
  mounted2.unmount();

  vi.unstubAllEnvs();
  vi.resetModules();
});

// The Modules page lives inside Settings. Its board scrolls inside its own
// frame, so while it is open the shell must not scroll as well (two
// scrollbars); every other Settings page keeps the shell's own scroll.
test("the Modules page gets the full height with no shell scrollbar, and Back gives the scroll back", async () => {
  localStorage.setItem("tcm-v2-tour-done", "yes");
  signedInMocks();
  renderApp();
  await screen.findByText("a@b.com");
  fireEvent.click(screen.getByLabelText("Settings"));
  await screen.findByText("Appearance");
  const main = screen.getByRole("main");
  expect(main).toHaveClass("overflow-y-auto");
  expect(main).not.toHaveClass("overflow-hidden");

  fireEvent.click(screen.getByRole("button", { name: "Modules" }));
  await screen.findAllByRole("switch");
  expect(main).toHaveClass("overflow-hidden");
  expect(main).toHaveClass("flex-col");
  expect(main).not.toHaveClass("overflow-y-auto");

  fireEvent.click(screen.getByRole("button", { name: /Back to Settings/ }));
  await screen.findByText("Appearance");
  expect(main).toHaveClass("overflow-y-auto");
  expect(main).not.toHaveClass("overflow-hidden");
});

// ---- Opening a notification from another project, projects together ----
//
// The bell names the project of what it opens. While the projects show
// together there is no project to switch and the home project (where Auto Test
// keeps its files) is left alone: the notification's target carries its
// project, and the board and the Pull Requests panel, which both read every
// project, open the item or pull request in it. The Pull Requests screen
// itself stands for the home project, by any route.

const PROJECTS = [
  { id: "p1", name: "Web" },
  { id: "p2", name: "Payroll" },
  { id: "p3", name: "Mobile" },
];

const ITEM_TITLE = "Item 55 was assigned to you";
const PR_TITLE = "Pull request 7 needs your review";

/** A bell item for `project`: a work item, or a pull request. */
function seedNotification(project = "Payroll", kind: "work-item" | "pr" = "pr") {
  claimCacheFor("a@b.com");
  localStorage.setItem(
    "tcm-v2-notifications:acme",
    JSON.stringify([
      {
        id: `${kind}:${project}:55`,
        kind: kind === "pr" ? "pr-review" : "assigned",
        title: kind === "pr" ? PR_TITLE : ITEM_TITLE,
        body: "Fix the payslip",
        at: new Date().toISOString(),
        read: false,
        href: "https://x/55",
        target: kind === "pr" ? { kind: "pr", repo: "api", id: 7, project } : { kind: "work-item", id: 55, project },
      },
    ]),
  );
  resetNotifications(); // the store caches per org in memory
}

/** One pull request overview asked for. */
type PrAsk = { organization: string; project: string };

const emptyAllBoard = { items: [], states_by_type: {}, states_by_project: {}, parent_projects: {}, total: 0, total_capped: false };

function prMocks(asked: PrAsk[], extra: (cmd: string, args: unknown) => unknown = () => undefined) {
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "fetch_board_all") return emptyAllBoard;
    if (cmd === "pr_overview") {
      asked.push(args as PrAsk);
      return { awaiting: [], mine: [] };
    }
    if (cmd === "list_repos") return [];
    return togetherPrAnswers(asked, cmd, args) ?? extra(cmd, args);
  });
}

async function openNotification(title: string, heading: string) {
  fireEvent.click(await screen.findByRole("button", { name: /Notifications/ }));
  fireEvent.click(screen.getByRole("button", { name: title }));
  expect(await screen.findByRole("heading", { name: heading })).toBeInTheDocument();
}

const lastAsk = (asked: PrAsk[]) => asked[asked.length - 1];

/** Mounts with the home project Web, a pull request bell item for `project`, and opens it.
 * The notification's project is not the screen's: together, the screen stands
 * for the home project (the pull request is read in its own project, see
 * "in combined mode a pull request notification opens in its own project
 * without switching"). */
async function mountAndOpenPrFrom(project: string, extra?: (cmd: string, args: unknown) => unknown) {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedNotification(project, "pr");
  const asked: PrAsk[] = [];
  prMocks(asked, extra);
  renderApp();
  await screen.findByText("a@b.com");
  await openNotification(PR_TITLE, "Pull Requests");
  await waitFor(() => expect(lastAsk(asked)?.project).toBe("Web"));
  return asked;
}

/** A work item notification: the board reads every project (it is handed no
 * project), and the item opens in the notification's own. */
async function mountAndOpenItemFrom(project: string) {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedNotification(project, "work-item");
  const boards: Array<Record<string, unknown>> = [];
  const details: Array<Record<string, unknown>> = [];
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "fetch_board_all") {
      boards.push(args as Record<string, unknown>);
      return emptyAllBoard;
    }
    if (cmd === "work_item_detail") {
      const a = args as Record<string, unknown>;
      details.push(a);
      return {
        id: a.id, title: "Fix the payslip", work_item_type: "Task", state: "To Do", assigned_to: "Avin",
        assigned_to_unique: "a@x.com", activity: "", tags: "", area_path: "P", iteration_path: "P\\S1",
        remaining_work: null, completed_work: null, original_estimate: null, start_date: "", target_date: "",
        description_text: "", description_html: "", description_field: "System.Description",
        extra_pages: [], extra_pages_error: null, inline_images: [],
      };
    }
    if (cmd === "list_team_members" || cmd === "activity_values" || cmd === "work_item_comments") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
    if (cmd === "list_repos") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await openNotification(ITEM_TITLE, "Board");
  await waitFor(() => expect(details.length).toBeGreaterThan(0));
  return { boards, details };
}

test("in combined mode a work item notification opens on the board of every project, in its own project", async () => {
  const { boards, details } = await mountAndOpenItemFrom("Payroll");

  // No Project selector appears; the board asked the whole organization, and
  // the item opened where it lives.
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();
  expect(boards[boards.length - 1]).toEqual({ organization: "acme", area: null, pbiId: null, currentSprint: false, assignees: [] });
  expect(details[0]).toMatchObject({ organization: "acme", project: "Payroll", id: 55 });
  // The home project is untouched.
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(storedPrefs().project).toBe("Web");
});

test("a work item notification from the project on screen opens in that project", async () => {
  const { details } = await mountAndOpenItemFrom("Web");
  expect(details[0]).toMatchObject({ project: "Web", id: 55 });
  expect(storedPrefs().project).toBe("Web");
});

/** An "upload interrupted" bell item that opens PBI 77 of `project`. */
function seedPbiNotification(project: string) {
  claimCacheFor("a@b.com");
  localStorage.setItem(
    "tcm-v2-notifications:acme",
    JSON.stringify([
      {
        id: "upload-interrupted:77:t",
        kind: "upload-interrupted",
        title: "An upload to PBI 77 was interrupted",
        body: "Open the PBI and press Check with Azure DevOps before uploading again.",
        at: new Date().toISOString(),
        read: false,
        href: "",
        target: { kind: "pbi", id: 77, project },
      },
    ]),
  );
  resetNotifications();
}

test("in combined mode a PBI notice opens the PBI under the project the search names", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedPbiNotification("Web");
  const asked: unknown[] = [];
  signedInMocks((cmd, args) => {
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "search_pbis_all") {
      asked.push(args);
      return [{ id: 77, title: "Real payroll PBI", work_item_type: "Product Backlog Item", project: "Payroll" }];
    }
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  fireEvent.click(await screen.findByRole("button", { name: /Notifications/ }));
  fireEvent.click(screen.getByRole("button", { name: "An upload to PBI 77 was interrupted" }));

  expect(await screen.findByText("Real payroll PBI")).toBeInTheDocument();
  expect(asked[0]).toEqual({ organization: "acme", query: "77" });
  // The home project is not the PBI's to overwrite.
  expect(storedPrefs().project).toBe("Web");
  expect(storedPrefs().pbi).toMatchObject({ id: 77, project: "Payroll" });
});

test("a PBI notice opens Auto Test on that PBI in Basic mode", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedPbiNotification("Web");
  signedInMocks((cmd) => {
    if (cmd === "get_app_settings") return { app_simple_mode: true };
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "search_pbis_all") {
      return [{ id: 77, title: "Real PBI", work_item_type: "Product Backlog Item", project: "Web" }];
    }
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  fireEvent.click(await screen.findByRole("button", { name: /Notifications/ }));
  fireEvent.click(screen.getByRole("button", { name: "An upload to PBI 77 was interrupted" }));
  expect(await screen.findByRole("heading", { name: "Auto Test" })).toBeInTheDocument();
  expect(await screen.findByText("Real PBI")).toBeInTheDocument();
});

test("in combined mode a PBI notice whose PBI cannot be found switches nothing", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedPbiNotification("Web");
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "search_pbis_all") return [];
    if (cmd === "pr_overview") return { awaiting: [], mine: [] };
  });
  renderApp();
  await screen.findByText("a@b.com");
  fireEvent.click(await screen.findByRole("button", { name: /Notifications/ }));
  fireEvent.click(screen.getByRole("button", { name: "An upload to PBI 77 was interrupted" }));
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50));
  });

  expect(screen.queryByText("PBI 77")).not.toBeInTheDocument();
  expect(storedPrefs().pbi).toBeNull();
  expect(storedPrefs().project).toBe("Web");
});

/** Leaves the Work Manager one way and comes back another; the Pull Requests
 * screen is up again and has never read a pull request in Payroll. */
async function backIntoPullRequests(asked: PrAsk[], leave: () => void, enter: () => Promise<void> | void) {
  leave();
  await waitFor(() => expect(screen.queryByRole("heading", { name: "Pull Requests" })).not.toBeInTheDocument());
  await enter();
  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(asked.length).toBeGreaterThan(0);
  expect(asked.every((a) => a.project === "Web")).toBe(true);
}

test("Pull Requests stands for the home project by any route back into the Work Manager", async () => {
  const asked = await mountAndOpenPrFrom("Payroll");
  const toCaseTabs = () => fireEvent.keyDown(window, { key: "1", ctrlKey: true });

  // Ctrl+Shift+M.
  await backIntoPullRequests(asked, toCaseTabs, () => {
    fireEvent.keyDown(window, { key: "m", ctrlKey: true, shiftKey: true });
  });
  // The palette's toggle.
  await backIntoPullRequests(asked, toCaseTabs, async () => {
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.click(await screen.findByText("Toggle Work Manager"));
  });
  // The pill, there and back.
  await backIntoPullRequests(
    asked,
    () => fireEvent.click(screen.getByRole("button", { name: /Test Case Manager/ })),
    () => {
      fireEvent.click(screen.getByRole("button", { name: /Work Manager/ }));
    },
  );
  // A visit to Settings: the gear again goes back to the Work Manager it came from.
  await backIntoPullRequests(
    asked,
    () => fireEvent.click(screen.getByLabelText("Settings")),
    () => {
      fireEvent.click(screen.getByLabelText("Close settings"));
    },
  );
  // Nothing was switched on the way: the home project is the one saved.
  expect(storedPrefs().project).toBe("Web");
});

test("Pull Requests follows the home project when it moves, and keeps to it whatever PBI is picked", async () => {
  const asked = await mountAndOpenPrFrom("Payroll", (cmd) => {
    if (cmd === "search_pbis_all")
      return [{ id: 9, title: "Login flow", work_item_type: "Product Backlog Item", project: "Payroll" }];
  });

  // Moving the home project moves it, and the switch flipped off and on again
  // in Settings leaves it where it is.
  fireEvent.click(screen.getByLabelText("Settings"));
  fireEvent.click(await screen.findByRole("combobox", { name: "Home project" }));
  fireEvent.click(screen.getByRole("option", { name: "Mobile" }));
  await vi.waitFor(() => expect(storedPrefs().project).toBe("Mobile"));
  fireEvent.click(screen.getByRole("switch", { name: "Treat all projects as one" }));
  await waitFor(() => expect(localStorage.getItem("tcm-v2-all-projects")).toBe("0"));
  fireEvent.click(screen.getByRole("switch", { name: "Treat all projects as one" }));
  await waitFor(() => expect(localStorage.getItem("tcm-v2-all-projects")).toBe("1"));
  fireEvent.click(screen.getByLabelText("Close settings"));

  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();
  await waitFor(() => expect(lastAsk(asked)?.project).toBe("Mobile"));
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();

  // The PBI's project is the effective one from here on, but the pull request
  // screen lists every project and stands for the home project, never for the PBI's.
  asked.length = 0;
  await pickPbiFromBar("login", /Login flow/);
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  expect(asked.every((a) => a.project === "Mobile")).toBe(true);
  expect(storedPrefs().project).toBe("Mobile");
});

test("turning the switch off puts Pull Requests on the picked project", async () => {
  const asked = await mountAndOpenPrFrom("Payroll");

  // Settings and back is the way into the screen that keeps what it had.
  fireEvent.click(screen.getByLabelText("Settings"));
  fireEvent.click(await screen.findByRole("switch", { name: "Treat all projects as one" }));
  await waitFor(() => expect(localStorage.getItem("tcm-v2-all-projects")).toBe("0"));
  fireEvent.click(screen.getByLabelText("Close settings"));

  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();
  await waitFor(() => expect(lastAsk(asked)?.project).toBe("Web"));
  expect(screen.getByRole("combobox", { name: "Project" })).toHaveTextContent("Web");
});

test("changing the organization brings the new organization's home project to Pull Requests", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedNotification("Payroll", "pr");
  const asked: PrAsk[] = [];
  // Two organizations (signedInMocks answers with one), so the picker shows;
  // the second has a single project, which is chosen for you.
  mockIPC((cmd, args) => {
    if (cmd === "modules_get") return EVERY_MODULE;
    if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
    if (cmd === "check_update") return null;
    if (cmd === "list_test_case_fields") return [];
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "list_orgs")
      return [
        { name: "acme", url: "" },
        { name: "other", url: "" },
      ];
    if (cmd === "list_projects")
      return (args as { organization: string }).organization === "other" ? [{ id: "s1", name: "Solo" }] : PROJECTS;
    if (cmd === "fetch_board_all") return emptyAllBoard;
    if (cmd === "pr_overview") {
      asked.push(args as PrAsk);
      return { awaiting: [], mine: [] };
    }
    if (cmd === "list_repos") return [];
    return togetherPrAnswers(asked, cmd, args);
  });
  renderApp();
  await screen.findByText("a@b.com");
  await openNotification(PR_TITLE, "Pull Requests");
  await waitFor(() => expect(lastAsk(asked)?.project).toBe("Web"));

  fireEvent.click(await screen.findByRole("combobox", { name: "Organization" }));
  fireEvent.click(await screen.findByRole("option", { name: "other" }));

  await waitFor(() =>
    expect(lastAsk(asked)).toEqual(expect.objectContaining({ organization: "other", project: "Solo" })),
  );
});

test("in combined mode a pull request notification opens in its own project without switching", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  seedNotification("Payroll", "pr");
  const scroll = vi.spyOn(Element.prototype, "scrollIntoView").mockImplementation(() => {});
  const reads: Array<{ cmd: string; project: unknown; prId: unknown }> = [];
  signedInMocks((cmd, args) => {
    const a = (args ?? {}) as { project?: unknown; prId?: unknown };
    if (cmd === "pr_threads" || cmd === "pr_work_items" || cmd === "pr_pipeline")
      reads.push({ cmd, project: a.project, prId: a.prId });
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "fetch_board_all") return emptyAllBoard;
    if (cmd === "pr_overview_all")
      return {
        awaiting: [],
        mine: [{ ...PROJECTLESS_PR, id: 7, title: "Fix the payslip", repo: "api", project: "Payroll" }],
        coverage: { shown: 0, total: 0 },
      };
    if (cmd === "list_repos_all") return [];
    if (cmd === "pr_threads" || cmd === "pr_work_items" || cmd === "pr_pipeline") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await openNotification(PR_TITLE, "Pull Requests");

  // The row is claimed and expanded, and everything it reads is in Payroll,
  // not the home project Web.
  await waitFor(() => expect(reads.some((r) => r.cmd === "pr_work_items")).toBe(true));
  expect(reads.some((r) => r.cmd === "pr_threads" && r.prId === 7)).toBe(true);
  expect(reads.filter((r) => r.prId === 7).every((r) => r.project === "Payroll")).toBe(true);
  // Nothing was switched: there is no Project selector, and the home project
  // is the one that was saved.
  expect(screen.queryByRole("combobox", { name: "Project" })).not.toBeInTheDocument();
  expect(storedPrefs().project).toBe("Web");
  scroll.mockRestore();
});

/// What the assigned-work watch is asked, and what its event leaves in the bell.
function assignedWatchMocks(watched: Array<{ cmd: string; args: unknown }>) {
  // `shouldMockEvents` lets the test's `emit` reach the app's `listen`.
  mockIPC(
    (cmd, args) => {
      if (cmd === "watch_assigned_work" || cmd === "watch_assigned_work_all") watched.push({ cmd, args });
      if (cmd === "modules_get") return EVERY_MODULE;
      if (cmd === "resume_session") return { signed_in: true, account: "a@b.com" };
      if (cmd === "check_update") return null;
      if (cmd === "list_orgs") return [{ name: "acme", url: "" }];
      if (cmd === "list_projects") return PROJECTS;
      if (cmd === "list_test_case_fields") return [];
      if (cmd === "pr_overview_all") return { awaiting: [], mine: [], coverage: { shown: 0, total: 0 } };
      if (cmd === "list_repos_all") return [];
      return undefined;
    },
    { shouldMockEvents: true },
  );
}

const bellItems = () =>
  JSON.parse(localStorage.getItem("tcm-v2-notifications:acme") ?? "[]") as Array<{
    id: string;
    href: string;
    target?: unknown;
  }>;

test("combined mode watches assigned work in every project", async () => {
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  claimCacheFor("a@b.com");
  const watched: Array<{ cmd: string; args: unknown }> = [];
  assignedWatchMocks(watched);
  renderApp();
  await screen.findByText("a@b.com");

  // One organization-wide watch seeded from the home project, and nothing
  // watches one project.
  await waitFor(() => expect(watched.length).toBeGreaterThan(0));
  expect(watched.every((w) => w.cmd === "watch_assigned_work_all")).toBe(true);
  expect(watched[watched.length - 1].args).toEqual({ organization: "acme", homeProject: "Web" });

  // An item assigned in another project reaches the bell opening in that project.
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("work-assigned", {
      items: [{ id: 601, title: "Fix the payslip", work_item_type: "Bug", state: "New", project: "Payroll" }],
    });
  });
  await vi.waitFor(() => expect(bellItems().map((n) => n.id)).toEqual(["assigned:601"]));
  expect(bellItems()[0]).toMatchObject({
    href: "https://dev.azure.com/acme/Payroll/_workitems/edit/601",
    target: { kind: "work-item", id: 601, project: "Payroll" },
  });
});

test("the toast and the Board badge show only the assignments the bell had not already raised", async () => {
  // Flipping the all-projects switch makes the watch report items the other
  // scope already announced: the bell skips them, so the toast and the badge
  // must too.
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  claimCacheFor("a@b.com");
  clearWorkAlerts();
  const info = vi.spyOn(toast, "info");
  try {
    assignedWatchMocks([]);
    renderApp();
    await screen.findByText("a@b.com");
    const { emit } = await import("@tauri-apps/api/event");
    const first = { id: 801, title: "Check the leave balance", work_item_type: "Bug", state: "New", project: "Payroll" };
    const second = { id: 802, title: "Update the rota", work_item_type: "Task", state: "New", project: "Web" };
    // Another test's announcement can still land late (an OS notification that
    // was refused falls back to a toast), so only this test's items are read.
    const toasts = () => info.mock.calls.map((c) => String(c[0])).filter((t) => /#80\d|^2 work items/.test(t));

    await act(async () => {
      await emit("work-assigned", { items: [first] });
    });
    await vi.waitFor(() => expect(toasts()).toEqual(["Bug #801 assigned to you"]));
    expect(workAlertsSnapshot()).toBe(1);

    // One known item and one new one: only the new one is announced.
    await act(async () => {
      await emit("work-assigned", { items: [first, second] });
    });
    await vi.waitFor(() => expect(toasts()).toEqual(["Bug #801 assigned to you", "Task #802 assigned to you"]));
    expect(workAlertsSnapshot()).toBe(2);

    // Nothing but known items: no toast, no badge.
    await act(async () => {
      await emit("work-assigned", { items: [second, first] });
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(toasts()).toHaveLength(2);
    expect(workAlertsSnapshot()).toBe(2);
    expect(bellItems().map((n) => n.id).sort()).toEqual(["assigned:801", "assigned:802"]);
  } finally {
    info.mockRestore();
    clearWorkAlerts();
  }
});

test("switched off, assigned work is watched in the picked project only", async () => {
  localStorage.setItem("tcm-v2-all-projects", "0");
  savedPrefs();
  localStorage.setItem("tcm-v2-tour-done", "yes");
  claimCacheFor("a@b.com");
  const watched: Array<{ cmd: string; args: unknown }> = [];
  assignedWatchMocks(watched);
  renderApp();
  await screen.findByText("a@b.com");

  await waitFor(() => expect(watched.length).toBeGreaterThan(0));
  expect(watched.every((w) => w.cmd === "watch_assigned_work")).toBe(true);
  expect(watched[watched.length - 1].args).toEqual({ organization: "acme", project: "Web" });

  // The item names its project; the picked one is only the fallback.
  const { emit } = await import("@tauri-apps/api/event");
  await act(async () => {
    await emit("work-assigned", {
      items: [{ id: 602, title: "Tidy the docs", work_item_type: "Task", state: "New", project: "Web" }],
    });
  });
  await vi.waitFor(() => expect(bellItems().map((n) => n.id)).toEqual(["assigned:602"]));
  expect(bellItems()[0].target).toEqual({ kind: "work-item", id: 602, project: "Web" });
});

test("combined, the first Pull Requests visit seeds the tracked repositories from the home project", async () => {
  // A PBI of another project is open, so the effective project is Payroll: the
  // seed still comes from the home project Web.
  savedPrefs({ pbi: PAYROLL_PBI });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  localStorage.setItem("tcm-v2-pr-repos:acme/Web", JSON.stringify(["repo-web"]));
  localStorage.setItem("tcm-v2-pr-repos:acme/Payroll", JSON.stringify(["repo-pay"]));
  signedInMocks((cmd) => {
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "fetch_board_all") return emptyAllBoard;
    if (cmd === "pr_overview_all") return { awaiting: [], mine: [], coverage: { shown: 0, total: 0 } };
    if (cmd === "list_repos_all") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");

  fireEvent.click(screen.getByRole("button", { name: /Work Manager/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Pull Requests" }));
  expect(await screen.findByRole("heading", { name: "Pull Requests" })).toBeInTheDocument();

  await vi.waitFor(() => expect(localStorage.getItem("tcm-v2-pr-repos:acme/*")).toBe(JSON.stringify(["repo-web"])));
  // Copied, not moved.
  expect(localStorage.getItem("tcm-v2-pr-repos:acme/Web")).toBe(JSON.stringify(["repo-web"]));
  expect(localStorage.getItem("tcm-v2-pr-repos:acme/Payroll")).toBe(JSON.stringify(["repo-pay"]));
});

// Auto Test and API Templates keep their files per project, belonging to the
// application under test rather than to a PBI: together they stay with the
// home project even when the PBI is in another one.
test("Auto Test and API Templates use the home project while the PBI is in another", async () => {
  savedPrefs({ section: "autorun", pbi: PAYROLL_PBI });
  localStorage.setItem("tcm-v2-tour-done", "yes");
  const asked: Array<{ cmd: string; project: unknown }> = [];
  signedInMocks((cmd, args) => {
    const project = (args as { project?: unknown } | undefined)?.project;
    if (cmd === "auto_run_load_recipe" || cmd === "api_templates_overview") asked.push({ cmd, project });
    if (cmd === "list_projects")
      return [
        { id: "p1", name: "Web" },
        { id: "p2", name: "Payroll" },
      ];
    if (cmd === "api_templates_overview") return { origin: null, templates: [] };
    if (cmd === "auto_run_list_runs" || cmd === "auto_run_list_accounts") return [];
  });
  renderApp();
  await screen.findByText("a@b.com");
  await waitFor(() => expect(asked.some((a) => a.cmd === "auto_run_load_recipe")).toBe(true));
  expect(asked.filter((a) => a.cmd === "auto_run_load_recipe").every((a) => a.project === "Web")).toBe(true);

  fireEvent.click(screen.getByRole("button", { name: "API Templates" }));
  await waitFor(() => expect(asked.some((a) => a.cmd === "api_templates_overview")).toBe(true));
  expect(asked.filter((a) => a.cmd === "api_templates_overview").every((a) => a.project === "Web")).toBe(true);
});
