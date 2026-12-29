/** The pipeline window: the tree of runs, the picked step's log, and what a
 * live refresh must leave alone. */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { PrBuild, TimelineTask } from "../../src/bindings";
import PipelineDialog, { SPLIT_KEY } from "../../src/components/PipelineDialog";
import { WRAP_KEY } from "../../src/components/pipeline/LogPane";
import { firstPick, pipelineTree } from "../../src/components/pipeline/pipelineTree";
import { logLineTone } from "../../src/components/pipeline/status";

const copyText = vi.fn(async (_text: string) => {});
vi.mock("../../src/lib/clipboard", () => ({ copyText: (t: string) => copyText(t) }));

let drawn = 0;
vi.mock("../../src/lib/cn", async (original) => {
  const real = await original<typeof import("../../src/lib/cn")>();
  return {
    cn: (...parts: Parameters<typeof real.cn>) => {
      if (typeof parts[0] === "string" && parts[0].startsWith("code-line")) drawn += 1;
      return real.cn(...parts);
    },
  };
});

afterEach(() => {
  clearMocks();
  copyText.mockClear();
  localStorage.clear();
  drawn = 0;
});

const LOG = "2026-07-24T09:00:00Z Starting: Build\n##[error]it broke\nPassed! - Failed: 0";

const step = (name: string, over: Partial<TimelineTask> = {}): TimelineTask => ({
  name,
  state: "completed",
  result: "succeeded",
  started: "",
  finished: "",
  issues: [],
  log_id: 1,
  ...over,
});

function build(id: number, tasks: TimelineTask[], over: Partial<PrBuild> = {}): PrBuild {
  const failed = tasks.some((t) => t.result === "failed");
  const running = tasks.some((t) => t.state === "inProgress");
  const result = running ? "" : failed ? "failed" : "succeeded";
  const state = running ? "inProgress" : "completed";
  const times = { started: "", finished: "" };
  return {
    id,
    name: "web",
    number: `n${id}`,
    status: state,
    result,
    is_validation: true,
    ...times,
    web_url: "",
    deployments: [],
    stages: [
      { name: "Build", state, result, ...times, jobs: [{ name: "Job", state, result, ...times, tasks }] },
    ],
    ...over,
  };
}

function show(builds: PrBuild[], log: () => string = () => LOG) {
  const calls: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd !== "build_log") return;
    calls.push(args);
    return log();
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = (list: PrBuild[]) => (
    <QueryClientProvider client={qc}>
      <PipelineDialog
        prId={7}
        prTitle="Fix it"
        repo="web"
        builds={list}
        org="acme"
        project="Web"
        onClose={() => {}}
      />
    </QueryClientProvider>
  );
  const r = render(view(builds));
  return { qc, calls, refresh: (list: PrBuild[]) => r.rerender(view(list)) };
}

const tree = () => screen.getByRole("tree", { name: "Pipeline runs" });
const row = (name: string) => within(tree()).getByRole("treeitem", { name });
/** A click lands on the row, not on the item that also holds its children. */
const press = (item: HTMLElement) => fireEvent.click(item.firstElementChild!);
const line = () => screen.getByRole("separator", { name: "Resize the run list" });

test("opens on the first failed step: its branches open, its errors and log beside the tree", async () => {
  show([
    build(2, [step("Restore")]),
    build(1, [step("Restore"), step("Run Unit Test", { result: "failed", issues: ["3 tests failed"] })]),
  ]);
  expect(row("Run Unit Test")).toHaveAttribute("aria-selected", "true");
  expect(row("web n1")).toHaveAttribute("aria-expanded", "true");
  expect(row("web n2")).toHaveAttribute("aria-expanded", "false");
  expect(screen.getByText("3 tests failed")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Job › Run Unit Test" })).toBeInTheDocument();
  expect(await screen.findByText("##[error]it broke")).toBeInTheDocument();
  expect(screen.getByText("##[error]it broke").closest("[data-marked]")).not.toBeNull();
  // The timestamp is split off and dimmed, not left inline.
  expect(screen.getByText("2026-07-24T09:00:00Z")).toBeInTheDocument();
  // Sized from the window, with no width cap.
  const panel = document.querySelector('[class*="w-[94vw]"]');
  expect(panel!.className).not.toMatch(/max-w-/);
});

test("firstPick: a failed step with a log, else the running one, else the newest run", () => {
  const bad = step("Bad", { result: "failed", log_id: 0 });
  const going = step("Going", { state: "inProgress", result: "" });
  expect(firstPick([build(2, [going]), build(1, [step("Bad", { result: "failed" })])])).toBe("1/0/0/0");
  expect(firstPick([build(2, [step("A"), going]), build(1, [bad])])).toBe("2/0/0/1");
  expect(firstPick([build(2, [step("A")]), build(1, [step("A")])])).toBe("2");
  expect(firstPick([])).toBeNull();
});

test("two runs of one pipeline and two steps of one name never share an id", () => {
  const twice = [step("Same"), step("Same")];
  const { items } = pipelineTree([build(2, twice), build(1, twice)], "", false);
  const ids: string[] = [];
  const walk = (list: typeof items) =>
    list.forEach((n) => {
      ids.push(n.id);
      walk(n.children ?? []);
    });
  walk(items);
  expect(ids).toHaveLength(10);
  expect(new Set(ids).size).toBe(10);
});

test("search takes commas, keeps each step's id, and opens what matched", () => {
  const builds = [build(1, [step("Restore"), step("Compile"), step("Deploy")])];
  expect(pipelineTree(builds, "compile", false).items[0].children![0].children![0].children![0].id).toBe(
    "1/0/0/1",
  );
  show(builds);
  fireEvent.change(screen.getByRole("textbox", { name: "Search stages and steps" }), {
    target: { value: "restore, deploy" },
  });
  expect(row("Restore")).toBeInTheDocument();
  expect(row("Deploy")).toBeInTheDocument();
  expect(within(tree()).queryByRole("treeitem", { name: "Compile" })).toBeNull();

  fireEvent.change(screen.getByRole("textbox", { name: "Search stages and steps" }), {
    target: { value: "zzz" },
  });
  expect(screen.getByText("Nothing matches that search.")).toBeInTheDocument();
});

test("Failures only leaves the failed steps, and is off when nothing failed", () => {
  show([build(1, [step("Restore"), step("Test", { result: "failed" })])]);
  fireEvent.click(screen.getByRole("button", { name: "Failures only" }));
  expect(row("Test")).toBeInTheDocument();
  expect(within(tree()).queryByRole("treeitem", { name: "Restore" })).toBeNull();
});

test("a row says its status in words", () => {
  show([build(1, [step("Test", { result: "failed" })])]);
  expect(row("Test")).toHaveAccessibleDescription("failed");
});

test("picking a run shows its details; a step with no log says so", () => {
  show([build(1, [step("Push", { log_id: 0, result: "failed" })], { web_url: "https://x/1" })]);
  // No step to open on, so the newest run is picked, its stages showing.
  expect(row("web n1")).toHaveAttribute("aria-selected", "true");
  press(row("Build"));
  press(row("Job"));
  press(row("Push"));
  expect(screen.getByText("This step has no log.")).toBeInTheDocument();
  press(row("web n1"));
  const detail = within(screen.getByRole("region", { name: "Run details" }));
  expect(detail.getByText("PR validation")).toBeInTheDocument();
  expect(detail.getByText("Failed at Build › Job › Push")).toBeInTheDocument();
  expect(detail.getByRole("button", { name: "Open in Azure DevOps" })).toBeInTheDocument();
});

test("a refresh keeps the picked step, the open branches and the reading position", async () => {
  let text = LOG;
  const first = [build(1, [step("Restore"), step("Image", { state: "inProgress", result: "", log_id: 5 })])];
  const { qc, refresh } = show(first, () => text);
  await screen.findByText("##[error]it broke");
  const box = screen.getByRole("region", { name: "Log lines" });
  Object.defineProperty(box, "scrollHeight", { value: 1000, configurable: true });
  Object.defineProperty(box, "clientHeight", { value: 100, configurable: true });
  box.scrollTop = 200;
  fireEvent.scroll(box);
  drawn = 0;

  text = `${LOG}\nmore output`;
  refresh([build(9, [step("Restore")]), ...structuredClone(first)]);
  await act(() => qc.refetchQueries({ queryKey: ["build-log"] }));
  await screen.findByText("more output");

  expect(row("Image")).toHaveAttribute("aria-selected", "true");
  expect(row("web n1")).toHaveAttribute("aria-expanded", "true");
  expect(screen.getByRole("region", { name: "Log lines" })).toBe(box);
  // Reading further up: the new line does not pull the reader down.
  expect(box.scrollTop).toBe(200);
  // Only the new line was drawn, not the whole log again.
  expect(drawn).toBe(1);

  // At the end, it follows.
  box.scrollTop = 900;
  fireEvent.scroll(box);
  text = `${text}\neven more`;
  await act(() => qc.refetchQueries({ queryKey: ["build-log"] }));
  await screen.findByText("even more");
  expect(box.scrollTop).toBe(1000);
});

test("when the running step finishes, the tail of its log is read once more", async () => {
  const running = [build(1, [step("Image", { state: "inProgress", result: "", log_id: 5 })])];
  const { calls, refresh } = show(running);
  await screen.findByText("##[error]it broke");
  expect(screen.getByText("running")).toBeInTheDocument();
  refresh([build(1, [step("Image", { log_id: 5 })])]);
  await waitFor(() => expect(calls).toHaveLength(2));
  expect(screen.queryByText("running")).toBeNull();
});

test("moving the divider stores the width and draws no log line again", async () => {
  show([build(1, [step("Test", { result: "failed" })])]);
  await screen.findByText("##[error]it broke");
  drawn = 0;
  fireEvent.keyDown(line(), { key: "ArrowRight" });
  expect(line()).toHaveAttribute("aria-valuenow", "37");
  expect(localStorage.getItem(SPLIT_KEY)).toBe("37");
  expect(drawn).toBe(0);
});

test.each([
  ["45", "45"],
  ["90", "32"],
  ["5", "32"],
  ["wide", "32"],
])("a stored divider of %s opens at %s", (stored, shown) => {
  localStorage.setItem(SPLIT_KEY, stored);
  show([build(1, [step("Test")])]);
  expect(line()).toHaveAttribute("aria-valuenow", shown);
});

test("Wrap lines is on by default, and the choice is remembered", async () => {
  show([build(1, [step("Test", { result: "failed" })])]);
  await screen.findByText("##[error]it broke");
  const wrap = screen.getByRole("button", { name: "Wrap lines" });
  expect(wrap).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(wrap);
  expect(wrap).toHaveAttribute("aria-pressed", "false");
  expect(localStorage.getItem(WRAP_KEY)).toBe("off");
});

test("Copy log hands over the raw log, and waits until there is one", async () => {
  show([build(1, [step("Test", { result: "failed" })])]);
  const button = screen.getByRole("button", { name: "Copy log" });
  expect(button).toBeDisabled();
  await screen.findByText("##[error]it broke");
  fireEvent.click(button);
  await waitFor(() => expect(copyText).toHaveBeenCalledWith(LOG));
  expect(await screen.findByText("Copied")).toBeInTheDocument();
});

test("log lines are coloured by their markers, success before failure", () => {
  expect(logLineTone("##[error]boom")).toBe("text-danger");
  expect(logLineTone("##[warning]hmm")).toBe("text-warning");
  // A summary line naming both must read as the pass it is.
  expect(logLineTone("Passed! - Failed: 0")).toBe("text-success");
  expect(logLineTone("plain output")).toBe("text-muted");
});

test("no runs: the window says so", () => {
  show([]);
  expect(screen.getByText("No builds found for this pull request.")).toBeInTheDocument();
});
