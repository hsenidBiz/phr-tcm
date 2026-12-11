// tests/screens/TestCaseGenerator/SendToQueue.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, expect, test, vi } from "vitest";
import { toast } from "../../../src/lib/toast";
import type { SkillWorkspaceView } from "../../../src/bindings";
import SendToQueue from "../../../src/screens/TestCaseGenerator/SendToQueue";

vi.mock("../../../src/components/ModuleField", () => ({
  default: ({ value, onChange }: { value: string; onChange: (v: string) => void }) => (
    <input aria-label="Module" value={value} onChange={(e) => onChange(e.target.value)} />
  ),
}));

afterEach(() => clearMocks());
const pbi = { id: 42, title: "Leave", work_item_type: "Product Backlog Item", project: "HR" };
const status = (over: Partial<SkillWorkspaceView> = {}): SkillWorkspaceView => ({
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "published", because: null }, design: { state: "published", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "upload", blocked: [], inputs: [], files: [], module: "Leave Management", local_only: false, names: { module: "Leave Management", feature: null, area: null }, note: null, ...over,
});

const NOT_FOUND = { state: "not_found", reason: "No PBI was found under the feature's work item." };
const hit = (id: number, title: string) => ({ id, title, work_item_type: "Product Backlog Item", project: "HR" });
/** Renders inside a fresh query client; `rerender` keeps that client. */
const view = (ui: ReactElement) => {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const out = render(<QueryClientProvider client={qc}>{ui}</QueryClientProvider>);
  return { ...out, rerender: (next: ReactElement) => out.rerender(<QueryClientProvider client={qc}>{next}</QueryClientProvider>) };
};
/** The target the app reads, the design's cases, and whatever else a test answers. */
const ipc = (target: unknown, extra: (cmd: string, args: unknown) => unknown = () => undefined, cases = 0, done = 0) =>
  mockIPC((cmd, args) => {
    if (cmd === "skill_upload_target") return target;
    if (cmd === "skill_design_cases") return Array.from({ length: cases }, (_, i) => ({ id: `TC${i}`, uploaded: i < done }));
    return extra(cmd, args) ?? null;
  });
const props = { org: "acme", project: "HR", pbi, onOpenImport: () => {}, onPickPbi: () => {} };
/** The button once the feature's PBI has been looked for. */
const sendButton = async () => {
  const b = await screen.findByRole("button", { name: "Send to queue" });
  await waitFor(() => expect(b).not.toHaveAttribute("title", "Looking for the feature's PBI"));
  return b;
};

test("send to queue queues the design for the PBI, then opens Import Test Cases", async () => {
  const calls: unknown[] = [];
  ipc(NOT_FOUND, (cmd, args) => {
    if (cmd === "skill_upload") { calls.push(args); return { done: false, queued: 12, waiting: 0, ado_ids_text: "", notes: [] }; }
  });
  const open = vi.fn();
  view(<SendToQueue {...props} status={status()} onOpenImport={open} />);
  fireEvent.click(await sendButton());
  await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ organization: "acme", project: "HR", feature: "leave", pbi: { id: 42, title: "Leave", project: "HR" }, module: "Leave Management" }]);
  expect(screen.getByText("/tcm:generate-test-cases upload 42 --dir leave")).toBeInTheDocument();
});

test("it waits for a published design, a PBI and a Module", async () => {
  ipc(NOT_FOUND);
  const blocked = status({ design: { state: "drafted", because: null }, blocked: [{ step: "upload", reason: "the test design is drafted: publish it first" }] });
  const { rerender } = view(<SendToQueue {...props} status={blocked} />);
  expect(await sendButton()).toBeDisabled();
  expect(await sendButton()).toHaveAttribute("title", "the test design is drafted: publish it first");
  rerender(<SendToQueue {...props} status={status()} pbi={null} />);
  await waitFor(async () => expect(await sendButton()).toHaveAttribute("title", "Pick a PBI in the bar above first"));
  rerender(<SendToQueue {...props} status={status({ module: null })} />);
  await waitFor(async () => expect(await sendButton()).toHaveAttribute("title", "Pick the Module first"));
});

test("the tool's notes are listed and an error keeps the screen", async () => {
  ipc(NOT_FOUND, (cmd) => {
    if (cmd === "skill_upload") return { done: false, queued: 0, waiting: 2, ado_ids_text: "", notes: ["These cases changed in the design after they were queued."] };
  });
  const open = vi.fn();
  view(<SendToQueue {...props} status={status()} onOpenImport={open} />);
  fireEvent.click(await sendButton());
  expect(await screen.findByText("These cases changed in the design after they were queued.")).toBeInTheDocument();
  expect(open).toHaveBeenCalledTimes(1);
});

test("an error shows its sentence, opens nothing and leaves the button usable", async () => {
  const err = vi.spyOn(toast, "error").mockImplementation(() => "" as never);
  ipc(NOT_FOUND, (cmd) => (cmd === "skill_upload" ? Promise.reject("The wiki is not reachable right now.") : undefined));
  const open = vi.fn();
  view(<SendToQueue {...props} status={status()} onOpenImport={open} />);
  fireEvent.click(await sendButton());
  await waitFor(() => expect(err).toHaveBeenCalledWith("The wiki is not reachable right now."));
  expect(open).not.toHaveBeenCalled();
  await waitFor(() => expect(screen.getByRole("button", { name: "Send to queue" })).toBeEnabled());
  err.mockRestore();
});

test("switching feature mid-send drops the result", async () => {
  let release: (v: unknown) => void = () => {};
  ipc(NOT_FOUND, (cmd) => (cmd === "skill_upload" ? new Promise((res) => { release = res; }) : undefined));
  const open = vi.fn();
  const { rerender } = view(<SendToQueue {...props} status={status()} onOpenImport={open} />);
  fireEvent.click(await sendButton());
  rerender(<SendToQueue {...props} status={status({ feature: "other" })} onOpenImport={open} />);
  release({ done: false, queued: 3, waiting: 0, ado_ids_text: "", notes: ["A note for the old feature."] });
  await waitFor(() => expect(screen.getByRole("button", { name: "Send to queue" })).toBeEnabled());
  expect(open).not.toHaveBeenCalled();
  expect(screen.queryByText("A note for the old feature.")).toBeNull();
});

test("the Module mismatch note from the command is shown as it came", async () => {
  const note = "The test design names the Module Documents and the workspace Leave Management. The Module field gets the workspace's, the tag gets the test design's";
  ipc(NOT_FOUND, (cmd) => (cmd === "skill_upload" ? { done: false, queued: 1, waiting: 0, ado_ids_text: "", notes: [note] } : undefined));
  view(<SendToQueue {...props} status={status()} />);
  fireEvent.click(await sendButton());
  expect(await screen.findByText(note)).toBeInTheDocument();
});

test("a local-only workspace shows the sentence in place of the button", () => {
  mockIPC(() => null);
  view(<SendToQueue {...props} status={status({ local_only: true })} />);
  expect(screen.getByText("The workspace is local only. Run setup --upload to turn uploads on")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Send to queue" })).toBeNull();
});

test("the feature's own PBI is the target, whatever PBI the bar holds", async () => {
  const sent: unknown[] = [];
  ipc({ state: "from_feature", pbi: hit(170204, "Employee list") }, (cmd, args) => {
    if (cmd === "skill_upload") { sent.push(args); return { done: false, queued: 68, waiting: 0, ado_ids_text: "", notes: [] }; }
  }, 68);
  view(<SendToQueue {...props} status={status()} />);
  const button = await screen.findByRole("button", { name: "Send 68 test cases to PBI #170204" });
  expect(screen.getByText("Employee list")).toBeInTheDocument();
  expect(screen.getByText("/tcm:generate-test-cases upload 170204 --dir leave")).toBeInTheDocument();
  fireEvent.click(button);
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0]).toMatchObject({ pbi: { id: 170204, title: "Employee list", project: "HR" } });
});

test("a recorded PBI without a title shows its number alone", async () => {
  ipc({ state: "recorded", pbi: hit(170204, "") }, () => undefined, 0);
  view(<SendToQueue {...props} status={status()} />);
  expect(await screen.findByRole("button", { name: "Send to PBI #170204" })).toBeEnabled();
  expect(screen.getByText("#170204")).toBeInTheDocument();
});

test("several PBIs under the feature are a choice, and the button waits for a pick", async () => {
  const sent: unknown[] = [];
  ipc({ state: "choose", candidates: [hit(170204, "First one"), hit(170300, "Second one")] }, (cmd, args) => {
    if (cmd === "skill_upload") { sent.push(args); return { done: false, queued: 1, waiting: 0, ado_ids_text: "", notes: [] }; }
  });
  view(<SendToQueue {...props} status={status()} />);
  const button = await screen.findByRole("button", { name: "Send to queue" });
  expect(button).toBeDisabled();
  fireEvent.click(await screen.findByRole("combobox", { name: "PBI" }));
  expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["#170204 First one", "#170300 Second one"]);
  fireEvent.click(screen.getByRole("option", { name: "#170300 Second one" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Send to PBI #170300" })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: "Send to PBI #170300" }));
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0]).toMatchObject({ pbi: { id: 170300 } });
});

test("no PBI under the feature says so and uses the bar's PBI", async () => {
  const sent: unknown[] = [];
  ipc(NOT_FOUND, (cmd, args) => {
    if (cmd === "skill_upload") { sent.push(args); return { done: false, queued: 1, waiting: 0, ado_ids_text: "", notes: [] }; }
  });
  view(<SendToQueue {...props} status={status()} />);
  expect(await screen.findByText(/No PBI was found under the feature's work item\./)).toBeInTheDocument();
  expect(screen.getByText(/The PBI in the bar is used\./)).toBeInTheDocument();
  fireEvent.click(await sendButton());
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent[0]).toMatchObject({ pbi: { id: 42 } });
});

test("a PBI that is not the bar's becomes the app's current PBI after the send", async () => {
  ipc({ state: "from_feature", pbi: hit(170204, "Employee list") }, (cmd) => {
    if (cmd === "skill_upload") return { done: false, queued: 3, waiting: 0, ado_ids_text: "", notes: [] };
  });
  const pick = vi.fn();
  const open = vi.fn();
  view(<SendToQueue {...props} status={status()} onPickPbi={pick} onOpenImport={open} />);
  fireEvent.click(await screen.findByRole("button", { name: "Send to PBI #170204" }));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  expect(pick).toHaveBeenCalledWith({ id: 170204, title: "Employee list", work_item_type: "Product Backlog Item", project: "HR" });
});

test("sending to the bar's own PBI does not switch anything", async () => {
  ipc({ state: "from_feature", pbi: hit(42, "Leave") }, (cmd) => {
    if (cmd === "skill_upload") return { done: false, queued: 3, waiting: 0, ado_ids_text: "", notes: [] };
  });
  const pick = vi.fn();
  view(<SendToQueue {...props} status={status()} onPickPbi={pick} />);
  fireEvent.click(await screen.findByRole("button", { name: "Send to PBI #42" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Send to PBI #42" })).toBeEnabled());
  expect(pick).not.toHaveBeenCalled();
});

test("a failed look-up disables Send, never uploads, and Retry reads again", async () => {
  let reads = 0;
  const sent: unknown[] = [];
  mockIPC((cmd) => {
    if (cmd === "skill_upload_target") {
      reads += 1;
      return reads === 1 ? Promise.reject("Azure DevOps is limiting requests: try again in a minute.") : { state: "from_feature", pbi: hit(170204, "Employee list") };
    }
    if (cmd === "skill_upload") { sent.push(1); return { done: false, queued: 1, waiting: 0, ado_ids_text: "", notes: [] }; }
    return null;
  });
  view(<SendToQueue {...props} status={status()} />);
  expect(await screen.findByText("Azure DevOps is limiting requests: try again in a minute.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Send to queue" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  expect(sent).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByRole("button", { name: /Send .*PBI #170204/ })).toBeEnabled();
  expect(reads).toBe(2);
  expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
});

test("the button counts only the cases without an id, and one reads in the singular", async () => {
  ipc({ state: "from_feature", pbi: hit(170204, "Employee list") }, () => undefined, 68, 60);
  const { unmount } = view(<SendToQueue {...props} status={status()} />);
  expect(await screen.findByRole("button", { name: "Send 8 test cases to PBI #170204" })).toBeEnabled();
  unmount();
  ipc({ state: "from_feature", pbi: hit(170204, "Employee list") }, () => undefined, 5, 4);
  view(<SendToQueue {...props} status={status()} />);
  expect(await screen.findByRole("button", { name: "Send 1 test case to PBI #170204" })).toBeEnabled();
});

test("the bar is switched to the feature's PBI before the send, not after it", async () => {
  const order: string[] = [];
  ipc({ state: "from_feature", pbi: hit(170204, "Employee list") }, (cmd) => {
    if (cmd === "skill_upload") { order.push("send"); return { done: false, queued: 3, waiting: 0, ado_ids_text: "", notes: [] }; }
  });
  view(<SendToQueue {...props} status={status()} onPickPbi={() => order.push("pick")} />);
  fireEvent.click(await screen.findByRole("button", { name: "Send to PBI #170204" }));
  await waitFor(() => expect(order).toContain("send"));
  expect(order).toEqual(["pick", "send"]);
});

test("a choice preselects the candidate whose queue file already exists", async () => {
  ipc({ state: "choose", candidates: [hit(170204, "First one"), hit(170300, "Second one")], queued: 170300 });
  view(<SendToQueue {...props} status={status()} />);
  expect(await screen.findByRole("button", { name: "Send to PBI #170300" })).toBeEnabled();
  expect(screen.getByRole("combobox", { name: "PBI" })).toHaveTextContent("#170300 Second one");
});
