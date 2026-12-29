// An Area board holds only its newest items, so a chosen person's items are
// asked for by name, everyone is listed, and the board says what it left out.
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { resetCacheForTests } from "../../src/lib/cache";
import WorkBoard from "../../src/screens/WorkBoard";

afterEach(() => {
  clearMocks();
  localStorage.clear();
  resetCacheForTests();
});

const states = [
  { name: "To Do", color: "b2b2b2", category: "Proposed" },
  { name: "In Progress", color: "007acc", category: "InProgress" },
  { name: "Done", color: "339933", category: "Completed" },
];

function card(id: number, title: string, assigned_to: string) {
  return {
    id, title, work_item_type: "Task", state: "To Do", state_color: "b2b2b2", column: "To Do",
    assigned_to, tags: "", priority: 2, changed_date: new Date().toISOString(), parent: null,
    project: "HRM",
  };
}

function boardOf(items: ReturnType<typeof card>[], total = items.length, capped = false) {
  return {
    items,
    states_by_type: { Task: states },
    states_by_project: { HRM: { Task: states } },
    parent_projects: {},
    total,
    total_capped: capped,
  };
}

const newest = boardOf([card(1, "Newest work", "Avin")], 3240);
const lees = boardOf([card(900, "Old work", "Lee Gone")]);
const people = [
  { display_name: "", unique_name: "" },
  { display_name: "Avin", unique_name: "avin@x.com" },
  { display_name: "Lee Gone", unique_name: "lee@x.com" },
  { display_name: "Sam", unique_name: "sam1@x.com" },
  { display_name: "Sam", unique_name: "sam2@x.com" },
];

type Call = { cmd: string; args: Record<string, unknown> };
type Answer = (args: Record<string, unknown>) => unknown;

/** Answers the board (by whether assignees were sent) and the people list. */
function mockBoards({
  base = newest as unknown,
  person = (() => lees) as Answer,
  assignees = (() => people) as Answer,
  other = (() => undefined) as (cmd: string, args: Record<string, unknown>) => unknown,
} = {}) {
  const calls: Call[] = [];
  mockIPC((cmd, raw) => {
    const args = (raw ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    const answered = other(cmd, args);
    if (answered !== undefined) return answered;
    if (cmd === "fetch_board" || cmd === "fetch_board_all")
      return (args.assignees as string[]).length ? person(args) : base;
    if (cmd === "board_assignees") return assignees(args);
    if (cmd === "classification_paths") return ["HRM\\Gamma", "HRM\\Delta"];
    if (cmd === "classification_paths_all")
      return { paths: ["HRM\\Gamma"], coverage: { shown: 1, total: 1 } };
    if (cmd === "board_pr_links" || cmd === "board_pr_links_all") return [];
    if (cmd === "move_board_item") return "In Progress";
  });
  return calls;
}

const boardCalls = (calls: Call[]) => calls.filter((c) => c.cmd.startsWith("fetch_board"));
const personCalls = (calls: Call[]) =>
  boardCalls(calls).filter((c) => (c.args.assignees as string[]).length > 0);

async function openArea(allProjects = false) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <WorkBoard org="acme" project="HRM" allProjects={allProjects} homeProject="HRM" />
    </QueryClientProvider>,
  );
  await screen.findByTestId("col-To Do");
  fireEvent.click(screen.getByLabelText("Board scope"));
  fireEvent.click(await screen.findByText("Area: HRM\\Gamma"));
  // The area's board is up: the Filters panel now offers Assignee.
  openFilters();
  await screen.findByRole("group", { name: "Assignee" });
  openFilters();
}

const filtersButton = () => screen.getByRole("button", { name: /^Filters/ });
const openFilters = () => fireEvent.click(filtersButton());

const optionFor = (name: string) => screen.getByRole("checkbox", { name });

async function pick(name: string) {
  if (filtersButton().getAttribute("aria-expanded") !== "true") openFilters();
  await vi.waitFor(() => expect(optionFor(name)).toBeDefined());
  fireEvent.click(optionFor(name));
}

const NOTICE =
  "Showing the 1 most recently changed of 3,240 items. Search looks only at these. Pick an assignee to see all of theirs.";

test("a partial board says so and lists people with no card on it", async () => {
  mockBoards();
  await openArea();
  expect(await screen.findByText(NOTICE)).toBeInTheDocument();
  openFilters();
  await vi.waitFor(() => expect(optionFor("Lee Gone")).toBeDefined());
  // One option per display name.
  expect(screen.getAllByRole("checkbox", { name: "Sam" })).toHaveLength(1);
});

test("choosing a person asks for their items by unique name and shows them", async () => {
  const calls = mockBoards();
  await openArea();
  await pick("Lee Gone");
  expect(await screen.findByText("Old work")).toBeInTheDocument();
  expect(screen.queryByText("Newest work")).not.toBeInTheDocument();
  expect(personCalls(calls).pop()!.args.assignees).toEqual(["lee@x.com"]);
  expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
});

test("one name shared by two people asks for both; unassigned sends an empty name", async () => {
  const calls = mockBoards();
  await openArea();
  await pick("Sam");
  await vi.waitFor(() =>
    expect(personCalls(calls).pop()!.args.assignees).toEqual(["sam1@x.com", "sam2@x.com"]),
  );
  fireEvent.click(optionFor("Sam"));
  await pick("Unassigned");
  await vi.waitFor(() => expect(personCalls(calls).pop()!.args.assignees).toEqual([""]));
});

test("a complete board filters in memory: no second request, no list, no notice", async () => {
  const calls = mockBoards({
    base: boardOf([card(1, "Newest work", "Avin"), card(2, "Kim's task", "Kim")]),
  });
  await openArea();
  await screen.findByText("Kim's task");
  await pick("Kim");
  expect(screen.queryByText("Newest work")).not.toBeInTheDocument();
  expect(screen.getByText("Kim's task")).toBeInTheDocument();
  expect(personCalls(calls)).toHaveLength(0);
  expect(calls.some((c) => c.cmd === "board_assignees")).toBe(false);
  expect(screen.queryByText(/most recently changed/)).not.toBeInTheDocument();
});

test("a failed read of a person's items shows the error and none of the newest", async () => {
  mockBoards({
    person: () => {
      throw { kind: "Http", detail: { status: 500, body: "no luck" } };
    },
  });
  await openArea();
  await screen.findByText("Newest work");
  await pick("Avin");
  expect(await screen.findByText(/no luck/)).toBeInTheDocument();
  expect(screen.queryByText("Newest work")).not.toBeInTheDocument();
  expect(screen.queryByTestId("col-To Do")).not.toBeInTheDocument();
});

test("while a person's items load the board is a skeleton, never the newest filtered", async () => {
  mockBoards({ person: () => new Promise(() => {}) });
  await openArea();
  await screen.findByText("Newest work");
  await pick("Avin");
  expect(screen.queryByText("Newest work")).not.toBeInTheDocument();
  expect(screen.queryByTestId("col-To Do")).not.toBeInTheDocument();
});

test("without the list of people the loaded names are offered, and it says why", async () => {
  mockBoards({
    assignees: () => {
      throw { kind: "Http", detail: { status: 500, body: "no list" } };
    },
  });
  await openArea();
  expect(
    await screen.findByText(
      "Could not list everyone in this area, so only the people on these cards are offered. Press Refresh to try again.",
    ),
  ).toBeInTheDocument();
  openFilters();
  expect(optionFor("Avin")).toBeDefined();
});

test("a person's own capped list says so", async () => {
  mockBoards({ person: () => boardOf([card(900, "Old work", "Lee Gone")], 19999, true) });
  await openArea();
  await pick("Lee Gone");
  expect(
    await screen.findByText(
      "Showing the 1 most recently changed of more than 19,999 items. Search looks only at these.",
    ),
  ).toBeInTheDocument();
});

test("a move on a person's board updates that board", async () => {
  const calls = mockBoards();
  await openArea();
  await pick("Lee Gone");
  const title = await screen.findByText("Old work");
  fireEvent.dragStart(title.closest("[draggable]")!);
  const target = screen.getByTestId("col-In Progress");
  fireEvent.drop(target);
  const moved = (await within(target).findByText("Old work")).closest("[draggable]") as HTMLElement;
  expect(await within(moved).findByText("In Progress")).toBeInTheDocument();
  expect(calls.find((c) => c.cmd === "move_board_item")!.args).toMatchObject({ itemId: 900 });
});

const many = boardOf(Array.from({ length: 250 }, (_, i) => card(i + 1, `Task ${i + 1}`, "Avin")));
const drawn = () => screen.getByTestId("col-To Do").querySelectorAll("[draggable]").length;

test("a column draws 100 cards at a time, counts them all, and starts over on a filter", async () => {
  mockBoards({ base: many });
  await openArea();
  await screen.findByText("Task 1");
  expect(drawn()).toBe(100);
  expect(screen.getByTestId("col-rule-To Do")).toHaveTextContent("250");
  fireEvent.click(screen.getByRole("button", { name: "Show 100 more" }));
  expect(drawn()).toBe(200);
  fireEvent.click(screen.getByRole("button", { name: "Show 50 more" }));
  expect(drawn()).toBe(250);
  expect(screen.queryByRole("button", { name: /Show \d+ more/ })).not.toBeInTheDocument();

  fireEvent.change(screen.getByLabelText("Filter items"), { target: { value: "Task" } });
  expect(drawn()).toBe(100);
});

test("the every-project board does the same", async () => {
  const calls = mockBoards();
  await openArea(true);
  expect(await screen.findByText(NOTICE)).toBeInTheDocument();
  await pick("Lee Gone");
  expect(await screen.findByText("Old work")).toBeInTheDocument();
  expect(personCalls(calls).pop()).toMatchObject({
    cmd: "fetch_board_all",
    args: { assignees: ["lee@x.com"] },
  });
  expect(calls.find((c) => c.cmd === "board_assignees")!.args).toEqual({
    organization: "acme",
    project: null,
    area: "HRM\\Gamma",
    currentSprint: false,
  });
});

/** A promise a test settles itself. */
function deferred<T = unknown>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const settle = () => new Promise((r) => setTimeout(r, 20));
const refresh = () => screen.getByRole("button", { name: "Refresh work items" });
const listCalls = (calls: Call[]) => calls.filter((c) => c.cmd === "board_assignees").length;
const inColumn = (col: string, title: string) =>
  within(screen.getByTestId(`col-${col}`)).queryByText(title);

function drag(title: string, column: string) {
  fireEvent.dragStart(screen.getByText(title).closest("[draggable]")!);
  fireEvent.drop(screen.getByTestId(`col-${column}`));
}

test("removed items are not drawn or counted in a lane, and the board says how many", async () => {
  localStorage.setItem("tcm-v2-board-swimlanes", "on");
  const gone = (id: number) => ({ ...card(id, `Gone ${id}`, "Avin"), column: null as unknown as string });
  mockBoards({
    base: boardOf([card(1, "Newest work", "Avin"), gone(2), gone(3)]),
  });
  await openArea();
  expect(await screen.findByText("2 removed items are not shown.")).toBeInTheDocument();
  expect(screen.getByText("1 card")).toBeInTheDocument();
  expect(screen.queryByText("Gone 2")).not.toBeInTheDocument();
});

test("a board of only removed items says so instead of showing nothing", async () => {
  mockBoards({ base: boardOf([{ ...card(2, "Gone", "Avin"), column: null as unknown as string }]) });
  await openArea();
  fireEvent.click(screen.getByRole("switch", { name: "Swimlanes" }));
  expect(await screen.findByText("1 removed item is not shown.")).toBeInTheDocument();
  expect(screen.queryByText("No cards match these filters.")).not.toBeInTheDocument();
});

test("while everyone is being listed the board says so and Refresh spins", async () => {
  const list = deferred();
  mockBoards({ assignees: () => list.promise });
  await openArea();
  expect(await screen.findByText("Still listing everyone in this area")).toHaveAttribute("role", "status");
  expect(refresh().querySelector("[data-spinning]")).not.toBeNull();
  list.resolve(people);
  await vi.waitFor(() =>
    expect(screen.queryByText("Still listing everyone in this area")).not.toBeInTheDocument(),
  );
});

test("Refresh reads the list of people again", async () => {
  const calls = mockBoards();
  await openArea();
  await vi.waitFor(() => expect(listCalls(calls)).toBe(1));
  await settle();
  fireEvent.click(refresh());
  await vi.waitFor(() => expect(listCalls(calls)).toBe(2));
});

test("a capped board says which items the assignee list covers", async () => {
  mockBoards({ base: boardOf([card(1, "Newest work", "Avin")], 19999, true) });
  await openArea();
  expect(
    await screen.findByText("The assignee list covers only the 19,999 most recently changed items."),
  ).toBeInTheDocument();
});

test("a chosen person's board says how many items it found", async () => {
  const theirs = boardOf(Array.from({ length: 312 }, (_, i) => card(i + 1, `T${i}`, "Lee Gone")));
  mockBoards({ person: () => theirs });
  await openArea();
  await pick("Lee Gone");
  expect(await screen.findByText("312 items for Lee Gone")).toBeInTheDocument();
});

test("a listed person with no items is reported as a mismatch, not as having nothing", async () => {
  mockBoards({ person: () => boardOf([]) });
  await openArea();
  await pick("Lee Gone");
  expect(
    await screen.findByText(
      "Azure DevOps returned no items for Lee Gone although the area lists them. Press Refresh.",
    ),
  ).toBeInTheDocument();
  expect(screen.queryByText(/Nothing assigned to/)).not.toBeInTheDocument();
});

test("the empty messages name the sprint when This sprint is on", async () => {
  localStorage.setItem("tcm-v2-this-sprint", "on");
  mockBoards({ base: boardOf([]) });
  await openArea();
  expect(await screen.findByText("Nothing under the HRM\\Gamma area in this sprint yet.")).toBeInTheDocument();
});

test("the list arriving after a pick keeps the cards; another name does not", async () => {
  const list = deferred();
  const calls = mockBoards({
    assignees: () => list.promise,
    person: (args) => {
      const names = args.assignees as string[];
      return names.length === 1 && names[0] === "Avin"
        ? boardOf([card(5, "Avin's item", "Avin")])
        : new Promise(() => {});
    },
  });
  await openArea();
  await screen.findByText("Newest work");
  await pick("Avin");
  await screen.findByText("Avin's item");
  list.resolve(people);
  await vi.waitFor(() => expect(personCalls(calls).pop()!.args.assignees).toEqual(["avin@x.com"]));
  expect(screen.getByText("Avin's item")).toBeInTheDocument();
  await pick("Lee Gone");
  expect(screen.queryByText("Avin's item")).not.toBeInTheDocument();
  expect(screen.queryByTestId("col-To Do")).not.toBeInTheDocument();
});

test("a fetch during a move that answers first does not put the card back", async () => {
  const moving = deferred();
  const calls = mockBoards({ other: (cmd) => (cmd === "move_board_item" ? moving.promise : undefined) });
  await openArea();
  await pick("Lee Gone");
  await screen.findByText("Old work");
  drag("Old work", "In Progress");
  await vi.waitFor(() => expect(inColumn("In Progress", "Old work")).not.toBeNull());
  const before = personCalls(calls).length;
  fireEvent.click(refresh());
  // The server has not applied the move yet: the answer puts it back.
  await vi.waitFor(() => expect(inColumn("To Do", "Old work")).not.toBeNull());
  expect(personCalls(calls).length).toBeGreaterThan(before);
  moving.resolve("In Progress");
  await vi.waitFor(() => expect(inColumn("In Progress", "Old work")).not.toBeNull());
});

test("a stale fetch still running when a move ends is read again", async () => {
  const moving = deferred();
  const stale = deferred();
  let reads = 0;
  const moved = boardOf([{ ...card(900, "Old work", "Lee Gone"), column: "In Progress", state: "In Progress" }]);
  mockBoards({
    person: () => (++reads === 1 ? lees : reads === 2 ? stale.promise : moved),
    other: (cmd) => (cmd === "move_board_item" ? moving.promise : undefined),
  });
  await openArea();
  await pick("Lee Gone");
  await screen.findByText("Old work");
  drag("Old work", "In Progress");
  await vi.waitFor(() => expect(inColumn("In Progress", "Old work")).not.toBeNull());
  fireEvent.click(refresh());
  await vi.waitFor(() => expect(reads).toBe(2));
  moving.resolve("In Progress");
  await vi.waitFor(() => expect(reads).toBe(3));
  stale.resolve(lees);
  await settle();
  expect(inColumn("In Progress", "Old work")).not.toBeNull();
});

test("a failed move on a person's board puts the card back", async () => {
  let reads = 0;
  mockBoards({
    // The re-read after the failure never answers: the roll-back alone shows.
    person: () => (++reads === 1 ? lees : new Promise(() => {})),
    other: (cmd) => {
      if (cmd === "move_board_item")
        return Promise.reject({ kind: "Http", detail: { status: 400, body: "not allowed" } });
      return undefined;
    },
  });
  await openArea();
  await pick("Lee Gone");
  await screen.findByText("Old work");
  drag("Old work", "In Progress");
  await vi.waitFor(() => expect(reads).toBe(2));
  expect(inColumn("To Do", "Old work")).not.toBeNull();
  expect(inColumn("In Progress", "Old work")).toBeNull();
});

test("a drawer save reads both boards again, and not the list of people", async () => {
  const detail = {
    id: 900, title: "Old work", work_item_type: "Task", state: "To Do", assigned_to: "Lee Gone",
    assigned_to_unique: "lee@x.com", activity: "", tags: "", area_path: "P", iteration_path: "P\\S1",
    remaining_work: null, completed_work: null, original_estimate: null, start_date: "",
    target_date: "", description_text: "", description_html: "",
    description_field: "System.Description", extra_pages: [], extra_pages_error: null,
    inline_images: [],
  };
  const calls = mockBoards({
    other: (cmd) => {
      if (cmd === "work_item_detail") return detail;
      if (cmd === "list_team_members" || cmd === "activity_values" || cmd === "work_item_comments") return [];
      if (cmd === "update_work_item") return null;
      return undefined;
    },
  });
  await openArea();
  await pick("Lee Gone");
  fireEvent.click(await screen.findByText("Old work"));
  fireEvent.change(await screen.findByLabelText(/Title/), { target: { value: "New title" } });
  await settle();
  const people_ = personCalls(calls).length;
  const whole = boardCalls(calls).length - people_;
  fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
  await vi.waitFor(() => {
    expect(personCalls(calls).length).toBeGreaterThan(people_);
    expect(boardCalls(calls).length - personCalls(calls).length).toBeGreaterThan(whole);
  });
  expect(listCalls(calls)).toBe(1);
});

test("a sprint change while a person's items load never shows the earlier answer", async () => {
  const first = deferred();
  mockBoards({ person: (args) => (args.currentSprint ? new Promise(() => {}) : first.promise) });
  await openArea();
  await screen.findByText("Newest work");
  await pick("Lee Gone");
  fireEvent.click(screen.getByRole("switch", { name: "This sprint" }));
  first.resolve(lees);
  await settle();
  expect(screen.queryByText("Old work")).not.toBeInTheDocument();
  expect(screen.queryByTestId("col-To Do")).not.toBeInTheDocument();
});

test("a scope change while a person's items load never shows the earlier answer", async () => {
  const first = deferred();
  mockBoards({
    person: (args) => (args.area === "HRM\\Gamma" ? first.promise : new Promise(() => {})),
  });
  await openArea();
  await screen.findByText("Newest work");
  await pick("Lee Gone");
  // Close the filter list, then change the scope.
  openFilters();
  fireEvent.click(screen.getByLabelText("Board scope"));
  fireEvent.click(await screen.findByText("Area: HRM\\Delta"));
  await screen.findByText("Newest work");
  await pick("Lee Gone");
  first.resolve(lees);
  await settle();
  expect(screen.queryByText("Old work")).not.toBeInTheDocument();
  expect(screen.queryByTestId("col-To Do")).not.toBeInTheDocument();
});
