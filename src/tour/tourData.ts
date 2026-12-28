/**
 * The sample organisation the guided tour shows. Small on purpose: enough
 * for the screens the tour visits to look alive, and nothing more. It is
 * never written anywhere and never leaves the tour.
 */
import type {
  BoardData,
  BridgeStatus,
  CaseHistory,
  ConnectedUser,
  DbDatabase,
  DetectedTool,
  EnsuredSuite,
  Mention,
  Org,
  PbiHit,
  PlanWithSuites,
  PrOverview,
  Project,
  Step,
  SuiteEntry,
  TestCase,
  TestCaseFull_Serialize,
  TestCaseSummary,
  TestPoint,
} from "../bindings";

export const TOUR_ORG = "Northwind";
export const TOUR_PROJECT = "Website";
export const TOUR_REPO_PATH = "C:\\Work\\website";

export const TOUR_ORGS: Org[] = [{ name: TOUR_ORG, url: "https://example.invalid/northwind" }];
export const TOUR_PROJECTS: Project[] = [{ id: "tour-website", name: TOUR_PROJECT }];

export const TOUR_PBI: PbiHit = {
  id: 4821,
  title: "Guest checkout",
  work_item_type: "Product Backlog Item",
  project: TOUR_PROJECT,
};

const steps = (...pairs: [string, string][]): Step[] =>
  pairs.map(([action, expected]) => ({ action, expected }));

export const TOUR_CASES: TestCaseFull_Serialize[] = [
  {
    id: 90101,
    title: "Guest checkout - a guest can pay by card",
    tags: "Checkout; Regression",
    automation_status: "Not Automated",
    steps: steps(
      ["Add a product to the basket.", "The basket shows one item."],
      ["Choose Check out as guest.", "The delivery details form opens."],
      ["Enter a card and confirm the order.", "The order confirmation appears."],
    ),
    step_ids: ["2", "3", "4"],
    steps_xml: "",
    attachments_read: true,
    priority: 2,
    module_value: "Checkout",
    preconditions: "A product is in stock and nobody is signed in.",
  },
  {
    id: 90102,
    title: "Guest checkout - the delivery address is required",
    tags: "Checkout; Regression",
    automation_status: "Not Automated",
    steps: steps(
      ["Leave the delivery address empty.", "The address box is empty."],
      ["Choose Continue.", "The form asks for a delivery address."],
    ),
    step_ids: ["2", "3"],
    steps_xml: "",
    attachments_read: true,
    priority: 2,
    module_value: "Checkout",
    preconditions: "A product is in the basket.",
  },
  {
    id: 90103,
    title: "Guest checkout - a declined card keeps the basket",
    tags: "Checkout; Payments",
    automation_status: "Planned",
    steps: steps(
      ["Pay with a card that will be declined.", "A message explains the payment failed."],
      ["Open the basket.", "The basket still holds the same item."],
    ),
    step_ids: ["2", "3"],
    steps_xml: "",
    attachments_read: true,
    priority: 2,
    module_value: "Checkout",
    preconditions: "A product is in the basket.",
  },
  {
    id: 90104,
    title: "Guest checkout - the order confirmation is emailed",
    tags: "Checkout",
    automation_status: "Not Automated",
    steps: steps(
      ["Complete an order as a guest.", "The order confirmation appears."],
      ["Open the guest's inbox.", "A confirmation email has arrived."],
    ),
    step_ids: ["2", "3"],
    steps_xml: "",
    attachments_read: true,
    priority: 2,
    module_value: "Checkout",
    preconditions: "A guest email address is available.",
  },
];

/**
 * The batch waiting to be sent, for the tour's Manual Entry stop.
 *
 * Every other area the tour shows is fed by a command, and the tour stands
 * those in - but the queue comes off a saved draft, which is empty for
 * everyone on their first run. Without this the stop ringed a box with
 * nothing in it. One of them updates an existing case, so the main button
 * has both halves of its "create N · update N" wording to say.
 */
export const TOUR_QUEUE: TestCase[] = [
  {
    title: "Guest checkout - the basket survives a sign-in",
    tags: "Checkout; Regression",
    automation_status: "Not Automated",
    steps: steps(
      ["Add a product to the basket as a guest.", "The basket shows one item."],
      ["Sign in from the checkout page.", "The basket still holds the same item."],
    ),
    module_value: "Checkout",
    preconditions: "A product is in stock.",
    update_id: null,
  },
  {
    title: "Guest checkout - the total includes delivery",
    tags: "Checkout",
    automation_status: "Not Automated",
    steps: steps(
      ["Choose a delivery option.", "The delivery cost is shown."],
      ["Read the order total.", "The total covers the basket and the delivery."],
    ),
    module_value: "Checkout",
    preconditions: "A product is in the basket.",
    update_id: null,
  },
  {
    title: "Guest checkout - the delivery address is required",
    tags: "Checkout; Regression",
    automation_status: "Not Automated",
    steps: steps(
      ["Leave the delivery address empty.", "The address box is empty."],
      ["Choose Continue.", "The form asks for a delivery address."],
      ["Fill the address in and choose Continue.", "The payment page opens."],
    ),
    module_value: "Checkout",
    preconditions: "A product is in the basket.",
    update_id: TOUR_CASES[1].id,
  },
];

export const TOUR_CASE_SUMMARIES: TestCaseSummary[] = TOUR_CASES.map(
  ({ id, title, tags, automation_status }) => ({ id, title, tags, automation_status }),
);

export const TOUR_SUITE: EnsuredSuite = {
  plan_id: 7001,
  plan_name: "Website - 2026 R1",
  suite_id: 7042,
  created_plan: false,
};

export const TOUR_POINTS: TestPoint[] = TOUR_CASES.map((c, i) => ({
  point_id: 8100 + i,
  test_case_id: c.id,
  test_case_name: c.title,
  config_name: "Windows / Edge",
  tester: "Sam Taylor",
  last_outcome: ["Passed", "Failed", "Passed", "None"][i],
  last_run_id: null,
  last_result_id: null,
  tags: "",
}));

/** A suite's contents, for Suite Management: the sample cases in the order
 * Azure DevOps would hand them back. Sequence numbers start at 1 the way a
 * real suite's do. */
export const TOUR_SUITE_ENTRIES: SuiteEntry[] = TOUR_CASES.map((c, i) => ({
  id: c.id,
  sequence_number: i + 1,
  entry_type: "testCase",
}));

export const TOUR_PLANS: PlanWithSuites[] = [
  {
    plan: { id: 7001, name: "Website - 2026 R1", area_path: "Website", root_suite_id: 7002 },
    suites: [
      {
        id: 7010,
        name: "Checkout",
        suite_type: "StaticTestSuite",
        requirement_id: null,
        parent_id: null,
      },
      {
        id: 7042,
        name: "Guest checkout",
        suite_type: "RequirementTestSuite",
        requirement_id: TOUR_PBI.id,
        parent_id: 7010,
      },
      {
        id: 7011,
        name: "Sign in",
        suite_type: "StaticTestSuite",
        requirement_id: null,
        parent_id: null,
      },
    ],
  },
];

export const TOUR_HISTORY: CaseHistory[] = [];

const st = (name: string, color: string, category: string) => ({ name, color, category });

export const TOUR_BOARD: BoardData = {
  items: [
    { id: 4821, title: "Guest checkout", work_item_type: "Product Backlog Item", state: "Committed", state_color: "007acc", column: "In Progress", assigned_to: "Sam Taylor", tags: "Checkout", priority: 2, changed_date: "2026-08-28T09:15:00Z", parent: null, project: TOUR_PROJECT },
    { id: 4822, title: "The basket keeps items for 30 days", work_item_type: "Product Backlog Item", state: "New", state_color: "b2b2b2", column: "To Do", assigned_to: "Sam Taylor", tags: "Basket", priority: 2, changed_date: "2026-08-27T11:02:00Z", parent: null, project: TOUR_PROJECT },
    { id: 4830, title: "Write the checkout test cases", work_item_type: "Task", state: "In Progress", state_color: "007acc", column: "In Progress", assigned_to: "Sam Taylor", tags: "", priority: 1, changed_date: "2026-08-28T14:40:00Z", parent: { id: 4821, title: "Guest checkout", work_item_type: "Product Backlog Item" }, project: TOUR_PROJECT },
    { id: 4831, title: "Card errors show the wrong message", work_item_type: "Bug", state: "New", state_color: "cc293d", column: "To Do", assigned_to: "Sam Taylor", tags: "Payments", priority: 1, changed_date: "2026-08-26T08:20:00Z", parent: { id: 4821, title: "Guest checkout", work_item_type: "Product Backlog Item" }, project: TOUR_PROJECT },
    { id: 4805, title: "Sign-in remembers me", work_item_type: "Product Backlog Item", state: "Done", state_color: "339947", column: "Done", assigned_to: "Sam Taylor", tags: "Sign in", priority: 3, changed_date: "2026-08-21T16:05:00Z", parent: null, project: TOUR_PROJECT },
  ],
  states_by_type: {
    "Product Backlog Item": [
      st("New", "b2b2b2", "Proposed"),
      st("Committed", "007acc", "InProgress"),
      st("Done", "339947", "Completed"),
    ],
    Task: [
      st("To Do", "b2b2b2", "Proposed"),
      st("In Progress", "007acc", "InProgress"),
      st("Done", "339947", "Completed"),
    ],
    Bug: [
      st("New", "cc293d", "Proposed"),
      st("Active", "007acc", "InProgress"),
      st("Closed", "339947", "Completed"),
    ],
  },
  states_by_project: {},
  parent_projects: {},
  total: 5,
  total_capped: false,
};

/** The same board as the organization-wide board answers it: no type-wide
 * states, every project's filed under its own name. */
export const TOUR_BOARD_ALL: BoardData = {
  ...TOUR_BOARD,
  states_by_type: {},
  states_by_project: { [TOUR_PROJECT]: TOUR_BOARD.states_by_type },
};

export const TOUR_PR_OVERVIEW: PrOverview = { awaiting: [], mine: [] };

// Identity for the mention scan's "is this me" check, and the mentions
// list itself - empty, since the sample user has nothing waiting.
export const TOUR_CONNECTED_USER: ConnectedUser = { id: "tour-user", display_name: "Sam Taylor" };
export const TOUR_MENTIONS: Mention[] = [];

export const TOUR_TOOLS: DetectedTool[] = [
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
    global_registered_servers: [],
    project_scope_servers: [],
  },
  {
    id: "cursor",
    name: "Cursor",
    installed: true,
    registered_servers: [],
    scope: "project",
    global_registered_servers: [],
    project_scope_servers: [],
  },
];

export const TOUR_DATABASES: DbDatabase[] = [
  {
    id: "sample-read",
    label: "Sample - read only",
    shipped: true,
    server: "sample",
    port: null,
    database: "Northwind",
    user: "reader",
    trust_cert: true,
    has_password: true,
    customised: false,
  },
];

export const TOUR_BRIDGE: BridgeStatus = {
  port: 51999,
  mcp_exe: "C:\\Program Files\\Test Case Manager\\app.exe",
};
