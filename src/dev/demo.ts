/**
 * DEMO DATA MODE - dev builds only (loaded via a DEV-gated dynamic import
 * in main.tsx, so `tauri build` ships none of it). When enabled, every
 * Azure DevOps command is patched at the bindings layer to serve a fake
 * in-memory org: reads return dummy data, and creates/updates/imports land
 * in the in-memory store - nothing ever reaches a real organization. The
 * store keeps state for the session (submit -> the new cases show up in
 * Edit/View/Run), and resets on reload.
 */
import demoVideoUrl from "./demo-case-video.webm?url";
import {
  commands,
  events,
  type Account,
  type AgentView,
  type AccountInput,
  type AuthStatus,
  type AutorunMode,
  type CleanupLine_Serialize,
  type BoardData,
  type CaseHistory,
  type DbDatabase,
  type WriteCheck,
  type DetectedTool,
  type EnsuredSuite,
  type EnvInput,
  type EnvListView,
  type Flow_Serialize,
  type LocalRun_Serialize,
  type NavView,
  type NewWorkItem,
  type PbiHit,
  type ProposedAccount,
  type Quirk_Serialize,
  type RunOutcome,
  type Here,
  type SavedFixture,
  type SavedTemplate_Serialize,
  type SetupView,
  type SubmitItemResult,
  type TestCase,
  type TestCaseFull,
  type TestFile,
  type TestPoint,
  type WorkComment,
  type WorkItemDetail,
} from "../bindings";
import { describeAction, sentenceText } from "../screens/AutoRun/describeAction";
import { isCaptureMode } from "./capture";
import { playwrightPatches } from "./demoPlaywright";
import { skillFinderPatches } from "./demoSkillFinder";
import { ALL_MODULES, UNLOCK_ONLY_MODULES } from "../lib/modules";

const DEMO_KEY = "tcm-v2-dev-demo";
const PREFS_KEY = "tcm-v2-prefs";
/** The sample app's modules: all on, but the one only an unlocked machine is offered. */
const DEMO_MODULES = ALL_MODULES.filter((m) => !UNLOCK_ONLY_MODULES.includes(m));
const PREFS_BACKUP_KEY = "tcm-v2-dev-demo-prefs-backup";

export function isDemoMode(): boolean {
  try {
    return localStorage.getItem(DEMO_KEY) === "on";
  } catch {
    return false;
  }
}

/** Flip the flag and reload - patches only apply at boot. Entering demo
 * swaps the persisted context to the fake org with the demo PBI already
 * selected (the real prefs are backed up); leaving restores them, so the
 * user lands exactly where they were. */
export function toggleDemoMode() {
  try {
    const entering = !isDemoMode();
    if (entering) {
      localStorage.setItem(PREFS_BACKUP_KEY, localStorage.getItem(PREFS_KEY) ?? "");
      localStorage.setItem(
        PREFS_KEY,
        JSON.stringify({
          org: "DemoOrg",
          project: "Demo Project",
          section: "manual",
          pbi: PBIS[0],
          workMode: false,
        }),
      );
      // Recents for the demo project so the pick-a-PBI empty states and
      // the picker have something to offer.
      localStorage.setItem("tcm-v2-recent-pbis:DemoOrg/Demo Project", JSON.stringify(PBIS));
    } else {
      const backup = localStorage.getItem(PREFS_BACKUP_KEY);
      if (backup) localStorage.setItem(PREFS_KEY, backup);
      else localStorage.removeItem(PREFS_KEY);
      localStorage.removeItem(PREFS_BACKUP_KEY);
      // Drop demo-scoped caches so nothing fake lingers in real use.
      for (const k of Object.keys(localStorage)) {
        if (k.includes(":DemoOrg")) localStorage.removeItem(k);
      }
    }
    localStorage.setItem(DEMO_KEY, entering ? "on" : "off");
  } catch {
    // storage unavailable
  }
  window.location.reload();
}

const ok = <T,>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = <E,>(error: E) => Promise.resolve({ status: "error" as const, error });
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** Timestamp N seconds ago - keeps the "in progress" demo run looking
 * genuinely live (elapsed times grow) instead of frozen in the past. */
const nowMinus = (seconds: number) => new Date(Date.now() - seconds * 1000).toISOString();

/** One mention on the demo bug, two hours old, so the bell has one to show. */
const demoMentions = () => [
  {
    source: "work-item", item_id: 2003, item_type: "Bug",
    item_title: "Demo Bug - session timeout not enforced", comment_id: 2,
    author: "Sam Doyle", excerpt: "@Demo User can you confirm the timeout on the demo build?",
    created_date: nowMinus(2 * 3600), project: "Demo Project",
  },
];

// ---------------------------------------------------------------- dataset

const PBIS: PbiHit[] = [
  { id: 1001, title: "Demo - Login & session flow", work_item_type: "Product Backlog Item", project: "Demo Project" },
  { id: 1002, title: "Demo - Checkout redesign", work_item_type: "Product Backlog Item", project: "Demo Project" },
];

const full = (
  id: number,
  title: string,
  tags: string,
  steps: [string, string][],
  preconditions = "",
): TestCaseFull => ({
  id,
  title,
  tags,
  // What ADO would hold; the editor compares against it to decide whether
  // a save needs to write Steps at all.
  steps_xml: "",
  attachments_read: true,
  priority: 2,
  automation_status: "Not Automated",
  steps: steps.map(([action, expected]) => ({ action, expected })),
  step_ids: steps.map((_, i) => String(i + 2)),
  module_value: "",
  preconditions,
});

const casesByPbi = new Map<number, TestCaseFull[]>([
  [
    1001,
    [
      full(5001, "Login - valid credentials", "smoke; demo", [
        ["Open the login page", "The form is shown"],
        ["Enter valid credentials and submit", "The dashboard opens"],
      ], "A demo user exists"),
      full(5002, "Login - wrong password shows an error", "regression; demo", [
        ["Open the login page", "The form is shown"],
        ["Enter a wrong password", "An inline error appears"],
        ["Submit again with the right password", "The dashboard opens"],
      ]),
      full(5003, "Login - locked account is refused", "regression", [
        ["Lock the demo account", "Account flagged"],
        ["Attempt to sign in", "A lockout message appears"],
      ]),
      full(5004, "Session - expires after timeout", "demo", [
        ["Sign in and idle past the timeout", "The session expires"],
        ["Interact with the page", "The user lands back on login"],
      ]),
      full(5005, "Profile - update display name", "smoke", [
        ["Open profile settings", "The current name is shown"],
        ["Change the name and save", "A confirmation toast appears"],
      ]),
    ],
  ],
  [1002, [full(5101, "Checkout - guest can pay", "demo", [["Add an item and check out as guest", "Payment succeeds"]])]],
]);

let nextId = 6000;

/** point/run state per case id: last outcome + a little history. */
const pointState = new Map<number, { outcome: string; runId: number | null }>([
  [5001, { outcome: "passed", runId: 700 }],
  [5002, { outcome: "failed", runId: 700 }],
  [5003, { outcome: "blocked", runId: 699 }],
  [5004, { outcome: "", runId: null }],
  [5005, { outcome: "passed", runId: 698 }],
  [5101, { outcome: "", runId: null }],
]);
const historyByCase = new Map<number, RunOutcome[]>([
  [5001, [
    { outcome: "Passed", completed_date: "2026-07-13T09:00:00Z", run_id: 700, result_id: 7000, run_by: "Demo Tester" },
    { outcome: "Failed", completed_date: "2026-07-12T09:00:00Z", run_id: 695, result_id: 6950, run_by: "Demo Tester" },
  ]],
  [5002, [{ outcome: "Failed", completed_date: "2026-07-13T09:00:00Z", run_id: 700, result_id: 7000, run_by: "Demo Tester" }]],
]);
let nextRunId = 701;

const SUITE_BY_PBI = new Map<number, EnsuredSuite>([
  [1001, { plan_id: 90, plan_name: "Demo Test Plan", suite_id: 91, created_plan: false }],
  [1002, { plan_id: 90, plan_name: "Demo Test Plan", suite_id: 93, created_plan: false }],
]);
const PBI_BY_SUITE = new Map([...SUITE_BY_PBI].map(([pbi, s]) => [s.suite_id, pbi]));

const boardItems: BoardData["items"] = [
  { id: 2001, title: "Demo Task - wire the login flow", work_item_type: "Task", state: "In Progress", state_color: "007acc", column: "In Progress", assigned_to: "Demo User", tags: "demo", priority: 2, changed_date: "2026-07-13T08:00:00Z", parent: { id: 1001, title: "Demo - Login & session flow", work_item_type: "Product Backlog Item" }, project: "Demo Project" },
  { id: 2002, title: "Demo Task - write test cases", work_item_type: "Task", state: "To Do", state_color: "b2b2b2", column: "To Do", assigned_to: "Demo User", tags: "", priority: 2, changed_date: "2026-07-13T07:00:00Z", parent: { id: 1001, title: "Demo - Login & session flow", work_item_type: "Product Backlog Item" }, project: "Demo Project" },
  { id: 2003, title: "Demo Bug - session timeout not enforced", work_item_type: "Bug", state: "To Do", state_color: "cc293d", column: "To Do", assigned_to: "Demo User", tags: "demo", priority: 1, changed_date: "2026-07-13T06:00:00Z", parent: null, project: "Demo Project" },
  { id: 2004, title: "Demo Task - done example", work_item_type: "Task", state: "Done", state_color: "339933", column: "Done", assigned_to: "Demo User", tags: "", priority: 3, changed_date: "2026-07-12T06:00:00Z", parent: { id: 1002, title: "Demo - Checkout redesign", work_item_type: "Product Backlog Item" }, project: "Demo Project" },
];

const boardStates: BoardData["states_by_type"] = {
  Task: [
    { name: "To Do", color: "b2b2b2", category: "Proposed" },
    { name: "In Progress", color: "007acc", category: "InProgress" },
    { name: "Done", color: "339933", category: "Completed" },
  ],
  Bug: [
    { name: "To Do", color: "cc293d", category: "Proposed" },
    { name: "In Progress", color: "007acc", category: "InProgress" },
    { name: "Done", color: "339933", category: "Completed" },
  ],
};

const comments = new Map<number, WorkComment[]>([
  [2003, [{ id: 1, text: "Repro'd on the demo build.", text_html: "<div>Repro'd on the demo build.</div>", created_by: "Demo User", created_by_id: "demo", created_date: "2026-07-13T06:30:00Z", modified_date: "2026-07-13T06:30:00Z", avatar_url: "" }]],
]);

const detailFor = (b: BoardData["items"][number]): WorkItemDetail => ({
  id: b.id,
  title: b.title,
  work_item_type: b.work_item_type,
  state: b.state,
  assigned_to: b.assigned_to,
  assigned_to_unique: "demo@local",
  activity: "Development",
  tags: b.tags,
  area_path: "Demo Project\\Demo Team",
  iteration_path: "Demo Project\\Sprint 1",
  remaining_work: 2,
  completed_work: 1,
  original_estimate: 3,
  start_date: "2026-07-10T00:00:00Z",
  target_date: "2026-07-15T00:00:00Z",
  description_text: "Demo description. Nothing here is real.",
  description_html: "<div><b>Demo description.</b> Nothing here is real.<ul><li>bullet one</li><li>bullet two</li></ul></div>",
  description_field: b.work_item_type === "Bug" ? "Microsoft.VSTS.TCM.ReproSteps" : "System.Description",
  extra_pages:
    b.work_item_type === "Bug"
      ? [
          {
            name: "RCA",
            fields: [
              { label: "Initial Findings", reference_name: "Demo.InitialFindings", section: 0, kind: "html", allowed: [], value: "<div>### What is the issue?\n**Session timeout** never fires in demo mode.</div>" },
              { label: "Root Cause Category", reference_name: "Demo.RootCauseCategory", section: 1, kind: "pick", allowed: ["Code Defect", "Design/Requirement", "Environment"], value: "Code Defect" },
            ],
          },
          {
            name: "Preventive Measures",
            fields: [
              { label: "Lessons Learned", reference_name: "Demo.LessonsLearned", section: 0, kind: "html", allowed: [], value: "" },
            ],
          },
        ]
      : [],
  extra_pages_error: null,
  inline_images: [],
});

// ------------------------------------------- Auto Test and API Templates

// What the Auto Test and API Templates screens read: local files on a real
// machine (scripts, runs, accounts, environments, templates), kept here in
// memory instead, so sample data never shows - or writes - this machine's
// own. Every address is under example.test, every account is invented, and
// no account carries a password: the Accounts dialog shows its fields empty.
// Anything that would open a real browser, read a file the person picked or
// open a page is refused with a sentence, the way execution reports are.

/** A saved script, as `autoRunLoadScript` answers it. */
type DemoScript = NonNullable<Extract<Awaited<ReturnType<typeof commands.autoRunLoadScript>>, { status: "ok" }>["data"]>;
type DemoAction = DemoScript["steps"][number]["actions"][number];

const SITE = "https://portal.example.test";
/** Epoch milliseconds as text, the way runs and test files carry a time. */
const at = (y: number, m: number, d: number, h: number, min = 0) => String(Date.UTC(y, m - 1, d, h, min));

const role = (r: string, name: string) => ({ role: r, name });

const scripts = new Map<number, DemoScript>([
  [
    5001,
    {
      case_id: 5001,
      title: "Login - valid credentials",
      area: "Sign-in",
      // Its data comes from the Locked user fixture, through a setup.
      setup: { fixture: "locked-user" },
      steps: [
        {
          step_number: 1,
          actions: [
            { kind: "navigate", url: `${SITE}/login` },
            { kind: "expect_visible", selector: role("heading", "Sign in") },
          ],
        },
        {
          step_number: 2,
          actions: [
            { kind: "sign_in", account: "portal.tester" },
            { kind: "expect_visible", selector: role("heading", "Dashboard") },
          ],
        },
      ],
    },
  ],
  [
    5002,
    {
      case_id: 5002,
      title: "Login - wrong password shows an error",
      steps: [
        {
          step_number: 1,
          actions: [
            { kind: "navigate", url: `${SITE}/login` },
            { kind: "expect_visible", selector: role("heading", "Sign in") },
          ],
        },
        {
          step_number: 2,
          actions: [
            { kind: "fill", selector: role("textbox", "Email"), value: "tester@example.test" },
            { kind: "fill", selector: role("textbox", "Password"), value: "not-the-password" },
            { kind: "click", selector: role("button", "Sign in") },
            { kind: "expect_text", selector: role("alert", ""), equals: "The email or password is incorrect." },
          ],
        },
        {
          step_number: 3,
          actions: [
            { kind: "sign_in", account: "portal.tester" },
            { kind: "expect_visible", selector: role("heading", "Dashboard") },
          ],
        },
      ],
      suspected_defect: {
        step_number: 2,
        note: "The page reloads with an empty form and no error message after a wrong password.",
        marked_at: at(2026, 10, 2, 14, 10),
      },
    },
  ],
  [
    5003,
    {
      case_id: 5003,
      title: "Login - locked account is refused",
      steps: [
        {
          step_number: 1,
          actions: [{ kind: "navigate", url: `${SITE}/login` }],
          unchecked: "The account is locked by the precondition, before the run starts.",
        },
        {
          step_number: 2,
          actions: [
            { kind: "fill", selector: role("textbox", "Email"), value: "locked.user@example.test" },
            { kind: "click", selector: role("button", "Sign in") },
            { kind: "expect_contains_text", selector: role("alert", ""), value: "locked" },
            {
              kind: "expect_database",
              sql: "SELECT status FROM users WHERE email = 'locked.user@example.test'",
              column: "status",
              equals: "Locked",
            },
          ],
        },
      ],
      preconditions: [
        {
          flow: "accounts-locked-user",
          stage: "lock",
          value: 3107,
          why: "The case signs in as a user whose account is locked.",
        },
      ],
    },
  ],
  [
    5004,
    {
      case_id: 5004,
      title: "Session - expires after timeout",
      account: "portal.tester",
      no_save: true,
      steps: [
        {
          step_number: 1,
          actions: [
            { kind: "navigate", url: `${SITE}/dashboard` },
            { kind: "expect_visible", selector: role("heading", "Dashboard") },
          ],
        },
        {
          step_number: 2,
          actions: [
            { kind: "click", selector: role("link", "Profile") },
            { kind: "check_url", contains: "/login" },
          ],
        },
      ],
    },
  ],
]);

/** What a step's action did, in the words the Script window's readable
 * view uses for it. */
function actionLine(a: DemoAction): string {
  return sentenceText(describeAction(a));
}

/** A step of a recorded run: every action passed. */
const passedStep = (script: DemoScript, n: number) => ({
  step_number: n,
  outcomes: (script.steps.find((s) => s.step_number === n)?.actions ?? []).map((a) => ({ ok: true, detail: actionLine(a) })),
});

const FAIL_SHOT = "case-5002-step-2.png";
const DEMO_CASE_VIDEO = "video-1700000000000-000001.mp4";

/** One unattended run with a case of each result, one of them retried,
 * waiting to be reviewed. One run, so its Report button is the only one on
 * Past runs (the help site points at it). */
const autoRuns: LocalRun_Serialize[] = [
  {
    id: "run-20261002",
    pbi_id: 1001,
    started_at: at(2026, 10, 2, 13, 45),
    mode: "unattended",
    environment: "Staging",
    cases: [
      {
        case_id: 5001,
        title: "Login - valid credentials",
        verdict: "Passed",
        note: "",
        proposed: "Passed",
        reason: "Every check passed.",
        duration_ms: 8400,
        steps: [1, 2].map((n) => passedStep(scripts.get(5001)!, n)),
      },
      {
        case_id: 5002,
        title: "Login - wrong password shows an error",
        verdict: "",
        note: "",
        proposed: "Failed",
        reason: "Step 2: the error message did not appear within 5 seconds.",
        duration_ms: 12100,
        video: DEMO_CASE_VIDEO,
        video_marks: {
          length_ms: 18000,
          steps: [
            { step_number: 0, at_ms: 0 },
            {
              step_number: 1,
              at_ms: 3000,
              actions: [
                { label: "Click", at_ms: 3200 },
                { label: "Type 'Annual'", at_ms: 3900 },
              ],
            },
            { step_number: 2, at_ms: 8000, failed: true, actions: [{ label: "Check: shows 'Saved'", at_ms: 8300 }] },
            { step_number: 3, cleanup: true, at_ms: 14000 },
          ],
        },
        steps: [
          passedStep(scripts.get(5002)!, 1),
          {
            step_number: 2,
            screenshot: FAIL_SHOT,
            outcomes: [
              { ok: true, detail: 'Filled textbox "Email"' },
              { ok: true, detail: 'Filled textbox "Password"' },
              { ok: true, detail: 'Clicked button "Sign in"' },
              { ok: false, detail: "No error message appeared within 5 seconds", screenshot: FAIL_SHOT },
            ],
          },
        ],
      },
      {
        case_id: 5003,
        title: "Login - locked account is refused",
        verdict: "",
        note: "",
        proposed: "Blocked",
        reason: "precondition not met: Lock the account is not done for 3107 in Set up a locked account.",
        steps: [],
      },
      {
        case_id: 5004,
        title: "Session - expires after timeout",
        verdict: "",
        note: "",
        proposed: "Passed",
        reason: "Every check passed.",
        duration_ms: 15800,
        account: "portal.tester",
        retried: "The site answered 502 Bad Gateway while the dashboard was loading.",
        steps: [
          { step_number: 0, outcomes: [{ ok: true, detail: "Signed in as portal.tester" }] },
          ...[1, 2].map((n) => passedStep(scripts.get(5004)!, n)),
        ],
      },
    ],
  },
];

/** The active environment's accounts. No passwords, ever: each tester
 * types their own. */
let autoRunAccounts: Account[] = [
  { key: "portal.tester", label: "Portal tester", username: "tester@example.test", password: "" },
  { key: "portal.admin", label: "Portal admin", username: "admin@example.test", password: "" },
];
/** One login an assistant found for the environment, with only the fact
 * that a password exists for it. */
let accountProposals: ProposedAccount[] = [
  { key: "portal.reviewer", label: "Portal reviewer", username: "reviewer@example.test", role: "Reviewer", has_password: true, no_password: null, marks: [] },
];

let environments: EnvListView = {
  active: "staging",
  playwright_export: "staging",
  environments: [
    {
      id: "staging",
      name: "Staging",
      start_url: `${SITE}/`,
      allowed_origins: ["https://login.example.test"],
      db_id: "dev",
      test_environment: true,
      test_prefix: "AUTOTEST",
      has_default_password: false, seeder: { pms_address: "" }, seeder_has_key: false,
      db_auto_approve: false, password_expiry_query: "", active_session_query: "", reset_expired_passwords: false, account_lookup: { table: "PeoplesHR.HS_SM_USER_ACCOUNT", username_column: "USRACC_USER_ID", password_column: "USRACC_PASSWORD" },
    },
    {
      id: "qa",
      name: "QA",
      start_url: "https://qa.portal.example.test/",
      allowed_origins: [],
      db_id: "qa",
      test_environment: true,
      test_prefix: "AUTOTEST",
      has_default_password: false, seeder: { pms_address: "" }, seeder_has_key: false,
      db_auto_approve: false, password_expiry_query: "", active_session_query: "", reset_expired_passwords: false, account_lookup: { table: "PeoplesHR.HS_SM_USER_ACCOUNT", username_column: "USRACC_USER_ID", password_column: "USRACC_PASSWORD" },
    },
  ],
};

/** Two sample assistants for the Assistants card: one replaying a case in
 * the main Auto Test browser, one exploring in a browser of its own, each
 * signed in as a different account. */
const demoAgents: AgentView[] = [
  {
    label: "Assistant 1",
    client: "claude-code",
    slot: 0,
    own_browser: false,
    browser: "Edge",
    account: "hr_admin",
    activity: { kind: "replaying", case_id: 4521, step: 3, of: 7 },
    idle_minutes: 0,
    changed_for_testing: false,
    saves_blocked: false,
    can_stop: true,
    recent_calls: [
      { id: 3, tool: "replay_autorun_to_step", started_ms: Date.now(), duration_ms: null, outcome: "running" },
      { id: 2, tool: "get_autorun_script", started_ms: Date.now(), duration_ms: 320, outcome: "done" },
      { id: 1, tool: "get_guide", started_ms: Date.now(), duration_ms: 140, outcome: "done" },
    ],
  },
  {
    label: "Assistant 2",
    client: "claude-code",
    slot: 1,
    own_browser: true,
    browser: "Edge",
    account: "portal.tester",
    activity: { kind: "discovering", area: "Profile" },
    idle_minutes: 0,
    changed_for_testing: false,
    saves_blocked: false,
    can_stop: false,
    recent_calls: [
      { id: 5, tool: "try_autorun_action", started_ms: Date.now(), duration_ms: 2400, outcome: "failed" },
      { id: 4, tool: "get_autorun_page", started_ms: Date.now(), duration_ms: 510, outcome: "done" },
    ],
  },
];

let autoRunNav: NavView = {
  direct_urls: false,
  modules: [
    { area: "Sign-in", module: "Login", clicks: ['link "Sign in"'], arrived: `${SITE}/login`, recorded: at(2026, 9, 24, 11), repaired_by_assistant: null },
    { area: "Profile", module: "Profile", clicks: ['button "Account"', 'link "Profile"'], arrived: `${SITE}/profile`, recorded: at(2026, 9, 24, 11, 5), repaired_by_assistant: null },
  ],
  save_words: ["confirm"],
  built_in_save_words: ["save", "update", "delete", "submit", "approve", "publish", "assign", "add", "create", "insert"],
  protected: [],
};

let testFiles: TestFile[] = [
  { name: "profile-photo.png", size: 48213, modified: at(2026, 9, 22, 8) },
  { name: "proof-of-address.pdf", size: 120440, modified: at(2026, 9, 22, 8, 2) },
];

let quirks: Quirk_Serialize[] = [];

/** The sample templates' flow: three stages, the last one with no template yet. */
let apiFlows: Flow_Serialize[] = [
  {
    id: "accounts-locked-user",
    title: "Set up a locked account",
    module: "Accounts",
    subject: { name: "user_id", type: "number" },
    sources: ["Pages/Admin/Users/Edit.cshtml.cs"],
    stages: [
      { id: "create", title: "Create a user", check: "SELECT 1 FROM Users WHERE Id = @subject" },
      { id: "lock", title: "Lock the account", requires: ["create"], check: "SELECT 1 FROM Users WHERE Id = @subject AND IsLocked = 1" },
      {
        id: "notify",
        title: "Send the lockout email",
        requires: ["lock"],
        optional: true,
        check: "SELECT 1 FROM Emails WHERE UserId = @subject AND Kind = 'Lockout'",
      },
    ],
    saved: { at: "2026-09-29 10:05:00", sample: { user_id: 3107 } },
  },
];

const PROVEN = (when: string, outputs: Record<string, unknown> = {}) => ({
  at: when,
  origin: SITE,
  account: "portal.admin",
  outputs,
  environment: "Staging",
});

let apiTemplates: SavedTemplate_Serialize[] = [
  {
    template: {
      id: "accounts-create-user",
      title: "Create a user",
      module: "Accounts",
      effect: "create",
      description: "Creates a portal user with a name and an email address, and returns the new user's id.",
      sources: ["Pages/Admin/Users/New.cshtml.cs"],
      antiforgery: { page: "/admin/users/new" },
      params: [
        { name: "display_name", type: "string", required: true, description: "The name shown on the profile", lookup: null },
        { name: "email", type: "string", required: true, description: "A unique address under example.test", lookup: null },
        { name: "roles", type: "list", required: false, description: "Role names", lookup: "SELECT Name FROM Roles", default: [] },
      ],
      steps: [
        {
          name: "create",
          method: "POST",
          path: "/admin/users/new",
          query: { handler: "Create" },
          json: { displayName: "{display_name}", email: "{email}", roles: "{roles}" },
          form: null,
          expect: { status: 200, json: { success: true } },
          capture: { user_id: "$.id" },
        },
      ],
      outputs: ["user_id"],
      stage: { flow: "accounts-locked-user", id: "create" },
      proven: PROVEN("2026-09-29 09:40:00", { user_id: 3107 }),
    },
    runs: [
      { at: "2026-10-01 08:15:00", mode: "run", account: "portal.admin", ok: true, outputs: { user_id: 3122 } },
      { at: "2026-09-29 09:40:00", mode: "prove", account: "portal.admin", ok: true, outputs: { user_id: 3107 } },
    ],
    here: { state: "confirmed", last_failure: null },
  },
  {
    template: {
      id: "accounts-lock-user",
      title: "Lock a user account",
      module: "Accounts",
      effect: "edit",
      description: "Locks a user's account, as three wrong passwords in a row would.",
      sources: ["Pages/Admin/Users/Edit.cshtml.cs"],
      antiforgery: { page: "/admin/users/edit" },
      params: [{ name: "user_id", type: "number", required: true, description: "The user to lock", lookup: "SELECT TOP 5 Id FROM Users" }],
      steps: [
        {
          name: "lock",
          method: "POST",
          path: "/admin/users/edit",
          query: { handler: "Lock", id: "{user_id}" },
          json: null,
          form: { reason: "Locked for testing" },
          expect: { status: 200, json: null },
          capture: {},
        },
      ],
      outputs: [],
      stage: { flow: "accounts-locked-user", id: "lock" },
      proven: PROVEN("2026-09-29 09:52:00"),
    },
    runs: [
      { at: "2026-10-01 08:16:00", mode: "run", account: "portal.admin", ok: true },
      { at: "2026-09-29 09:52:00", mode: "prove", account: "portal.admin", ok: true },
    ],
    here: { state: "confirmed", last_failure: null },
  },
  {
    template: {
      id: "accounts-reset-password",
      title: "Reset a password",
      module: "Accounts",
      effect: "edit",
      description: "Sends a user a password reset link. Imported from a colleague's export.",
      sources: ["Pages/Account/ResetPassword.cshtml.cs"],
      antiforgery: { page: "/account/reset-password" },
      params: [{ name: "email", type: "string", required: true, description: "The user's email address", lookup: null }],
      steps: [
        {
          name: "reset",
          method: "POST",
          path: "/account/reset-password",
          query: {},
          json: null,
          form: { email: "{email}" },
          expect: { status: 200, json: null },
          capture: {},
        },
      ],
      outputs: [],
      proven: null,
    },
    runs: [],
    here: { state: "unconfirmed" },
  },
  {
    template: {
      id: "profile-update-name",
      title: "Update the display name",
      module: "Profile",
      effect: "edit",
      description: "Changes the display name on a user's profile.",
      sources: ["Pages/Profile/Index.cshtml.cs"],
      antiforgery: { page: "/profile" },
      params: [
        { name: "user_id", type: "number", required: true, description: "Whose profile", lookup: "SELECT TOP 5 Id FROM Users" },
        { name: "display_name", type: "string", required: true, description: "The new name", lookup: null },
      ],
      steps: [
        { name: "open", method: "GET", path: "/profile", query: { id: "{user_id}" }, json: null, form: null, expect: { status: 200, json: null }, capture: {} },
        {
          name: "save",
          method: "POST",
          path: "/profile",
          query: { handler: "Save" },
          json: { displayName: "{display_name}" },
          form: null,
          expect: { status: 200, json: { success: true } },
          capture: {},
        },
      ],
      outputs: [],
      proven: PROVEN("2026-09-26 15:20:00"),
    },
    runs: [
      {
        at: "2026-10-02 11:02:00",
        mode: "run",
        account: "portal.tester",
        ok: false,
        failed_step: "save",
        detail: "The site answered 403: this account may not edit another user's profile.",
      },
      { at: "2026-09-26 15:20:00", mode: "prove", account: "portal.admin", ok: true },
    ],
    here: { state: "confirmed", last_failure: null },
  },
  {
    template: {
      id: "profile-add-address",
      title: "Add a delivery address",
      module: "Profile",
      effect: "create",
      description: "Adds a delivery address to a user's profile, with a proof of address attached.",
      sources: ["Pages/Profile/Addresses.cshtml.cs"],
      antiforgery: { page: "/profile/addresses" },
      params: [
        { name: "user_id", type: "number", required: true, description: "Whose profile", lookup: "SELECT TOP 5 Id FROM Users" },
        { name: "line1", type: "string", required: true, description: "The first line of the address", lookup: null },
      ],
      steps: [
        {
          name: "add",
          method: "POST",
          path: "/profile/addresses",
          query: { handler: "Add", id: "{user_id}" },
          json: null,
          form: { line1: "{line1}" },
          files: { proof: "proof-of-address.pdf" },
          expect: { status: 200, json: null },
          capture: { address_id: "$.id" },
        },
      ],
      outputs: ["address_id"],
      proven: PROVEN("2026-09-30 10:45:00", { address_id: 88 }),
    },
    runs: [{ at: "2026-09-30 10:45:00", mode: "prove", account: "portal.admin", ok: true, outputs: { address_id: 88 } }],
    here: { state: "confirmed", last_failure: null },
  },
];

/** The sample fixtures: drafts the templates above build for a script's
 * setup: two built (one of them twice), and one never run. */
/** A flow is confirmed when every template on its stages is. */
function demoFlowHere(): Record<string, Here> {
  return Object.fromEntries(
    apiFlows.map((f) => {
      const on = apiTemplates.filter((t) => t.template.stage?.flow === f.id);
      const ok = on.length > 0 && on.every((t) => t.here.state === "confirmed");
      const here: Here = ok ? { state: "confirmed", last_failure: null } : { state: "unconfirmed" };
      return [f.id, here];
    }),
  );
}

let apiFixtures: SavedFixture[] = [
  {
    fixture: {
      id: "locked-user",
      name: "Locked user",
      account: "portal.admin",
      steps: [
        { template: "accounts-create-user", params: { display_name: "AUTOTEST locked user", email: "locked.user@example.test" } },
        { template: "accounts-lock-user", params: { user_id: "{{create.user_id}}" } },
      ],
      outputs: { user_id: "create.user_id" },
      creates: [{ kind: "user", id: "{{user_id}}", name: "AUTOTEST locked user" }],
    },
    runs: [
      { at: "2026-10-03 09:12:00", ok: true, outputs: { user_id: 3131 } },
      { at: "2026-09-27 16:40:00", ok: true, outputs: { user_id: 3122 } },
    ],
    here: { state: "confirmed", last_failure: null },
  },
  {
    fixture: {
      id: "user-with-address",
      name: "User with a home address",
      account: "portal.admin",
      steps: [
        { template: "accounts-create-user", params: { display_name: "AUTOTEST address user", email: "address.user@example.test" } },
        { template: "profile-add-address", params: { user_id: "{{create.user_id}}", line1: "AUTOTEST home address" } },
      ],
      outputs: { user_id: "create.user_id", address_id: "address.address_id" },
      creates: [
        { kind: "user", id: "{{user_id}}", name: "AUTOTEST address user" },
        { kind: "address", id: "{{address_id}}", name: "AUTOTEST home address" },
      ],
    },
    runs: [{ at: "2026-09-25 10:30:00", ok: true, outputs: { user_id: 3110, address_id: 88 } }],
    here: { state: "confirmed", last_failure: null },
  },
  {
    fixture: {
      id: "expired-session-user",
      name: "User whose session expires",
      account: "portal.admin",
      steps: [{ template: "accounts-create-user", params: { display_name: "AUTOTEST session user", email: "session.user@example.test" } }],
      outputs: { user_id: "create.user_id" },
      creates: [{ kind: "user", id: "{{user_id}}", name: "AUTOTEST session user" }],
    },
    runs: [],
    here: { state: "confirmed", last_failure: null },
  },
];

/** A day count ago, as the record of test-made drafts writes a time. */
const daysAgo = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString();

/** What the record of test-made drafts holds for the Staging environment:
 * two users the Locked user fixture made (the older one replaced by a
 * Rebuild), and an address no proven delete template can remove. */
const testMade: CleanupLine_Serialize[] = [
  {
    entry: { environment: "staging", kind: "user", id: "3122", name: "AUTOTEST locked user", created_at: daysAgo(9), fixture: "Locked user", run_id: "fx-1", status: "present" },
    deletable: true,
    note: null,
  },
  {
    entry: { environment: "staging", kind: "user", id: "3107", name: "AUTOTEST locked user", created_at: daysAgo(14), fixture: "Locked user", run_id: "fx-0", status: "present" },
    deletable: true,
    note: null,
  },
  {
    entry: { environment: "staging", kind: "address", id: "88", name: "AUTOTEST home address", created_at: daysAgo(11), fixture: "User with a home address", run_id: "fx-2", status: "present" },
    deletable: false,
    note: "no proven delete template for address",
  },
];

/** Case 5001's setup as the script editor shows it. */
const setupView: SetupView = {
  fixture_name: "Locked user",
  account: "portal.admin",
  steps: [
    "Create a user: display_name = AUTOTEST locked user, email = locked.user@example.test",
    "Lock a user account: user_id = {{create.user_id}}",
  ],
  creates: ["user AUTOTEST locked user"],
};

/** A run of a selection, as an unattended run would save it: the machine
 * proposes, the person decides in the review. */
function replayRun(pbiId: number, cases: { case_id: number; title: string }[], account: string | null): LocalRun_Serialize {
  return {
    id: `run-${Date.now()}`,
    pbi_id: pbiId,
    started_at: String(Date.now()),
    mode: "unattended",
    environment: environments.environments.find((e) => e.id === environments.active)?.name ?? null,
    cases: cases.map((c) => {
      const script = scripts.get(c.case_id);
      return {
        case_id: c.case_id,
        title: c.title,
        verdict: "",
        note: "",
        proposed: script ? "Passed" : "",
        reason: script ? "Every check passed." : "This case has no script.",
        duration_ms: 9000,
        account: account ?? script?.account ?? null,
        steps: script ? script.steps.map((s) => passedStep(script, s.step_number)) : [],
      };
    }),
  };
}

// ------------------------------------------------------- capture-mode names

/** The help site's screenshots are taken on this data (capture mode), and
 * they must never show the word it is named by. Rather than a second
 * dataset, every answer the patched commands give passes through this map
 * in capture mode, so a screen added later is covered without anyone
 * remembering to. Ordered: longer phrases before the words inside them.
 * Whatever a phrase here does not cover falls to the last rule, which
 * keeps the case of the word it replaces ("Demo." -> "Portal."). Normal
 * sample-data mode (capture off) is untouched. */

/** The pull request's linked work item id was borrowed from a real
 *  organisation along with its title. Capture mode answers a sample id
 *  instead (2005 is free: the board uses 2001-2004), so no real work item
 *  number reaches a screenshot. neutralName only rewrites text, so the
 *  number itself is swapped in neutralValue. */
const BORROWED_WORK_ITEM = 143783;
const CAPTURE_WORK_ITEM = 2005;
const CAPTURE_NUMBERS = new Map<number, number>([[BORROWED_WORK_ITEM, CAPTURE_WORK_ITEM]]);

export const CAPTURE_NAMES: [string, string][] = [
  ["Demo - Login & session flow", "Login and session flow"],
  ["Demo - Checkout redesign", "Checkout redesign"],
  ["DemoOrg", "Contoso"],
  ["Demo Project", "Customer Portal"],
  ["Demo Team", "Portal Team"],
  ["Demo Test Plan", "Release 2.4"],
  ["Demo Folder", "Web app"],
  ["Demo Config", "Windows 11, Edge"],
  ["Demo Task - wire the login flow", "Wire the login form to the session service"],
  ["Demo Task - write test cases", "Write test cases for signing in"],
  ["Demo Bug - session timeout not enforced", "Session timeout is not enforced"],
  ["Demo Task - done example", "Add the guest checkout button"],
  ["Demo Task - ", ""],
  ["Demo Bug - ", ""],
  ["Demo User", "Alex Tester"],
  ["Demo Tester", "Priya Raman"],
  ["demo@local", "alex.tester@contoso.com"],
  ["Demo mode: ", ""],
  ["Demo description: what changed and why.", "What changed and why."],
  ["Demo description. Nothing here is real.", "Users stay signed in until they sign out or the session times out."],
  ["<b>Demo description.</b> Nothing here is real.", "<b>Users stay signed in</b> until they sign out or the session times out."],
  ["<li>bullet one</li><li>bullet two</li>", "<li>Sign in, then leave the page idle for 30 minutes.</li><li>Click any link: the sign-in page should open.</li>"],
  ["Demo failure comment", "The error message did not appear."],
  ["Demo: step 3", "Step 3"],
  ["the demo build", "the staging build"],
  ["in demo mode", "on staging"],
  ["A demo user exists", "A test user exists"],
  ["the demo account", "the test account"],
  ["A demo pull request - there is no description in the demo data.", "Adds the PBI scope filter to the board."],
  ["Publishing is off in demo data.", "Publishing is off."],
  // People, a work item and a test project from real life that the sample
  // history, pull request and build log borrowed.
  ["Avin Alwis", "Alex Tester"],
  ["Dilshan Kaviratne", "Sam Doyle"],
  ["Ishani Dasanayake", "Priya Raman"],
  ["Naveen Warnakulasuriya", "Jordan Lee"],
  ["Participants - Selected employees and department inconsistencies", "Sign-in page keeps the old session after a password change"],
  ["Timeline - split weight across sprints", "Session timeout is not enforced"],
  [`demo-wi/${BORROWED_WORK_ITEM}`, `demo-wi/${CAPTURE_WORK_ITEM}`],
  ["PeoplesHR.PMS.Infrastructure.Tests", "Portal.Infrastructure.Tests"],
  ["C:\\demo\\v2.exe", "C:\\Users\\alex.tester\\AppData\\Local\\TestCaseManager\\current\\v2.exe"],
];

/** The capture organisation and project, as the context bar shows them. */
export const CAPTURE_ORG = "Contoso";
export const CAPTURE_PROJECT = "Customer Portal";

/** One string under the capture names. */
export function neutralName(text: string): string {
  let out = text;
  for (const [from, to] of CAPTURE_NAMES) out = out.split(from).join(to);
  return out.replace(/\bdemo\b/gi, (w) => (w === "DEMO" ? "PORTAL" : w[0] === "D" ? "Portal" : "portal"));
}

/** Every string inside a value, under the capture names. */
function neutralValue<T>(value: T): T {
  if (typeof value === "string") return neutralName(value) as T;
  if (typeof value === "number") return (CAPTURE_NUMBERS.get(value) ?? value) as T;
  if (Array.isArray(value)) return value.map(neutralValue) as T;
  if (value && typeof value === "object") {
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, neutralValue(v)])) as T;
  }
  return value;
}

/** The patches, each answering under the capture names. */
function neutralized<T extends Record<string, (...args: never[]) => unknown>>(patches: T): T {
  return Object.fromEntries(
    Object.entries(patches).map(([name, fn]) => [
      name,
      (...args: never[]) => Promise.resolve(fn(...args)).then(neutralValue),
    ]),
  ) as T;
}

/** A name as the screen shows it: neutral in capture mode, as-is otherwise. */
const shown = (text: string) => (isCaptureMode() ? neutralName(text) : text);

// ---------------------------------------------------------------- patches

function applyPatches() {
  // Capture mode shots must never name demo data (house rule): a neutral
  // display name stands in for the usual "(DEMO DATA)" marker.
  const auth: AuthStatus = {
    signed_in: true,
    account: isCaptureMode() ? "Alex Tester" : "demo@local (DEMO DATA)",
  };
  const allCases = () => [...casesByPbi.values()].flat();
  const findCase = (id: number) => allCases().find((c) => c.id === id);

  // The live settings, read before the patches replace the command: the
  // sample clone stands in for the Playwright folder only.
  const realGetAppSettings = commands.getAppSettings;

  // Repositories and pull requests: the per-project and the combined
  // commands answer the same sample, every row naming its project.
  const demoRepos = [
    { id: "demo-repo-1", name: "demo-web", project: "Demo Project" },
    { id: "demo-repo-2", name: "demo-api", project: "Demo Project" },
  ];
  // Your recently completed pull requests, newest closed first, from both
  // repositories.
  const demoMyCompletedPrs = [
    { id: 498, title: "Remember the last picked PBI", repo: "demo-api", closed: "2026-07-17T15:20:00Z" },
    { id: 495, title: "Fix the import preview's column widths", repo: "demo-web", closed: "2026-07-12T09:05:00Z" },
  ].map((p) => ({
    ...p,
    repo_id: p.repo === "demo-web" ? "demo-repo-1" : "demo-repo-2",
    project: "Demo Project",
    author: "Demo User", source_branch: "feature/demo", target_branch: "main",
    created: "2026-07-10T08:00:00Z",
    description: "Demo description: what changed and why.", is_draft: false, has_conflicts: false,
    my_vote: 0,
    reviewers: [{ display_name: "Alex Kim", vote: 10 }],
    web_url: `https://example.invalid/demo-pr/${p.id}`,
    status: "completed", merge_commit: "",
  }));
  const demoPrOverview = {
    awaiting: [
      {
        id: 501, title: "Add PBI scope to the board", repo: "demo-web", repo_id: "demo-repo-1",
        project: "Demo Project",
        author: "Sam Rivera", source_branch: "feature/pbi-scope", target_branch: "main",
        created: "2026-07-17T09:00:00Z",
        description: "Demo description: what changed and why.", is_draft: false, has_conflicts: false,
        my_vote: 0,
        reviewers: [
          { display_name: "Demo User", vote: 0 },
          { display_name: "Alex Kim", vote: 10 },
        ],
        web_url: "https://example.invalid/demo-pr/501",
      },
    ],
    mine: [
      {
        id: 502, title: "Electric border for the PBI chip", repo: "demo-web", repo_id: "demo-repo-1",
        project: "Demo Project",
        author: "Demo User", source_branch: "feature/electric-border", target_branch: "main",
        created: "2026-07-16T14:00:00Z",
        description: "Demo description: what changed and why.", is_draft: true, has_conflicts: true,
        my_vote: 0,
        reviewers: [{ display_name: "Sam Rivera", vote: -5 }],
        web_url: "https://example.invalid/demo-pr/502",
      },
    ],
  };
  const demoPrLinks = [
    {
      work_item_id: 2001, pr_id: 501, status: "active",
      title: "Add PBI scope to the board", repo: "demo-web", repo_id: "demo-repo-1",
      project: "Demo Project",
      web_url: "https://example.invalid/demo-pr/501",
      reviewers: [
        { display_name: "Demo Tester", vote: 10 },
        { display_name: "Demo User", vote: -5 },
        { display_name: "Dilshan Kaviratne", vote: 0 },
      ],
    },
    {
      work_item_id: 2001, pr_id: 499, status: "completed",
      title: "Earlier slice", repo: "demo-db", project: "Demo Project",
      web_url: "https://example.invalid/demo-pr/499",
      reviewers: [{ display_name: "Demo Tester", vote: 10 }],
    },
  ];

  // The sample pull requests' linked work item: its chip and its preview's
  // read. Not on the sample board, which the help screenshots use.
  const demoLinkedItem = {
    id: BORROWED_WORK_ITEM, work_item_type: "Bug",
    title: "Participants - Selected employees and department inconsistencies",
    state: "In Progress", state_color: "007acc",
  };

  const demoPw = playwrightPatches({ getAppSettings: realGetAppSettings });
  let demoAutorunMode: AutorunMode = "advanced";
  // App Basic mode is kept in memory too: the one shot that documents its
  // switch clicks it on, and a reload puts it back off.
  let demoAppSimpleMode = false;
  // The assistant's environment switch too, so a click never saves to this
  // machine's settings.
  let demoAssistantEnvSwitch = true;
  const demoSettings = async () => ({
    ...(await demoPw.getAppSettings()),
    autorun_mode: demoAutorunMode,
    app_simple_mode: demoAppSimpleMode,
    assistant_env_switch: demoAssistantEnvSwitch,
  });
  const patches = {
    // The Playwright tab: a made-up clone of the team's repo (dev/demoPlaywright).
    ...playwrightPatches({ getAppSettings: realGetAppSettings }),
    // The Skill Finder: invented kits and plugins (dev/demoSkillFinder).
    ...skillFinderPatches,
    // Auto Test's Basic/Advanced mode lives in memory here, never in the
    // settings file: every shot starts in Advanced (a reload resets it), and
    // the one that documents the switch clicks Basic.
    getAppSettings: demoSettings,
    setAssistantEnvSwitch: async (on: boolean) => {
      demoAssistantEnvSwitch = on;
      return ok(await demoSettings());
    },
    setAppSimpleMode: async (on: boolean) => {
      demoAppSimpleMode = on;
      return ok({
        settings: await demoSettings(),
        not_switched_on: [] as string[],
      });
    },
    setAutorunMode: async (mode: AutorunMode) => {
      demoAutorunMode = mode;
      return ok(await demoSettings());
    },
    // Every module on but the one held back (see DEMO_MODULES), so the
    // sample app shows everything (and the help
    // site documents it); a click on a module is answered here and never
    // saved to this machine's modules.json.
    modulesGet: () => Promise.resolve(DEMO_MODULES),
    // The sample app has a Playwright repo set, so Auto Test never opens
    // the "Playwright is needed" dialog in it or in the docs shots.
    pwRulesStatus: async () => ({ clone_set: true, clone_gone: false }),
    modulesSet: () => ok({ on: DEMO_MODULES, recommended: null }),
    // The extras switch reads locked whatever this machine holds, so the
    // sample app and the guide's shots never show the module held back
    // behind it.
    getExtrasUnlocked: () => Promise.resolve(false),
    authStatus: () => Promise.resolve(auth),
    resumeSession: () => Promise.resolve(auth),
    signIn: () => ok(auth),
    signOut: () => err("Demo mode: signing out is disabled"),
    setStaySignedIn: () => err("Demo mode: sign-in settings are disabled"),
    checkFieldRules: () => Promise.resolve({ checked: true, problems: [] }),
    checkUpdate: () => Promise.resolve({ available: null, blocked: null, failed_attempt: null }),
    applyUpdate: () => err("Demo mode: updates are disabled"),
    // Adding, renaming or removing one of your own databases would write
    // this machine's real Credential Manager and databases.json.
    dbAddCustom: () => err("Demo mode: adding a database is disabled"),
    dbRenameCustom: () => err("Demo mode: renaming a database is disabled"),
    dbRemoveCustom: () => err("Demo mode: removing a database is disabled"),

    listOrgs: () => ok([{ name: "DemoOrg", url: "https://example.invalid/demo" }]),
    listProjects: () => ok([{ id: "demo-project", name: "Demo Project" }]),
    searchPbis: (_o: string, _p: string, query: string) =>
      // Matched on the name shown, so a capture-mode search finds what the
      // picker lists.
      ok(PBIS.filter((b) => shown(`${b.id} ${b.title}`).toLowerCase().includes(query.toLowerCase()))),
    searchPbisAll: (_o: string, query: string) =>
      ok(PBIS.filter((b) => shown(`${b.id} ${b.title}`).toLowerCase().includes(query.toLowerCase()))),

    searchWikiPages: (_o: string, _p: string, query: string) =>
      ok(
        [
          { file_name: "Leave.md", path: "/Demo/Leave", wiki_name: "Demo.wiki", wiki_id: "demo-wiki", project: "Demo Project", highlights: "" },
          { file_name: "Payroll.md", path: "/Demo/Payroll", wiki_name: "Demo.wiki", wiki_id: "demo-wiki", project: "Demo Project", highlights: "" },
        ].filter((h) => h.path.toLowerCase().includes(query.toLowerCase())),
      ),

    listTestCaseFields: () => ok([]),
    testCaseFieldValues: () => ok([]),
    listProjectTags: () => ok(["demo", "smoke", "regression"]),
    classificationPaths: () => ok(["Demo Project", "Demo Project\\Demo Team"]),
    classificationPathsAll: () =>
      ok({ paths: ["Demo Project", "Demo Project\\Demo Team"], coverage: { shown: 1, total: 1 } }),
    listIterations: () =>
      ok([
        { path: "Demo Project", start_date: null, finish_date: null },
        { path: "Demo Project\\Sprint 1", start_date: "2026-07-06T00:00:00Z", finish_date: "2026-07-17T00:00:00Z" },
        { path: "Demo Project\\Sprint 2", start_date: "2026-07-20T00:00:00Z", finish_date: "2026-07-31T00:00:00Z" },
      ]),
    activityValues: () => ok(["Development", "Testing"]),

    pbiTestCases: (_o: string, pbiId: number) =>
      ok((casesByPbi.get(pbiId) ?? []).map((c) => ({ id: c.id, title: c.title, tags: c.tags, automation_status: c.automation_status }))),
    pbiTestCasesFull: (_o: string, pbiId: number) => ok(casesByPbi.get(pbiId) ?? []),
    // A suite's own cases: a requirement suite holds its PBI's sample cases;
    // the demo folder holds the first PBI's.
    suiteTestCasesFull: (_o: string, _p: string, _plan: number, suiteId: number) => {
      const pbiId = PBI_BY_SUITE.get(suiteId);
      return ok(pbiId != null ? (casesByPbi.get(pbiId) ?? []) : ([...casesByPbi.values()][0] ?? []));
    },
    testCasesByIds: (_o: string, ids: number[]) =>
      ok(ids.map(findCase).filter((c): c is TestCaseFull => Boolean(c))),

    submitQueue: async (_o: string, _p: string, pbiId: number, queue: TestCase[]) => {
      const list = casesByPbi.get(pbiId) ?? [];
      casesByPbi.set(pbiId, list);
      const results: SubmitItemResult[] = [];
      for (const [i, tc] of queue.entries()) {
        await sleep(120); // let the progress UI breathe like a real run
        const existing = tc.update_id != null ? list.find((c) => c.id === tc.update_id) : undefined;
        if (existing) {
          existing.title = tc.title;
          existing.steps = tc.steps;
          existing.automation_status = tc.automation_status;
          if (tc.tags.trim()) existing.tags = tc.tags;
          if (tc.preconditions.trim()) existing.preconditions = tc.preconditions;
          results.push({ index: i, title: tc.title, action: "updated", id: existing.id, error: null });
        } else {
          const id = nextId++;
          list.push({ ...full(id, tc.title, tc.tags, []), steps: tc.steps, step_ids: tc.steps.map((_, s) => String(s + 2)), preconditions: tc.preconditions, automation_status: tc.automation_status });
          pointState.set(id, { outcome: "", runId: null });
          results.push({ index: i, title: tc.title, action: "created", id, error: null });
        }
      }
      return { status: "ok" as const, data: results };
    },
    // Demo mode never reaches Azure DevOps, so the delete is offered and
    // removes from the in-memory store only. Permission is granted here so
    // the confirmation screen can actually be exercised.
    canDeleteTestCases: () => ok(true),
    deleteTestCases: (_o: string, _p: string, ids: number[]) => {
      for (const [pbi, list] of casesByPbi) {
        casesByPbi.set(pbi, list.filter((c) => !ids.includes(c.id)));
      }
      return ok(ids.map((id) => ({ id, deleted: true, error: "" })));
    },

    updateTestCase: (_o: string, _p: string, tc: TestCase) => {
      const existing = tc.update_id != null ? findCase(tc.update_id) : undefined;
      if (existing) {
        existing.title = tc.title;
        existing.steps = tc.steps;
        existing.automation_status = tc.automation_status;
        if (tc.tags.trim()) existing.tags = tc.tags;
        if (tc.preconditions.trim()) existing.preconditions = tc.preconditions;
      }
      return ok([]);
    },

    ensurePbiSuite: (_o: string, _p: string, pbiId: number) =>
      ok(SUITE_BY_PBI.get(pbiId) ?? { plan_id: 90, plan_name: "Demo Test Plan", suite_id: 91, created_plan: false }),
    findPbiSuite: (_o: string, _p: string, pbiId: number) => ok(SUITE_BY_PBI.get(pbiId) ?? null),
    listPlansWithSuites: () =>
      ok([
        {
          plan: { id: 90, name: "Demo Test Plan", area_path: "Demo Project", root_suite_id: 1 },
          suites: [
            { id: 95, name: "Demo Folder", suite_type: "staticTestSuite", requirement_id: null, parent_id: null },
            { id: 91, name: "Demo - Login & session flow", suite_type: "requirementTestSuite", requirement_id: 1001, parent_id: 95 },
            { id: 93, name: "Demo - Checkout redesign", suite_type: "requirementTestSuite", requirement_id: 1002, parent_id: 95 },
          ],
        },
      ]),
    listTestPoints: (_o: string, _p: string, _plan: number, suiteId: number) => {
      const pbiId = PBI_BY_SUITE.get(suiteId);
      const cases = pbiId != null ? (casesByPbi.get(pbiId) ?? []) : [];
      const points: TestPoint[] = cases.map((c) => {
        const st = pointState.get(c.id) ?? { outcome: "", runId: null };
        return {
          point_id: c.id + 40000,
          test_case_id: c.id,
          test_case_name: c.title,
          config_name: "Demo Config",
          tester: "Demo User",
          last_outcome: st.outcome,
          last_run_id: st.runId,
          last_result_id: st.runId != null ? st.runId + 100 : null, tags: "",
        };
      });
      return ok(points);
    },
    runHistory: () =>
      ok([...historyByCase.entries()].map(([test_case_id, outcomes]): CaseHistory => ({ test_case_id, outcomes }))),
    // The incremental protocol the runner speaks now: open lazily, record
    // per case as the tester advances, complete at Finish.
    startTestRun: (_o: string, _p: string, _plan: number, _name: string, pointIds: number[]) => {
      const runId = nextRunId++;
      return ok({
        run_id: runId,
        web_url: "https://example.invalid/demo-run",
        results: pointIds.map((point_id) => ({ point_id, result_id: point_id + 100 })),
        unmatched: [],
      });
    },
    recordResult: (
      _o: string,
      _p: string,
      runId: number,
      _resultId: number,
      outcome: { point_id: number; outcome: string },
    ) => {
      const caseId = outcome.point_id - 40000;
      pointState.set(caseId, { outcome: outcome.outcome.toLowerCase(), runId });
      const hist = historyByCase.get(caseId) ?? [];
      hist.unshift({ outcome: outcome.outcome, completed_date: new Date().toISOString(), run_id: runId, result_id: runId * 10, run_by: "Demo Tester" });
      historyByCase.set(caseId, hist.slice(0, 5));
      return ok([]);
    },
    finishTestRun: () => ok(null),
    getResultDetail: () => ok({ outcome: "Failed", comment: "Demo failure comment" }),
    resultFailureDetail: () => ok({ comment: "Demo: step 3 timed out waiting for the redirect.", bug_ids: [2003] }),
    resultScreenshots: () => ok([]),
    resultAttachments: () => ok([]),
    saveResultAttachment: () => err("Demo mode: downloads are disabled"),
    bugFields: () => ok({ wi_type: "Bug", fields: [] }),
    fileBug: (_o: string, _p: string, title: string) => {
      const id = nextId++;
      boardItems.push({ id, title, work_item_type: "Bug", state: "To Do", state_color: "cc293d", column: "To Do", assigned_to: "Demo User", tags: "demo", priority: 2, changed_date: new Date().toISOString(), parent: null, project: "Demo Project" });
      return ok({
        id,
        url: "https://example.invalid/demo-bug",
        screenshots_failed: 0,
        screenshots_total: 0,
      });
    },
    viewExecutionReport: () => err("Demo mode: execution reports are disabled"),

    listRepos: () => ok(demoRepos),
    listReposAll: () => ok(demoRepos),
    prOverview: () => ok(demoPrOverview),
    // Nothing is left out of the sample organization.
    prOverviewAll: () => ok({ ...demoPrOverview, coverage: { shown: 0, total: 0 } }),
    myCompletedPrs: () => ok(demoMyCompletedPrs),
    myCompletedPrsAll: () => ok(demoMyCompletedPrs),
    boardPrLinks: () => ok(demoPrLinks),
    boardPrLinksAll: () => ok(demoPrLinks),
    prWorkItems: () =>
      ok([
        {
          ...demoLinkedItem,
          url: `https://example.invalid/demo-wi/${BORROWED_WORK_ITEM}`,
        },
      ]),
    // 501 is mid-build and 502 went red, so both pills show on the default
    // view; 503 passed and is therefore ABSENT, which is what a green run
    // looks like to this endpoint - no entry rather than "succeeded".
    prBuildStates: (_o: string, _p: string, _r: string, ids: number[]) =>
      ok(
        ids
          .map((id) =>
            id === 501 || id === 504 ? { pr_id: id, state: "running" }
            : id === 502 || id === 505 ? { pr_id: id, state: "failed" }
            : null,
          )
          .filter(Boolean),
      ),
    // One unresolved thread on a file, one general thread already resolved
    // - enough to see both states and both buttons without a live org.
    prThreads: () =>
      ok([
        {
          id: 9001,
          status: "active",
          file_path: "/src/components/LoginForm.tsx",
          line: 42,
          last_updated: new Date(Date.now() - 3 * 3600_000).toISOString(),
          comments: [
            {
              id: 1, author: "Priya Raman", author_id: "demo-priya", avatar: "", edited: false,
              published: new Date(Date.now() - 4 * 3600_000).toISOString(),
              content: "This swallows the error - can we surface it instead of `catch {}`?",
            },
            {
              id: 2, author: "Sam Doyle", author_id: "demo-sam", avatar: "", edited: true,
              published: new Date(Date.now() - 3 * 3600_000).toISOString(),
              content: "Good catch. Pushing a fix that toasts the message.",
            },
          ],
        },
        {
          id: 9002,
          status: "fixed",
          file_path: "",
          line: 0,
          last_updated: new Date(Date.now() - 26 * 3600_000).toISOString(),
          comments: [
            {
              id: 3, author: "Priya Raman", author_id: "demo-priya", avatar: "", edited: false,
              published: new Date(Date.now() - 28 * 3600_000).toISOString(),
              content: "Does this need a changelog entry?",
            },
          ],
        },
      ]),
    setPrThreadStatus: (
      _o: string, _p: string, _r: string, _i: number, _t: number, status: string,
    ) => ok(status),
    repoPullRequests: () =>
      ok([
        {
          id: 503, title: "Bump dependencies", repo: "demo-web", repo_id: "demo-repo-1",
          author: "Alex Kim", source_branch: "chore/deps", target_branch: "main",
          created: "2026-07-15T08:00:00Z",
            description: "Demo description: what changed and why.", is_draft: false, has_conflicts: false,
          my_vote: 10,
          reviewers: [{ display_name: "Demo User", vote: 10 }],
          web_url: "https://example.invalid/demo-pr/503",
          status: "active", closed: "", merge_commit: "",
        },
      ]),
    // Three runs so the pipeline views have one of each kind to show: one
    // still building (newest), one green that deployed, and the failed
    // PR-validation run - including the failing step message.
    prPipeline: () =>
      ok([
        {
          id: 902, name: "demo-web", number: "2026.7.25-03", status: "inProgress",
          result: "", is_validation: false,
          started: nowMinus(6 * 60), finished: "",
          web_url: "https://example.invalid/demo-build/902",
          stages: [
            {
              name: "Build", state: "completed", result: "succeeded",
              started: nowMinus(6 * 60), finished: nowMinus(2 * 60),
              jobs: [
                {
                  name: "Build_solution", state: "completed", result: "succeeded",
                  started: nowMinus(6 * 60), finished: nowMinus(2 * 60),
                  tasks: [
                    { name: "Restore The Solution", state: "completed", result: "succeeded",
                      started: nowMinus(6 * 60), finished: nowMinus(330), issues: [], error_count: 0, warning_count: 0, log_id: 1 },
                    { name: "Build The Solution", state: "completed", result: "succeeded",
                      started: nowMinus(330), finished: nowMinus(180), issues: [], error_count: 0, warning_count: 0, log_id: 2 },
                    { name: "Run Unit Test", state: "completed", result: "succeeded",
                      started: nowMinus(180), finished: nowMinus(120), issues: [], error_count: 0, warning_count: 0, log_id: 3 },
                  ],
                },
              ],
            },
            {
              name: "Package", state: "inProgress", result: "",
              started: nowMinus(120), finished: "",
              jobs: [
                {
                  name: "Build Docker App", state: "inProgress", result: "",
                  started: nowMinus(120), finished: "",
                  tasks: [
                    { name: "Initialize job", state: "completed", result: "succeeded",
                      started: nowMinus(120), finished: nowMinus(110), issues: [], error_count: 0, warning_count: 0, log_id: 4 },
                    { name: "Build The Image", state: "inProgress", result: "",
                      started: nowMinus(110), finished: "", issues: [], error_count: 0, warning_count: 0, log_id: 5 },
                    { name: "Push The Image", state: "pending", result: "",
                      started: "", finished: "", issues: [], error_count: 0, warning_count: 0, log_id: 6 },
                  ],
                },
              ],
            },
            { name: "Deploy", state: "pending", result: "", started: "", finished: "", jobs: [] },
          ],
          deployments: [],
        },
        {
          id: 901, name: "demo-web", number: "2026.7.24-12", status: "completed",
          result: "succeeded", is_validation: false,
          started: "2026-07-24T09:00:00Z", finished: "2026-07-24T09:06:00Z",
          web_url: "https://example.invalid/demo-build/901",
          stages: [
            {
              name: "Build", state: "completed", result: "succeeded",
              started: "2026-07-24T09:00:00Z", finished: "2026-07-24T09:04:00Z",
              jobs: [
                {
                  name: "Build_solution", state: "completed", result: "succeeded",
                  started: "2026-07-24T09:00:00Z", finished: "2026-07-24T09:04:00Z",
                  tasks: [
                    { name: "Restore The Solution", state: "completed", result: "succeeded",
                      started: "2026-07-24T09:00:00Z", finished: "2026-07-24T09:00:20Z", issues: [], error_count: 0, warning_count: 0, log_id: 7 },
                    { name: "Build The Solution", state: "completed", result: "succeeded",
                      started: "2026-07-24T09:00:20Z", finished: "2026-07-24T09:03:00Z", issues: [], error_count: 0, warning_count: 0, log_id: 8 },
                    { name: "Run Unit Test", state: "completed", result: "succeeded",
                      started: "2026-07-24T09:03:00Z", finished: "2026-07-24T09:04:00Z", issues: [], error_count: 0, warning_count: 0, log_id: 9 },
                  ],
                },
              ],
            },
            {
              name: "Package", state: "completed", result: "succeeded",
              started: "2026-07-24T09:04:00Z", finished: "2026-07-24T09:06:00Z",
              jobs: [
                {
                  name: "Build Docker App", state: "completed", result: "succeeded",
                  started: "2026-07-24T09:04:00Z", finished: "2026-07-24T09:06:00Z",
                  tasks: [
                    { name: "Build The Image", state: "completed", result: "succeeded",
                      started: "2026-07-24T09:04:00Z", finished: "2026-07-24T09:05:40Z", issues: [], error_count: 0, warning_count: 0, log_id: 10 },
                    { name: "Push The Image", state: "completed", result: "succeeded",
                      started: "2026-07-24T09:05:40Z", finished: "2026-07-24T09:06:00Z", issues: [], error_count: 0, warning_count: 0, log_id: 11 },
                  ],
                },
              ],
            },
          ],
          deployments: [
            {
              release: "Release-482", environment: "QA", status: "succeeded",
              on: "2026-07-24T10:00:00Z", web_url: "https://example.invalid/demo-release/482",
            },
            {
              release: "Release-482", environment: "Production", status: "notStarted",
              on: "", web_url: "https://example.invalid/demo-release/482",
            },
          ],
        },
        {
          id: 900, name: "demo-web (Build)", number: "20260724.1", status: "completed",
          result: "failed", is_validation: true,
          started: "2026-07-24T08:00:00Z", finished: "2026-07-24T08:04:00Z",
          web_url: "https://example.invalid/demo-build/900",
          stages: [
            {
              name: "Build", state: "completed", result: "failed",
              started: "2026-07-24T08:00:00Z", finished: "2026-07-24T08:04:00Z",
              jobs: [
                {
                  name: "Build_solution", state: "completed", result: "failed",
                  started: "2026-07-24T08:00:00Z", finished: "2026-07-24T08:04:00Z",
                  tasks: [
                    { name: "Restore The Solution", state: "completed", result: "succeeded",
                      started: "2026-07-24T08:00:00Z", finished: "2026-07-24T08:00:30Z", issues: [], error_count: 0, warning_count: 0, log_id: 12 },
                    { name: "Run Unit Test", state: "completed", result: "failed",
                      started: "2026-07-24T08:00:30Z", finished: "2026-07-24T08:04:00Z",
                      issues: [
                        { kind: "error", message: "3 tests failed in PeoplesHR.PMS.Infrastructure.Tests" },
                        { kind: "warning", message: "No test results found in the Reports folder." },
                      ], error_count: 1, warning_count: 1, log_id: 99 },
                    { name: "Publish Test Results", state: "completed", result: "skipped",
                      started: "", finished: "", issues: [], error_count: 0, warning_count: 0, log_id: 13 },
                  ],
                },
              ],
            },
          ],
          deployments: [],
        },
      ]),

    fetchBoard: () =>
      ok({
        items: boardItems,
        states_by_type: boardStates,
        states_by_project: {},
        parent_projects: {},
        total: boardItems.length,
        total_capped: false,
      }),
    fetchBoardAll: () =>
      ok({
        items: boardItems,
        states_by_type: {},
        states_by_project: { "Demo Project": boardStates },
        parent_projects: { 1001: "Demo Project", 1002: "Demo Project" },
        total: boardItems.length,
        total_capped: false,
      }),
    boardAssignees: () =>
      ok(
        [...new Set(boardItems.map((i) => i.assigned_to))].map((name) => ({
          display_name: name,
          unique_name: name,
        })),
      ),
    moveBoardItem: (_o: string, _p: string, itemId: number, _t: string, column: string) => {
      const item = boardItems.find((b) => b.id === itemId);
      const state = column === "Done" ? "Done" : column;
      if (item) {
        item.column = column;
        item.state = state;
        item.changed_date = new Date().toISOString();
      }
      return ok(state);
    },
    workItemDetail: (_o: string, _p: string, id: number) => {
      // Capture mode asks for the linked item by its stand-in number.
      if (id === BORROWED_WORK_ITEM || id === CAPTURE_WORK_ITEM) {
        return ok(detailFor({ ...boardItems[2], ...demoLinkedItem, assigned_to: "Demo Tester", tags: "" }));
      }
      const item = boardItems.find((b) => b.id === id);
      return item ? ok(detailFor(item)) : err({ kind: "notFound" });
    },
    updateWorkItem: (_o: string, _p: string, id: number, patches: { reference_name: string; value: string }[]) => {
      const item = boardItems.find((b) => b.id === id);
      for (const p of patches) {
        if (!item) break;
        if (p.reference_name === "System.Title") item.title = p.value;
        if (p.reference_name === "System.State") item.state = p.value;
      }
      return ok(null);
    },
    workItemComments: (_o: string, _p: string, id: number) => ok(comments.get(id) ?? []),

    // A believably messy history: the item bounced New <-> In Progress
    // twice, which is exactly the case the state summary exists to make
    // readable. Dates are relative so the timeline's day grouping and
    // "3 days ago" labels stay sensible whenever the demo is opened.
    workItemHistory: (_o: string, _p: string, _id: number) => {
      const day = 86_400_000;
      // Days back, then a fixed hour of that day - and never in the
      // future, which adding hours to "now" would produce.
      const at = (daysAgo: number, hour = 10) => {
        const d = new Date(Date.now() - daysAgo * day);
        d.setHours(hour, 0, 0, 0);
        return new Date(Math.min(d.getTime(), Date.now() - 60_000)).toISOString();
      };
      const who = (by: string) => ({ by, avatar_url: "" });
      const rev = (
        n: number,
        by: string,
        atIso: string,
        fields: { reference_name: string; label: string; old: string; new: string }[],
        extra: Partial<{
          links_added: string[];
          links_removed: string[];
          comment_added: boolean;
        }> = {},
      ) => {
        const state = fields.find((f) => f.reference_name === "System.State");
        return {
          rev: n,
          ...who(by),
          at: atIso,
          fields,
          links_added: extra.links_added ?? [],
          links_removed: extra.links_removed ?? [],
          state_from: state?.old ?? "",
          state_to: state?.new ?? "",
          comment_added: extra.comment_added ?? false,
        };
      };
      const f = (reference_name: string, label: string, o: string, n: string) => ({
        reference_name,
        label,
        old: o,
        new: n,
      });
      // Newest first, as the real command returns.
      return ok([
        rev(9, "Avin Alwis", at(0, 9), [
          f("System.State", "State", "Resolved", "QA Ready"),
          f("System.Reason", "Reason", "Moved out of state Resolved", "Moved out of state In Progress"),
          f("Microsoft.VSTS.Scheduling.TargetDate", "Target Date", "2026-07-24T07:58:55Z", "2026-07-24T09:28:31Z"),
        ]),
        rev(8, "Avin Alwis", at(0, 8), [], { links_added: ["Related link"] }),
        rev(7, "Dilshan Kaviratne", at(1, 16), [], { links_added: ["Commit link"] }),
        rev(6, "Dilshan Kaviratne", at(1, 15), [f("System.State", "State", "In Progress", "Resolved")], {
          comment_added: true,
        }),
        rev(5, "Ishani Dasanayake", at(2, 11), [
          f("Microsoft.VSTS.Common.Priority", "Priority", "3", "2"),
          f("System.Tags", "Tags", "regression", "regression; smoke"),
        ]),
        rev(4, "Avin Alwis", at(3, 14), [
          f("Microsoft.VSTS.Scheduling.RemainingWork", "Remaining Work", "6.8", "0"),
        ]),
        rev(3, "Avin Alwis", at(4, 10), [f("System.State", "State", "New", "In Progress")]),
        rev(2, "Avin Alwis", at(6, 15), [f("System.State", "State", "In Progress", "New")]),
        rev(1, "Naveen Warnakulasuriya", at(9, 9), [
          f("System.State", "State", "", "New"),
          f("System.Title", "Title", "", "Timeline - split weight across sprints"),
          f("System.AssignedTo", "Assigned To", "", "Avin Alwis"),
        ]),
      ]);
    },
    // Comments arrive as the HTML the panel renders from markdown, the
    // way ADO stores them; the flattened `text` is the pre-HTML fallback.
    addComment: (_o: string, _p: string, id: number, text: string) => {
      const list = comments.get(id) ?? [];
      const now = new Date().toISOString();
      list.unshift({ id: Date.now(), text: text.replace(/<[^>]+>/g, ""), text_html: text, created_by: "Demo User", created_by_id: "demo", created_date: now, modified_date: now, avatar_url: "" });
      comments.set(id, list);
      return ok(null);
    },
    updateComment: (_o: string, _p: string, id: number, commentId: number, text: string) => {
      const c = (comments.get(id) ?? []).find((x) => x.id === commentId);
      if (c) {
        c.text_html = text;
        c.text = text.replace(/<[^>]+>/g, "");
        c.modified_date = new Date().toISOString();
      }
      return ok(null);
    },
    // The demo user owns every demo comment, so Edit shows on all of them.
    connectedUser: () => ok({ id: "demo", display_name: "Demo User" }),
    // One mention on the demo bug, two hours old, so the bell has one to show.
    recentMentions: () => ok(demoMentions()),
    recentMentionsAll: () => ok(demoMentions()),
    listTeamMembers: () => ok([{ display_name: "Demo User", unique_name: "demo@local" }]),
    listTeams: () => ok(["Demo Team"]),
    createWorkItem: (_o: string, _p: string, item: NewWorkItem) => {
      const id = nextId++;
      boardItems.push({ id, title: item.title, work_item_type: item.wi_type, state: "To Do", state_color: "b2b2b2", column: "To Do", assigned_to: item.assigned_to ?? "", tags: item.tags ?? "", priority: item.priority ?? 2, changed_date: new Date().toISOString(), parent: null, project: "Demo Project" });
      return ok({ id, url: "https://example.invalid/demo-wi" });
    },
    bridgeStatus: () => ok({ port: 51999, mcp_exe: "C:\\demo\\v2.exe" }),
    setBridgeContext: () => ok(null),
    watchAssignedWork: () => ok(null),
    watchAssignedWorkAll: () => ok(null),
    detectAiTools: () =>
      Promise.resolve([
        { id: "claude-code", name: "Claude Code", installed: true, registered: true },
        { id: "vscode", name: "VS Code", installed: true, registered: false },
      ]),
    registerAiTool: () => ok(null),
    unregisterAiTool: () => ok(null),
    setAdoRateLevel: () => Promise.resolve(200),
    prDeployments: () => ok([]),
    shareQueue: () => ok("tcm-share:DemoOrg/Demo Project/1001/demo-aaaa-1111"),
    fetchSharedQueue: () =>
      ok({
        pbi_id: 1002, pbi_title: "Demo - Checkout redesign",
        pbi_work_item_type: "Product Backlog Item",
        organization: "DemoOrg", project: "Demo Project",
        cases: [
          {
            update_id: null, title: "Shared - reviewer sanity check", tags: "demo; shared",
            automation_status: "Not Automated", module_value: "",
            preconditions: "A demo user exists",
            comment: "Shared by a colleague for review.",
            // The one flow reviewer notes are written FOR: a draft sent to
            // somebody else to review. Shaped the way the guide asks - what
            // the case checks in plain words, then where the requirement
            // lives - and deliberately silent about where the SET came
            // from, which the developer settled at intake.
            reviewer_notes:
              "Checks that a cycle which has already been published cannot be " +
              "copied from again, so its settings cannot be overwritten by " +
              "accident.\n\n" +
              "Spec: **Step10-ManagePerformanceCycle.md** 7.7 (AC-3)\n\n" +
              "Code: `IndexModel.CanCopyFromPreviousCycle`",
            steps: [
              { action: "Open the app", expected: "It opens" },
              { action: "Open the shared draft", expected: "The case is listed" },
            ],
          },
        ],
        warnings: [],
      }),

    // Commands added after the demo store. Unpatched, each one went to the
    // real backend, which has no sign-in in demo mode, came back
    // Unauthorized and raised "Session expired" on the screens that load
    // them (Run Tests, Suite Management, the drawer, comments, pull
    // requests). demoCoverage.test.ts fails on the next one left out.
    workItemTypeStates: () =>
      ok([
        { name: "To Do", color: "b2b2b2", category: "Proposed" },
        { name: "In Progress", color: "007acc", category: "InProgress" },
        { name: "Done", color: "339933", category: "Completed" },
      ]),
    commentImages: () => ok([]),
    prDescription: () => ok("A demo pull request - there is no description in the demo data."),
    getRunOrder: () => ok({ state: "none" as const }),
    saveRunOrder: (_o: string, _p: string, _pbi: number, cases: { id: number; group?: string | null }[]) =>
      ok({
        format: "tcm-run-order",
        version: 1,
        saved_by: auth.account,
        saved_at: new Date().toISOString(),
        cases: cases.map((c) => ({ id: c.id, group: c.group ?? null })),
      }),
    // Capture mode lists each requirement suite's cases, so Suite
    // Management has an order to show; normal sample data keeps the empty
    // answer it always gave.
    listSuiteEntries: (_o: string, _p: string, suiteId: number) => {
      const pbiId = PBI_BY_SUITE.get(suiteId);
      const cases = isCaptureMode() && pbiId != null ? (casesByPbi.get(pbiId) ?? []) : [];
      return ok(cases.map((c, i) => ({ id: c.id, sequence_number: i, entry_type: "testCase" })));
    },
    reorderSuiteCases: (_o: string, _p: string, _s: number, caseIds: number[]) => ok(caseIds),
    canCreateTestSuites: () => ok(true),
    createStaticSuite: (_o: string, _p: string, _plan: number, parent: number, name: string) =>
      ok({ id: 9000 + Math.floor(Math.random() * 1000), name, suite_type: "staticTestSuite", requirement_id: null, parent_id: parent }),
    addCasesToSuite: (_o: string, _p: string, _plan: number, _s: number, caseIds: number[]) => ok(caseIds),
    relinkTestCases: (_o: string, _p: string, ids: number[]) => ok(ids.map((id) => ({ id, moved: true, error: null }))),
    resetTestPoints: () => ok(null),
    autoRunPublish: () => ok({ status: "refused" as const, why: "Publishing is off in demo data." }),

    // Auto Test and API Templates read and write local files on a real
    // machine. In sample data they answer from the in-memory set above,
    // and anything that would open a real browser or read a picked file
    // says it is off.
    envList: () => ok(environments),
    envSave: (env: EnvInput) => {
      if (!env || typeof env !== "object" || typeof env.id !== "string") return err("Demo mode: that environment is not valid");
      const old = environments.environments.find((e) => e.id === env.id);
      const next = {
        ...env,
        test_prefix: env.test_prefix ?? old?.test_prefix ?? "AUTOTEST",
        has_default_password: old?.has_default_password ?? false,  seeder: old?.seeder ?? { pms_address: "" }, seeder_has_key: old?.seeder_has_key ?? false,
        // Rust's to change, never a save's.
        db_auto_approve: old?.db_auto_approve ?? false,
        password_expiry_query: env.password_expiry_query ?? old?.password_expiry_query ?? "",
        active_session_query: env.active_session_query ?? old?.active_session_query ?? "",
        reset_expired_passwords: old?.reset_expired_passwords ?? false,
        account_lookup: env.account_lookup ?? old?.account_lookup ?? { table: "PeoplesHR.HS_SM_USER_ACCOUNT", username_column: "USRACC_USER_ID", password_column: "USRACC_PASSWORD" },
      };
      environments = {
        ...environments,
        environments: old ? environments.environments.map((e) => (e.id === env.id ? next : e)) : [...environments.environments, next],
      };
      return ok(environments);
    },
    envRemove: (id: string) => {
      if (id === environments.active) return err("Demo mode: the active environment cannot be removed");
      environments = { ...environments, environments: environments.environments.filter((e) => e.id !== id) };
      return ok(environments);
    },
    envSetActive: (id: string) => {
      if (!environments.environments.some((e) => e.id === id)) return err("Demo mode: no such environment");
      environments = { ...environments, active: id };
      // No AI tool's real settings are touched in sample data.
      return ok({ view: environments, allow: [] });
    },
    // Kept on the sample environment; no AI tool's real settings are touched.
    setDbAutoApprove: (envId: string, on: boolean) => {
      if (envId !== environments.active) return err("Demo mode: that environment is not the active one");
      environments = {
        ...environments,
        environments: environments.environments.map((e) => (e.id === envId ? { ...e, db_auto_approve: on } : e)),
      };
      return ok([]);
    },
    envSetDefaultPassword: () => err("Demo mode: passwords are not kept in sample data"),
    envClearDefaultPassword: () => ok(null),
    envProposals: () => ok(accountProposals),
    envDismissProposals: () => {
      accountProposals = [];
      return ok(null);
    },
    envAddProposals: (picks: AccountInput[]) => {
      if (!Array.isArray(picks)) return err("Demo mode: nothing to add");
      const keys = picks.map((p) => p.key);
      // Kept without the password: sample data never holds one.
      autoRunAccounts = [
        ...autoRunAccounts.filter((a) => !keys.includes(a.key)),
        ...picks.map((p) => ({ key: p.key, label: p.label, username: p.username, password: "" })),
      ];
      accountProposals = accountProposals.filter((p) => !keys.includes(p.key));
      return ok([] as string[]);
    },
    envFillDbChange: () => ok(null),
    envFillProposalPasswords: () => err("Demo mode: sample data has no database to fill passwords from"),
    envFillAccountPasswords: () =>
      ok({ updated: 0, unchanged: autoRunAccounts.length, no_row: 0, hash_only: 0, other_database: 0 }),
    envListDbLogins: (search: string) => {
      const sample = ["hr.admin", "hr.supervisor", "payroll.clerk", "leave.approver"];
      const term = String(search ?? "").toLowerCase();
      return ok({
        logins: sample
          .filter((l) => l.includes(term))
          .map((login) => ({ login, saved: autoRunAccounts.some((a) => a.username.toLowerCase() === login) })),
        cut_short: false,
      });
    },
    envAddDbLogins: (logins: string[]) => {
      if (!Array.isArray(logins)) return err("Demo mode: nothing to add");
      const fresh = logins.filter((l) => !autoRunAccounts.some((a) => a.username.toLowerCase() === l.toLowerCase()));
      // Kept without the password: sample data never holds one.
      autoRunAccounts = [
        ...autoRunAccounts,
        ...fresh.map((l) => ({ key: l.toLowerCase(), label: l, username: l, password: "" })),
      ];
      return ok({ added: fresh.length, already_saved: logins.length - fresh.length, not_added: [] });
    },
    autoRunListAccounts: () => ok(autoRunAccounts.map((a) => ({ ...a }))),
    autoRunSaveAccounts: (accounts: Account[]) => {
      if (!Array.isArray(accounts)) return err("Demo mode: no accounts to save");
      const made: { index: number; key: string }[] = [];
      autoRunAccounts = accounts.map((a, index) => {
        const key = a.key.trim() || a.username.trim().toLowerCase().replace(/[^a-z0-9._-]+/g, "-");
        if (!a.key.trim()) made.push({ index, key });
        return { ...a, key, password: "" };
      });
      return ok({ dropped: [] as string[], made });
    },
    // The run plan the order window and the unattended window ask for: the
    // first case alone, the rest after one pause that changes a setting.
    autoRunPlan: (_o: string, _p: string, _scope: unknown, ids: number[]) => {
      const order = [...(ids ?? [])];
      if (order.length < 2) return ok({ order, phases: [order], pauses: [], counts: null, saved: true });
      return ok({
        order,
        phases: [[order[0]], order.slice(1)],
        pauses: [{ batch: 2, before_case_id: order[1], set: [["Approval workflow", "OFF"]] as [string, string][], names: [], changed_by: [] }],
        counts: null,
        saved: true,
      });
    },
    // No sign-in has been checked in the sample app.
    autoRunSignInChecks: () => ok({}),
    autoRunLoadScript: (caseId: number) => ok(scripts.get(caseId) ?? null),
    autoRunLoadScripts: (caseIds: number[]) =>
      ok((caseIds ?? []).map((id) => ({ case_id: id, script: scripts.get(id) ?? null, error: null }))),
    autoRunSaveScript: (_o: string, _p: string, script: DemoScript) => {
      if (!script || typeof script !== "object" || typeof script.case_id !== "number") return err("Demo mode: that script is not valid");
      const kept = scripts.get(script.case_id)?.suspected_defect;
      scripts.set(script.case_id, { ...script, ...(kept ? { suspected_defect: kept } : {}) });
      return ok(null);
    },
    autoRunImportScripts: () => err("Demo mode: importing scripts is off in sample data"),
    autoRunClearScripts: (caseIds: number[]) => {
      if (!Array.isArray(caseIds)) return ok(0);
      return ok(caseIds.filter((id) => scripts.delete(id)).length);
    },
    autoRunClearSuspectedDefect: (caseId: number) => {
      const script = scripts.get(caseId);
      if (script) scripts.set(caseId, { ...script, suspected_defect: null });
      return ok(null);
    },
    autoRunAgents: () => Promise.resolve(demoAgents.map((a) => ({ ...a, activity: { ...a.activity } }))),
    autoRunStopAgent: () => ok(null),
    autoRunEndAgentDiscovery: () => ok(null),
    autoRunReleaseAgent: () => ok("Demo mode: the sample assistant keeps its browser"),
    autoRunListRuns: () => Promise.resolve(autoRuns.map((r) => ({ ...r }))),
    autoRunLoadRun: (runId: string) => ok(autoRuns.find((r) => r.id === runId) ?? null),
    autoRunSaveRun: (run: LocalRun_Serialize) => {
      if (!run || typeof run !== "object" || !Array.isArray(run.cases)) return err("Demo mode: that run is not valid");
      const i = autoRuns.findIndex((r) => r.id === run.id);
      if (i >= 0) autoRuns[i] = run;
      else autoRuns.unshift(run);
      return ok(null);
    },
    autoRunClearRuns: () => ok(autoRuns.splice(0).length),
    autoRunNewId: () => Promise.resolve(`run-${Date.now()}`),
    autoRunRecordings: () =>
      ok([
        {
          id: "rec-1",
          title: "Discovery of the Leave module",
          created: "2026-11-27T09:30:00Z",
          duration_ms: 94000,
          file: "rec-1.webm",
          marks: [
            { label: "Click", at_ms: 2000 },
            { label: "Type 'Leave'", at_ms: 5500 },
            { label: "Take a picture", at_ms: 9000 },
          ],
        },
      ]),
    autoRunVideoInfo: (name: string) =>
      Promise.resolve(
        name === "rec-1.webm"
          ? { size: 3_400_000, playable: true, attachable: true }
          : name === DEMO_CASE_VIDEO
            ? { size: 2_100_000, playable: true, attachable: true }
            : null,
      ),
    autoRunVideo: async (name: string) => {
      if (name !== DEMO_CASE_VIDEO && name !== "rec-1.webm") return err("Demo mode: that video is not in the sample data");
      const bytes = new Uint8Array(await (await fetch(demoVideoUrl)).arrayBuffer());
      let bin = "";
      for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      return ok(btoa(bin));
    },
    autoRunSaveVideo: () => ok(null),
    autoRunOpenReport: () => err("Demo mode: run reports are off in sample data"),
    autoRunShot: () => ok(captureShotData()),
    autoRunCountEvidence: () => ok(false),
    autoRunLoadRecipe: () => ok(null),
    autoRunSaveRecipe: () => ok(null),
    autoRunLoadQuirks: () => ok(quirks),
    autoRunAddQuirk: (_o: string, _p: string, text: string) => {
      if (typeof text !== "string" || !text.trim()) return err("Demo mode: a note needs some text");
      quirks = [
        ...quirks,
        {
          id: `q${quirks.length + 1}`,
          text,
          by: "person",
          at: String(Date.now()),
          sources: [],
          confirmed: 0,
          last_confirmed: null,
          doubted: 0,
          status: "active",
          retired_reason: null,
          retired_at: null,
          retired_by: null,
          from: "autorun",
        },
      ];
      return ok(quirks);
    },
    autoRunEditQuirk: (_o: string, _p: string, id: string, text: string) => {
      quirks = quirks.map((q) => (q.id === id && typeof text === "string" ? { ...q, text } : q));
      return ok(quirks);
    },
    autoRunRetireQuirk: (_o: string, _p: string, id: string, reason: string | null) => {
      quirks = quirks.map((q) =>
        q.id === id ? { ...q, status: "retired", retired_reason: reason, retired_at: String(Date.now()), retired_by: "person" } : q,
      );
      return ok(quirks);
    },
    autoRunRestoreQuirk: (_o: string, _p: string, id: string) => {
      quirks = quirks.map((q) => (q.id === id ? { ...q, status: "active", retired_reason: null, retired_at: null, retired_by: null } : q));
      return ok(quirks);
    },
    autoRunDeleteQuirk: (_o: string, _p: string, id: string) => {
      quirks = quirks.filter((q) => q.id !== id);
      return ok(quirks);
    },
    autoRunLoadNav: () => ok(autoRunNav),
    autoRunSetDirectUrls: (_o: string, _p: string, allowed: boolean) => {
      autoRunNav = { ...autoRunNav, direct_urls: allowed === true };
      return ok(autoRunNav);
    },
    autoRunSetSaveWords: (_o: string, _p: string, words: string[]) => {
      if (Array.isArray(words)) autoRunNav = { ...autoRunNav, save_words: words };
      return ok(autoRunNav);
    },
    autoRunSetProtected: (_o: string, _p: string, records: unknown) => {
      if (Array.isArray(records)) autoRunNav = { ...autoRunNav, protected: records };
      return ok(autoRunNav);
    },
    autoRunRemoveModulePath: (_o: string, _p: string, area: string) => {
      autoRunNav = { ...autoRunNav, modules: autoRunNav.modules.filter((m) => m.area !== area) };
      return ok(autoRunNav);
    },
    // The Auto Test browser is real: sample data opens none. Opening "one"
    // here lets the run pane be walked through, with every action passing.
    autoRunOpenBrowser: () => ok(null),
    autoRunCloseBrowser: () => ok(null),
    autoRunReleaseBrowser: () => ok("no Auto Test browser was held, and none of the app's own browsers was open - nothing to release"),
    autoRunSignIn: (_o: string, _p: string, accountKey: string, _caseId: number) =>
      ok({ ok: true, detail: `Signed in as ${accountKey}`, used_saved_session: false, steps: [] }),
    autoRunForgetSession: () => ok(null),
    autoRunCheckPreconditions: () => ok({ blocked: null, notice: null }),
    autoRunStep: (_o: string, _p: string, _caseId: number, step: DemoScript["steps"][number], _dbReadAccess?: boolean) => {
      if (!step || typeof step !== "object" || !Array.isArray(step.actions)) return err("Demo mode: that step is not valid");
      return ok({ outcomes: step.actions.map((a) => ({ ok: true, detail: actionLine(a) })), tab: null });
    },
    autoRunReplay: async (
      _o: string,
      _p: string,
      scope: { kind: string; pbi_id?: number },
      cases: { case_id: number; title: string }[],
      account: string | null,
    ) => {
      if (!Array.isArray(cases)) return err("Demo mode: no cases to run");
      await sleep(600);
      const run = replayRun(scope.pbi_id ?? 0, cases, account);
      autoRuns.unshift(run);
      return { status: "ok" as const, data: run };
    },
    autoRunReplayCancel: () => Promise.resolve(),
    autoRunRecordStart: () => err("Demo mode: recording an area is off in sample data"),
    autoRunRecordStop: () => err("Demo mode: recording an area is off in sample data"),
    autoRunRecordCancel: () => ok(null),
    autoRunRecordingIsOpen: () => Promise.resolve(false),
    autoRunTryModulePath: () => err("Demo mode: trying an area is off in sample data"),
    autoRunRecordSignInStart: () => err("Demo mode: recording a sign-in is off in sample data"),
    autoRunRecordSignInPick: () => err("Demo mode: recording a sign-in is off in sample data"),
    autoRunRecordSignInStop: () => err("Demo mode: recording a sign-in is off in sample data"),
    autoRunRecordSignInSave: () => err("Demo mode: recording a sign-in is off in sample data"),
    testFilesList: () => ok(testFiles),
    testFilesAdd: () => err("Demo mode: adding test files is off in sample data"),
    testFilesRemove: (_o: string, _p: string, name: string) => {
      testFiles = testFiles.filter((f) => f.name !== name);
      return ok(null);
    },
    testFilesOpenFolder: () => err("Demo mode: there is no test files folder in sample data"),
    apiTemplatesOverview: () => ok({ origin: SITE, templates: apiTemplates, flows: apiFlows, flow_here: demoFlowHere() }),
    apiTemplatesRemove: (_o: string, _p: string, id: string) => {
      apiTemplates = apiTemplates.filter((t) => t.template.id !== id);
      return ok(null);
    },
    apiTemplatesRemoveFlow: (_o: string, _p: string, id: string) => {
      apiFlows = apiFlows.filter((f) => f.id !== id);
      return ok(null);
    },
    apiTemplatesOpenFlow: () => err("Demo mode: the flow page is off in sample data"),
    apiTemplatesExport: () => err("Demo mode: exporting templates is off in sample data"),
    apiTemplatesImport: () => err("Demo mode: importing templates is off in sample data"),
    apiFixturesList: () => ok(apiFixtures),
    apiFixtureRun: () => err("Demo mode: running a fixture is off in sample data"),
    apiFixtureRemove: (_o: string, _p: string, id: string) => {
      apiFixtures = apiFixtures.filter((f) => f.fixture.id !== id);
      return ok(null);
    },
    autoRunCleanupPreview: (_o: string, _p: string, environment: string, prefix: string, olderThanDays: number) =>
      ok(
        testMade.filter(
          (l) =>
            l.entry.environment === environment &&
            l.entry.name.startsWith(prefix) &&
            Date.now() - Date.parse(l.entry.created_at) >= olderThanDays * 86_400_000,
        ),
      ),
    autoRunCleanupRun: () => err("Demo mode: cleaning up is off in sample data"),
    autoRunCleanupStop: () => ok(null),
    autoRunSetupView: (_o: string, _p: string, caseId: number) => ok(caseId === 5001 ? setupView : null),

    buildLog: () =>
      ok(
        [
          "Starting: Run Unit Test",
          "==============================================================================",
          "Task         : .NET Core",
          "Determining projects to restore...",
          "Restored /home/vsts/work/1/s/src/Demo.Application.csproj (in 344 ms)",
          "##[warning]Package 'SQLitePCLRaw' 2.1.11 has a known vulnerability",
          "Test run for /home/vsts/work/1/s/Demo.Tests.dll (.NETCoreApp,Version=v10.0)",
          "Passed!  - Failed:     0, Passed:   203, Skipped:     0, Total:   203",
          "##[error]3 tests failed in PeoplesHR.PMS.Infrastructure.Tests",
          "Finishing: Run Unit Test",
        ].join(String.fromCharCode(10)),
      ),
    appLogDir: () => Promise.resolve("C:\\demo\\logs"),
    appLogs: () =>
      Promise.resolve([
        { at: "2026-07-26 09:00:01", level: "info", message: "Test Case Manager 1.11.2 started" },
        { at: "2026-07-26 09:00:04", level: "info", message: "Signed in to Azure DevOps" },
        { at: "2026-07-26 09:02:10", level: "info", message: "Submitting 3 test case(s) to DemoOrg/Demo Project PBI #1001" },
        { at: "2026-07-26 09:02:14", level: "warn", message: "Retrying after rate limit (5s)" },
        { at: "2026-07-26 09:02:20", level: "error", message: "Submit failed for 'Checkout - guest can pay': field 'Module' is required" },
        { at: "2026-07-26 09:02:21", level: "info", message: "Submit finished: 3 of 3 processed, 1 failed" },
      ]),
  };
  // Capture mode only (normal sample data is unchanged): what the AI Bridge
  // tab and a pull request's comments show in the help site's shots. The
  // database list comes from this machine otherwise - real server names and
  // logins - and the sample tools lack the fields the tab reads to say where
  // each one is registered.
  const captureOnly = {
    detectAiTools: () => Promise.resolve(CAPTURE_AI_TOOLS),
    dbDatabases: () => Promise.resolve(CAPTURE_DATABASES),
    // The server's answer about each login: the dev login can write, the
    // others can only read. A recheck answers the same.
    dbWriteVerdicts: () =>
      Promise.resolve(CAPTURE_DATABASES.map((d) => ({ id: d.id, check: captureWriteCheck(d.id) }))),
    dbCheckWrite: (id: string) => ok(captureWriteCheck(id)),
    // The open thread's reply carries a pasted screenshot.
    prThreads: () =>
      patches.prThreads().then((r) => ({
        ...r,
        data: r.data.map((t, i) =>
          i === 0
            ? { ...t, comments: t.comments.map((c, j) => (j === 1 ? { ...c, content: `${c.content}\n\n${CAPTURE_SHOT_MD}` } : c)) }
            : t,
        ),
      })),
    commentImages: (_o: string, texts: string[]) =>
      ok(texts.some((t) => t.includes(CAPTURE_SHOT_URL)) ? [{ url: CAPTURE_SHOT_URL, data: captureShotData() }] : []),
  };
  // Capture mode: every answer goes out under the neutral names, so no
  // shot shows the word the sample data is named by (see CAPTURE_NAMES).
  Object.assign(commands, isCaptureMode() ? neutralized({ ...patches, ...captureOnly }) : patches);
  muteRealSessionEvents();
}

/** Events the Rust side pushes from a REAL Azure DevOps session, which the
 * patched commands above cannot intercept. The assigned-work poller is a
 * Rust background task that keeps running against the real org if this dev
 * app was signed in before demo mode went on: without this, real work-item
 * titles would reach the bell, the Board badge and a toast - on screen, and
 * in a capture-mode shot. The pacer's "slow down" toast likewise only ever
 * comes from real traffic.
 *
 * The Assistants card likewise: a really connected assistant's labels,
 * browser names and account keys must not replace the sample rows.
 *
 * Left alone on purpose: file-watch, draft-comment, report-note and intake
 * events. They come from files and pages the person opened on this
 * machine, not from Azure DevOps, and muting them would drop their edits. */
export const MUTED_EVENTS = ["workAssigned", "slowdownRequested", "autorunAgentsChanged"] as const;

function muteRealSessionEvents() {
  const none = () => Promise.resolve(() => {});
  for (const name of MUTED_EVENTS) Object.assign(events[name], { listen: none, once: none });
}

/** The queue the help site's screenshots are taken of (capture mode only).
 * The queue is a local draft, not Azure DevOps data, so nothing above
 * supplies one, and the capture script cannot pick a file or type a case.
 * Three rows show every state the queue documents: a new case with an
 * in-app comment and reviewer notes, an update whose title differs from
 * #5002 (a diff to open), and a new case titled like #5001 (the duplicate
 * check). Both orders are set, so the Order bar shows. */
export const CAPTURE_QUEUE: TestCase[] = [
  {
    title: "Login - remember me keeps you signed in",
    steps: [
      { action: "Open the login page", expected: "The form is shown" },
      { action: "Tick Remember me and sign in", expected: "The dashboard opens" },
      { action: "Close and reopen the browser", expected: "You are still signed in" },
    ],
    tags: "smoke",
    automation_status: "Not Automated",
    module_value: "",
    preconditions: "A user account exists",
    update_id: null,
    comment: "Asked the team how long the sign-in should last.",
    reviewer_notes: "Covers the **Remember me** option on the sign-in form.",
    tester_order: 1,
    spec_order: 2,
  },
  {
    title: "Login - wrong password shows an inline error",
    steps: [
      { action: "Open the login page", expected: "The form is shown" },
      { action: "Enter a wrong password", expected: "An inline error appears" },
      { action: "Submit again with the right password", expected: "The dashboard opens" },
    ],
    tags: "regression",
    automation_status: "Not Automated",
    module_value: "",
    preconditions: "",
    update_id: 5002,
    tester_order: 2,
    spec_order: 1,
  },
  {
    title: "Login - valid credentials",
    steps: [
      { action: "Open the login page", expected: "The form is shown" },
      { action: "Enter valid credentials and submit", expected: "The dashboard opens" },
    ],
    tags: "smoke",
    automation_status: "Not Automated",
    module_value: "",
    preconditions: "",
    update_id: null,
    tester_order: 3,
    spec_order: 3,
  },
];

/** The local comments View Test Cases shows in capture mode, by case id. */
export const CAPTURE_NOTES: Record<string, string> = {
  "5002": "Check the error wording once the new copy lands.",
};

/** Remembered view choices cleared on every capture-mode boot: exact keys,
 * or (ending in ":") every key with that prefix. */
export const CAPTURE_RESET = [
  "tcm-v2-group-cases",
  "tcm-v2-group-view",
  "tcm-v2-group-manage",
  "tcm-v2-group-mode",
  "tcm-v2-group-points",
  "tcm-v2-edit-collapsed-groups",
  "tcm-v2-view-collapsed-groups",
  "tcm-v2-run-collapsed-groups",
  "tcm-v2-manage-collapsed-groups",
  "tcm-v2-queue-group",
  "tcm-v2-queue-collapsed",
  "tcm-v2-runner-pinned",
  "tcm-v2-run-order:",
  "tcm-v2-run-order-view:",
  // The AI Bridge tab and the Settings switches that change it.
  "tcm-v2-working-dir",
  "tcm-v2-ai-global-allowed",
  "tcm-v2-ai-scope",
  "tcm-v2-mcp-disabled",
  "tcm-v2-db-mcp",
  "tcm-v2-db-writes",
  // The same switches as each environment keeps them, and which one that
  // is: every boot moves the sample's own over afresh.
  "tcm-v2-mcp-disabled:",
  "tcm-v2-db-writes:",
  "tcm-v2-api-writes:",
  "tcm-v2-active-env",
  "tcm-v2-bridge-switches-per-env",
  // The board's view options and the pull request filters.
  "tcm-v2-board-swimlanes",
  "tcm-v2-board-lanes-collapsed:",
  "tcm-v2-board-open-lanes",
  "tcm-v2-board-pinned-areas:",
  "tcm-v2-hidden-cols",
  "tcm-v2-type-filter",
  "tcm-v2-this-sprint",
  "tcm-v2-pr-yours:",
  "tcm-v2-pr-status",
  // Auto Test's and API Templates' view choices.
  "tcm-v2-autorun-group",
  "tcm-v2-autorun-collapsed",
  "tcm-v2-autorun-browser",
  "tcm-v2-autorun-watch",
  "tcm-v2-autorun-retry-transient",
  "tcm-v2-autorun-run-account:",
  "tcm-v2-api-templates-view",
  "tcm-v2-api-templates-collapsed-groups",
];

/** The working repository the AI Bridge tab shows in capture mode. */
export const CAPTURE_REPO = "C:\\Projects\\customer-portal";

/** The AI tools the AI Bridge tab lists in capture mode: one registered in
 * the repository, one not yet, with a machine-wide copy left over. */
export const CAPTURE_AI_TOOLS: DetectedTool[] = [
  {
    id: "claude-code",
    name: "Claude Code",
    installed: true,
    registered_servers: ["tcm"],
    scope: "project",
    global_registered_servers: [],
    project_scope_servers: [],
  },
  {
    id: "vscode",
    name: "VS Code",
    installed: true,
    registered_servers: [],
    scope: "project",
    global_registered_servers: ["tcm"],
    project_scope_servers: [],
  },
];

/** The databases the Database Access card offers in capture mode, in
 * place of this machine's own list and logins. */
export const CAPTURE_DATABASES: DbDatabase[] = [
  {
    id: "qa",
    label: "QA - read only",
    shipped: true,
    server: "sql-qa.contoso.local",
    port: 1433,
    database: "CustomerPortal_QA",
    user: "portal_reader",
    trust_cert: false,
    has_password: true,
    customised: false,
  },
  {
    id: "dev",
    label: "Dev - dev login",
    shipped: true,
    server: "sql-dev.contoso.local",
    port: 1433,
    database: "CustomerPortal_Dev",
    user: "portal_devlogin",
    trust_cert: false,
    has_password: true,
    customised: true,
  },
];

/** What the sample server says about a sample database's login (capture mode). */
function captureWriteCheck(id: string): WriteCheck {
  const can_write = id === "dev";
  return {
    can_write,
    checked_at: Date.parse("2026-11-23T09:00:00Z"),
    reason: can_write ? "This login can create, update and delete." : "This login can only read this database.",
  };
}

/** A screenshot pasted into a pull request comment (capture mode). */
export const CAPTURE_SHOT_URL =
  "https://dev.azure.com/contoso/_apis/git/repositories/web/pullRequests/501/attachments/sign-in-error.png";
const CAPTURE_SHOT_MD = `![sign-in error](${CAPTURE_SHOT_URL})`;
const CAPTURE_SHOT_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="360" height="132" viewBox="0 0 360 132">' +
  '<rect width="360" height="132" rx="8" fill="#f8fafc" stroke="#cbd5e1"/>' +
  '<rect x="20" y="18" width="320" height="28" rx="4" fill="#fee2e2" stroke="#fca5a5"/>' +
  '<text x="32" y="37" font-family="Segoe UI, sans-serif" font-size="13" fill="#b91c1c">Something went wrong. Please try again.</text>' +
  '<rect x="20" y="58" width="320" height="22" rx="4" fill="#ffffff" stroke="#cbd5e1"/>' +
  '<rect x="20" y="88" width="320" height="22" rx="4" fill="#ffffff" stroke="#cbd5e1"/>' +
  '<rect x="260" y="116" width="80" height="10" rx="3" fill="#15803d"/>' +
  "</svg>";
/** The screenshot as the data: URI `commentImages` answers with. */
function captureShotData(): string {
  return `data:image/svg+xml;base64,${btoa(CAPTURE_SHOT_SVG)}`;
}

/** Capture mode: every boot of the main window starts from the same scene -
 * the sample org, project and first PBI selected, the test-case screens
 * (not Work Manager) in front, and that PBI's queue set to CAPTURE_QUEUE.
 * Each shot's route begins with a reload, so a route that clears the PBI,
 * switches to Work Manager or uploads the queue cannot leave the next shot
 * somewhere else. The runner window boots this same bundle mid-route and
 * is left alone. The capture script puts the person's storage back when it
 * finishes, so these keys go with it. */
export function seedCaptureScene() {
  if (!isCaptureMode() || window.location.hash.startsWith("#runner")) return;
  try {
    // Under the capture names, the same ones listOrgs/listProjects/searchPbis
    // answer with, so the context bar's lists hold the selected values.
    const pbis = neutralValue(PBIS);
    localStorage.setItem(
      PREFS_KEY,
      JSON.stringify({ org: CAPTURE_ORG, project: CAPTURE_PROJECT, section: "manual", pbi: pbis[0], workMode: false }),
    );
    localStorage.setItem(`tcm-v2-recent-pbis:${CAPTURE_ORG}/${CAPTURE_PROJECT}`, JSON.stringify(pbis));
    localStorage.setItem(`tcm-v2-draft:${CAPTURE_ORG}/${PBIS[0].id}`, JSON.stringify(CAPTURE_QUEUE));
    // One local comment, so View Test Cases has a Comment chip to show.
    localStorage.setItem(`tcm-v2-case-notes:${CAPTURE_ORG}`, JSON.stringify(CAPTURE_NOTES));
    // A working repository with its AI tools on, and the dev database
    // chosen, so the AI Bridge tab shows every card.
    localStorage.setItem("tcm-v2-repositories", JSON.stringify([{ path: CAPTURE_REPO, enabled: true }]));
    localStorage.setItem("tcm-v2-current-repo", CAPTURE_REPO);
    localStorage.setItem("tcm-v2-db-selected", "dev");
    // API templates switched on, so the API Templates tab says so.
    localStorage.setItem("tcm-v2-api-writes", "1");
    // One repository's pull requests tracked beside your own (the sample
    // repository's id, as the capture names answer it).
    localStorage.setItem(`tcm-v2-pr-repos:${CAPTURE_ORG}/${CAPTURE_PROJECT}`, JSON.stringify([neutralName("demo-repo-1")]));
    // View choices a shot can switch on (grouping, folded groups, a run
    // order, the runner's pin) are remembered across boots; each shot
    // starts from the defaults instead of what the shot before it chose.
    for (const key of Object.keys(localStorage)) {
      if (CAPTURE_RESET.some((k) => (k.endsWith(":") ? key.startsWith(k) : key === k))) localStorage.removeItem(key);
    }
  } catch {
    // storage unavailable
  }
}

/** Called from main.tsx (DEV only) before the app renders. */
export function maybeEnableDemoMode() {
  if (!isDemoMode()) return;
  applyPatches();
  seedCaptureScene();
}
