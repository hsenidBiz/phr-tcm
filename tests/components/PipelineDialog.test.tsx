/** The pipeline window: the tree of runs, the picked step's log, and what a
 * live refresh must leave alone. */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

let walked = 0;
vi.mock("../../src/components/ui/code-block", async (original) => {
  const real = await original<typeof import("../../src/components/ui/code-block")>();
  return {
    CodeBlock: (props: Parameters<typeof real.CodeBlock>[0]) => {
      walked += 1;
      return <real.CodeBlock {...props} />;
    },
  };
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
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
  error_count: 0,
  warning_count: 0,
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
  return {
    qc,
    calls,
    refresh: (list: PrBuild[]) => r.rerender(view(list)),
    reopen: (list: PrBuild[]) => {
      r.rerender(<></>);
      r.rerender(view(list));
    },
  };
}

const tree = () => screen.getByRole("tree", { name: "Pipeline runs" });
const row = (name: string) => within(tree()).getByRole("treeitem", { name });
/** A click lands on the row, not on the item that also holds its children. */
const press = (item: HTMLElement) => fireEvent.click(item.firstElementChild!);
const line = () => screen.getByRole("separator", { name: "Resize the run list" });

test("opens on the first failed step: its branches open, its errors and log beside the tree", async () => {
  show([
    build(2, [step("Restore")]),
    build(1, [step("Restore"), step("Run Unit Test", { result: "failed", issues: [{ kind: "error", message: "3 tests failed" }], error_count: 1 })]),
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

test("firstPick: the newest failing or running run, then a failed or running step in it", () => {
  const bad = step("Bad", { result: "failed" });
  const silent = step("Silent", { result: "failed", log_id: 0 });
  const going = step("Going", { state: "inProgress", result: "" });
  // The running run is newer than the failed one.
  expect(firstPick([build(2, [going]), build(1, [bad])])).toBe("2/Build#0/Job#0/Going#0");
  expect(firstPick([build(2, [step("A")]), build(1, [step("A"), bad])])).toBe("1/Build#0/Job#0/Bad#0");
  expect(firstPick([build(2, [silent]), build(1, [bad])])).toBe("2");
  expect(firstPick([build(2, [step("A")]), build(1, [step("A")])])).toBe("2");
  expect(firstPick([])).toBeNull();
});

test("a row inserted above keeps the picked step, and a slash in a name is safe", () => {
  const picked = step("Build/Test", { result: "failed" });
  const { refresh } = show([build(1, [step("Restore"), picked])]);
  refresh([build(1, [step("Set up"), step("Restore"), picked])]);
  expect(row("Build/Test")).toHaveAttribute("aria-selected", "true");
  expect(row("Restore")).toHaveAttribute("aria-selected", "false");
  expect(screen.getByRole("heading", { name: "Job › Build/Test" })).toBeInTheDocument();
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
    "1/Build#0/Job#0/Compile#0",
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
  show([build(1, [step("Restore")])]);
  expect(screen.getByRole("button", { name: "Failures only" })).toBeDisabled();
  clearMocks();
  cleanup();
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

const going = () => [build(1, [step("Image", { state: "inProgress", result: "", log_id: 5 })])];
const done = () => [build(1, [step("Image", { log_id: 5 })])];

test("a log read while its step ran is not shown as the finished one on reopening", async () => {
  let text = "half";
  const { reopen } = show(going(), () => text);
  await screen.findByText("half");
  text = "whole";
  reopen(done());
  // The finished run is not notable, so its step is picked by hand.
  press(row("Build"));
  press(row("Job"));
  press(row("Image"));
  expect(screen.queryByText("half")).toBeNull();
  expect(await screen.findByText("whole")).toBeInTheDocument();
});

test("nor after another step was picked while it finished", async () => {
  let text = "half";
  const two = (over: Partial<TimelineTask>) => [
    build(1, [step("Image", { log_id: 5, ...over }), step("Push", { log_id: 6 })]),
  ];
  const { refresh, calls } = show(two({ state: "inProgress", result: "" }), () => text);
  await screen.findByText("half");
  text = "other";
  press(row("Push"));
  await screen.findByText("other");
  refresh(two({}));
  text = "whole";
  press(row("Image"));
  expect(screen.queryByText("half")).toBeNull();
  expect(await screen.findByText("whole")).toBeInTheDocument();
  // And the whole one is kept: picking it again asks for nothing.
  press(row("Push"));
  press(row("Image"));
  expect(screen.getByText("whole")).toBeInTheDocument();
  expect(calls).toHaveLength(3);
});

test("a step that finishes in view keeps its text until the whole log arrives", async () => {
  let text = "half";
  const { refresh } = show(going(), () => text);
  await screen.findByText("half");
  text = "whole";
  refresh(done());
  expect(screen.getByText("half")).toBeInTheDocument();
  expect(await screen.findByText("whole")).toBeInTheDocument();
});

test("a running log is read every 5 seconds, a finished one is not", async () => {
  vi.useFakeTimers();
  const { calls, refresh } = show(going());
  await act(() => vi.advanceTimersByTimeAsync(10));
  expect(calls).toHaveLength(1);
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(calls).toHaveLength(2);
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(calls).toHaveLength(3);
  refresh(done());
  await act(() => vi.advanceTimersByTimeAsync(20_000));
  expect(calls).toHaveLength(4);
});

test("a refresh that fails keeps the text and says so, without the raw error", async () => {
  let fail = false;
  const { qc } = show(going(), () => {
    if (fail) throw { kind: "Http", detail: { status: 500, body: "secret detail" } };
    return "half";
  });
  await screen.findByText("half");
  fail = true;
  await act(() => qc.refetchQueries({ queryKey: ["build-log"] }));
  expect(await screen.findByText("The log could not be refreshed.")).toBeInTheDocument();
  expect(screen.getByText("half")).toBeInTheDocument();
  expect(screen.queryByText(/secret detail/)).toBeNull();
});

test("typing in the tree search does not walk the log again", async () => {
  show([build(1, [step("Test", { result: "failed" })])]);
  await screen.findByText("##[error]it broke");
  walked = 0;
  fireEvent.change(screen.getByRole("textbox", { name: "Search stages and steps" }), {
    target: { value: "Te" },
  });
  expect(walked).toBe(0);
});

test("a stored off opens unwrapped", async () => {
  localStorage.setItem(WRAP_KEY, "off");
  show([build(1, [step("Test", { result: "failed" })])]);
  expect(screen.getByRole("button", { name: "Wrap lines" })).toHaveAttribute("aria-pressed", "false");
  expect((await screen.findByText("##[error]it broke")).className).not.toContain("pre-wrap");
});

test("stacked under 760 px: 40 percent, and the stored width is left alone", () => {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query === "(max-width: 759px)",
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
  localStorage.setItem(SPLIT_KEY, "55");
  show([build(1, [step("Test")])]);
  expect(line()).toHaveAttribute("aria-orientation", "horizontal");
  expect(line()).toHaveAttribute("aria-valuenow", "40");
  fireEvent.keyDown(line(), { key: "ArrowDown" });
  expect(line()).toHaveAttribute("aria-valuenow", "45");
  fireEvent.doubleClick(line());
  expect(line()).toHaveAttribute("aria-valuenow", "40");
  expect(localStorage.getItem(SPLIT_KEY)).toBe("55");
});

test("a double-click returns to 32 percent whatever was remembered", () => {
  localStorage.setItem(SPLIT_KEY, "55");
  show([build(1, [step("Test")])]);
  fireEvent.doubleClick(line());
  expect(line()).toHaveAttribute("aria-valuenow", "32");
  expect(localStorage.getItem(SPLIT_KEY)).toBe("32");
});

test("the last read of a finished log is tried again when it fails", async () => {
  vi.useFakeTimers();
  let answer: () => string = () => "half";
  const { refresh } = show(going(), () => answer());
  await act(() => vi.advanceTimersByTimeAsync(10));
  expect(screen.getByText("half")).toBeInTheDocument();
  answer = () => {
    throw { kind: "Http", detail: { status: 500, body: "" } };
  };
  refresh(done());
  await act(() => vi.advanceTimersByTimeAsync(100));
  expect(screen.getByText("The log could not be refreshed.")).toBeInTheDocument();
  answer = () => "whole";
  await act(() => vi.advanceTimersByTimeAsync(16_000));
  expect(screen.getByText("whole")).toBeInTheDocument();
});

const issuesPanel = () => screen.getByRole("region", { name: "Issues in this step" });

test("a step's issues sit under its log, titled, with errors and warnings told apart", async () => {
  show([
    build(1, [
      step("Validate", {
        result: "failed",
        issues: [
          { kind: "error", message: "Not in the list" },
          { kind: "warning", message: "No files in A" },
        ],
        error_count: 1,
        warning_count: 45,
      }),
    ]),
  ]);
  const panel = issuesPanel();
  expect(within(panel).getByRole("heading", { name: "Issues in this step" })).toBeInTheDocument();
  expect(panel).toHaveTextContent("1 error, 45 warnings");
  expect(panel).toHaveTextContent("Showing the first 2; the rest are in the log");
  const [error, warning] = within(panel).getAllByRole("listitem");
  expect(error).toHaveTextContent("Error: Not in the list");
  expect(error.className).toContain("text-danger");
  expect(warning).toHaveTextContent("Warning: No files in A");
  expect(warning.className).toContain("text-warning");
  const log = screen.getByRole("region", { name: "Step log" });
  expect(log.compareDocumentPosition(panel) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test("no issues, no panel; a step without a log still shows its issues", () => {
  const issues = [{ kind: "warning", message: "Slow" }];
  const going = { state: "inProgress", result: "" };
  show([build(1, [step("Fine", going), step("Silent", { ...going, log_id: 0, issues, warning_count: 12 })])]);
  press(row("Fine"));
  expect(screen.getByRole("heading", { name: "Job › Fine" })).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Issues in this step" })).toBeNull();
  press(row("Silent"));
  expect(screen.getByText("This step has no log.")).toBeInTheDocument();
  expect(issuesPanel()).toHaveTextContent("12 warningsShowing the first 1");
  expect(issuesPanel()).not.toHaveTextContent("in the log");
});

test("history saved before errors and warnings were told apart is shown in neither colour", () => {
  const old = { ...step("Old", { result: "failed" }), issues: ["one", "two"] } as unknown as TimelineTask;
  delete (old as Partial<TimelineTask>).error_count;
  delete (old as Partial<TimelineTask>).warning_count;
  show([build(1, [old])]);
  expect(issuesPanel()).toHaveTextContent("Issues in this step2");
  for (const li of within(issuesPanel()).getAllByRole("listitem")) {
    expect(li.className).not.toMatch(/danger|warning/);
  }
});

test("a script's colour codes are not shown or copied; its colour is", async () => {
  const esc = String.fromCharCode(27);
  const stamp = "2026-12-29T04:40:38.1792830Z";
  show([build(1, [step("Validate", { result: "failed" })])], () =>
    [`${stamp} ${esc}[96mChecking a.sql${esc}[0m`, "[93mbare codes[0m", `##[error]${esc}[92mbad${esc}[0m`].join("\n"),
  );
  expect(await screen.findByText("Checking a.sql")).toHaveClass("text-info");
  expect(screen.getByText("bare codes")).toHaveClass("text-warning");
  // Azure DevOps's own marker outranks the script's colour.
  expect(screen.getByText("##[error]bad")).toHaveClass("text-danger");
  fireEvent.click(screen.getByRole("button", { name: "Copy log" }));
  await waitFor(() =>
    expect(copyText).toHaveBeenCalledWith(`${stamp} Checking a.sql\nbare codes\n##[error]bad`),
  );
});
