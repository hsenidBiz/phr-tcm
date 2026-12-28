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
} = {}) {
  const calls: Call[] = [];
  mockIPC((cmd, raw) => {
    const args = (raw ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    if (cmd === "fetch_board" || cmd === "fetch_board_all")
      return (args.assignees as string[]).length ? person(args) : base;
    if (cmd === "board_assignees") return assignees(args);
    if (cmd === "classification_paths") return ["HRM\\Gamma"];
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
  await screen.findByLabelText("Filter assignee");
}

const optionFor = (name: string) =>
  screen.getAllByText(name).find((el) => el.closest("label"))!;

async function pick(name: string) {
  if (!screen.queryAllByText(name).some((el) => el.closest("label")))
    fireEvent.click(screen.getByLabelText("Filter assignee"));
  await vi.waitFor(() => expect(optionFor(name)).toBeDefined());
  fireEvent.click(optionFor(name));
}

const NOTICE =
  "Showing the 1 most recently changed of 3,240 items. Search looks only at these. Pick an assignee to see all of theirs.";

test("a partial board says so and lists people with no card on it", async () => {
  mockBoards();
  await openArea();
  expect(await screen.findByText(NOTICE)).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText("Filter assignee"));
  await vi.waitFor(() => expect(optionFor("Lee Gone")).toBeDefined());
  // One option per display name.
  expect(screen.getAllByText("Sam")).toHaveLength(1);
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
      "Could not list everyone in this area, so only the people on these cards are offered.",
    ),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByLabelText("Filter assignee"));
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
