import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { JourneyGeometry, SkillJourneys } from "../../../../src/bindings";
import JourneysView from "../../../../src/screens/TestCaseGenerator/journeys/JourneysView";
import type { Badge } from "../../../../src/screens/TestCaseGenerator/journeys/journeyModel";
import { GEOMETRY } from "./geometry.fixture";

const PAGE = readFileSync(resolve(__dirname, "../../../../src-tauri/tests/fixtures/answers/questions-page.md"), "utf8");
const PAGE_READ = {
  state: "page", title: "Leave", page_path: "/HR/Leave/Test Analysis/Questions and answers", text: PAGE,
  version: '"v1"', answering_as: null, newer_on_wiki: false,
};
const ok = (geometry: JourneyGeometry): SkillJourneys => ({ geometry, reason: null, problems: [] });
const withQ2: JourneyGeometry = {
  ...GEOMETRY,
  nodes: [...GEOMETRY.nodes, { ...GEOMETRY.nodes.find((n) => n.id === "ask")!, id: "ask2", label: "Other?", q: ["2"], x: 400 }],
};

beforeEach(() => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/x"), revokeObjectURL: vi.fn() }));
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
});
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); vi.restoreAllMocks(); });

function setup(layout: SkillJourneys | Error, questions: unknown = PAGE_READ, svgPath: string | null = null, key?: QueryClient) {
  const onBadge = vi.fn<(b: Badge) => void>();
  mockIPC((cmd) => {
    if (cmd === "skill_journeys_layout") { if (layout instanceof Error) throw layout.message; return layout; }
    if (cmd === "skill_questions_read") return questions;
    if (cmd === "skill_workspace_file") return "<svg/>";
    return null;
  });
  const client = key ?? new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const tree = (
    <QueryClientProvider client={client}>
      <JourneysView org="acme" feature="leave" svgPath={svgPath} label="User journeys" onBadge={onBadge} />
    </QueryClientProvider>
  );
  return { ...render(tree), onBadge, client, tree };
}

test("the UAC filter lists each UAC once, in number order", async () => {
  const geometry: JourneyGeometry = {
    ...GEOMETRY,
    nodes: GEOMETRY.nodes.map((n) => (n.id === "check" ? { ...n, uac: ["UAC 1.10", "UAC 1.2"] } : n)),
  };
  setup(ok(geometry));
  fireEvent.click(await screen.findByRole("combobox", { name: "Show steps for" }));
  const names = screen.getAllByRole("option").map((o) => o.textContent);
  expect(names).toEqual(["Every UAC", "UAC 1.2", "UAC 1.10"]);
});

test("a legend lists the kinds present, and the subtitle shows", async () => {
  setup(ok({ ...GEOMETRY, subtitle: "How a file gets in" }));
  const legend = await screen.findByRole("list", { name: "Legend" });
  expect(within(legend).getByText("User action")).toBeInTheDocument();
  expect(within(legend).getByText("Not accepted")).toBeInTheDocument();
  expect(screen.getByText("How a file gets in")).toBeInTheDocument();
});

test("full screen shows the same steps, and a badge there closes it first", async () => {
  const { onBadge } = setup(ok(GEOMETRY));
  await screen.findByRole("list", { name: "Legend" });
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  expect(dialog.querySelectorAll("[data-step]")).toHaveLength(GEOMETRY.nodes.length);
  fireEvent.click(within(dialog).getByRole("button", { name: /Open UAC 1\.2 in the documents/ }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(onBadge).toHaveBeenCalledTimes(1);
});

test("the open-question dot comes from the questions read", async () => {
  setup(ok(withQ2));
  expect(await screen.findByRole("button", { name: "Show Q1 in the answers (open)" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Show Q2 in the answers" })).toBeInTheDocument();
});

test("a questions read that is not a page shows no dots", async () => {
  setup(ok(withQ2), { state: "local_only" });
  await screen.findByRole("button", { name: "Show Q1 in the answers" });
  expect(screen.queryByRole("button", { name: /\(open\)/ })).toBeNull();
});

const ONE_LANE: JourneyGeometry = { ...GEOMETRY, lanes: GEOMETRY.lanes.slice(0, 1), nodes: GEOMETRY.nodes.filter((n) => n.lane !== 1) };

/** Lane 2 is folded, then the layout is re-read with one lane only. */
async function refreshToOneLane(client: QueryClient) {
  fireEvent.click(await screen.findByRole("button", { name: "Fold lane 2: Review" }));
  mockIPC((cmd) => (cmd === "skill_journeys_layout" ? ok(ONE_LANE) : cmd === "skill_questions_read" ? PAGE_READ : null));
  await client.invalidateQueries();
}

test("a refresh with fewer lanes keeps a fold that no longer fits harmless", async () => {
  const { client } = setup(ok(GEOMETRY));
  await refreshToOneLane(client);
  // The new layout is on screen once lane 2's button is gone.
  await waitFor(() => expect(screen.queryByRole("button", { name: /lane 2/ })).toBeNull());
  expect(document.querySelectorAll("[data-step]")).toHaveLength(ONE_LANE.nodes.length);
  fireEvent.click(screen.getByRole("button", { name: "Fold lane 1: Choose" }));
  expect(screen.getByRole("button", { name: "Unfold lane 1: Choose" })).toHaveAttribute("aria-expanded", "false");
  expect(document.querySelector('[data-step="pick"]')).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Unfold lane 1: Choose" }));
  expect(document.querySelector('[data-step="pick"]')).not.toBeNull();
});

test("the same refresh with full screen open leaves it open and usable", async () => {
  const { client } = setup(ok(GEOMETRY));
  await screen.findByRole("list", { name: "Legend" });
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  fireEvent.click(await within(dialog).findByRole("button", { name: "Fold lane 2: Review" }));
  mockIPC((cmd) => (cmd === "skill_journeys_layout" ? ok(ONE_LANE) : cmd === "skill_questions_read" ? PAGE_READ : null));
  await client.invalidateQueries();
  await waitFor(() => expect(within(dialog).queryByRole("button", { name: /lane 2/ })).toBeNull());
  expect(dialog.querySelectorAll("[data-step]")).toHaveLength(ONE_LANE.nodes.length);
  fireEvent.click(within(dialog).getByRole("button", { name: "Fold lane 1: Choose" }));
  expect(dialog.querySelector('[data-step="pick"]')).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Unfold lane 1: Choose" }));
  expect(dialog.querySelector('[data-step="pick"]')).not.toBeNull();
});

test("full screen does not reopen by itself when a bad read is followed by a good one", async () => {
  const { client } = setup(ok(GEOMETRY));
  await screen.findByRole("list", { name: "Legend" });
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  await screen.findByRole("dialog", { name: "User journeys" });
  mockIPC((cmd) => (cmd === "skill_journeys_layout" ? { geometry: null, reason: "Bad.", problems: [] } : cmd === "skill_questions_read" ? PAGE_READ : null));
  await client.invalidateQueries();
  await screen.findByText("Bad.");
  expect(screen.queryByRole("dialog")).toBeNull();
  mockIPC((cmd) => (cmd === "skill_journeys_layout" ? ok(GEOMETRY) : cmd === "skill_questions_read" ? PAGE_READ : null));
  await client.invalidateQueries();
  await screen.findByRole("list", { name: "Legend" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a layout with a reason shows the picture, the reason and the checks", async () => {
  setup({ geometry: null, reason: "The journeys file did not pass its checks.", problems: ["no nodes"] }, PAGE_READ, "test-analysis/journeys.svg");
  expect(await screen.findByText("The journeys file did not pass its checks.")).toBeInTheDocument();
  expect(within(screen.getByRole("list", { name: "Journeys layout checks" })).getByText("no nodes")).toBeInTheDocument();
  expect(await screen.findByRole("img", { name: "User journeys" })).toBeInTheDocument();
});

test("a command error shows its message and the picture", async () => {
  setup(new Error("Layout failed."), PAGE_READ, "test-analysis/journeys.svg");
  expect(await screen.findByText("Layout failed.")).toHaveClass("text-danger");
  expect(await screen.findByRole("img", { name: "User journeys" })).toBeInTheDocument();
});

test("full_screen_has_the_filter_and_legend", async () => {
  setup(ok(GEOMETRY));
  await screen.findByRole("list", { name: "Legend" });
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  expect(within(dialog).getByRole("list", { name: "Legend" })).toBeInTheDocument();
  // The fixture carries only UAC 1.2 (preflight P16).
  fireEvent.click(within(dialog).getByRole("combobox", { name: "Show steps for" }));
  fireEvent.click(screen.getByRole("option", { name: "UAC 1.2" }));
  fireEvent.click(within(dialog).getByRole("button", { name: "Exit full screen" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByRole("combobox", { name: "Show steps for" })).toHaveTextContent("UAC 1.2");
});

test("a selection carries into full screen; Escape clears it first, then closes full screen", async () => {
  setup(ok(GEOMETRY));
  await screen.findByRole("list", { name: "Legend" });
  fireEvent.click(document.querySelector('[data-step="done"]')!);
  expect(document.querySelectorAll("polyline.journey-pulse")).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog", { name: "User journeys" });
  expect(dialog.querySelectorAll("polyline.journey-pulse")).toHaveLength(2);
  const step = dialog.querySelector<HTMLElement>('[data-step="done"]')!;
  step.focus();
  fireEvent.keyDown(step, { key: "Escape" });
  expect(screen.getByRole("dialog", { name: "User journeys" })).toBeInTheDocument();
  expect(document.querySelectorAll("polyline.journey-pulse")).toHaveLength(0);
  fireEvent.keyDown(dialog.querySelector('[data-step="done"]')!, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});
