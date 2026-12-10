// tests/screens/TestCaseGenerator/SendToQueue.test.tsx
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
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

test("send to queue queues the design for the PBI, then opens Import Test Cases", async () => {
  const calls: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skill_upload") { calls.push(args); return { done: false, queued: 12, waiting: 0, ado_ids_text: "", notes: [] }; }
    return null;
  });
  const open = vi.fn();
  render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ organization: "acme", project: "HR", feature: "leave", pbi: { id: 42, title: "Leave", project: "HR" }, module: "Leave Management" }]);
  expect(screen.getByText("/tcm:generate-test-cases upload 42 --dir leave")).toBeInTheDocument();
});

test("it waits for a published design, a PBI and a Module", () => {
  const blocked = status({ design: { state: "drafted", because: null }, blocked: [{ step: "upload", reason: "the test design is drafted: publish it first" }] });
  const { rerender } = render(<SendToQueue org="acme" project="HR" status={blocked} pbi={pbi} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "the test design is drafted: publish it first");
  rerender(<SendToQueue org="acme" project="HR" status={status()} pbi={null} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "Pick a PBI in the bar above first");
  rerender(<SendToQueue org="acme" project="HR" status={status({ module: null })} pbi={pbi} onOpenImport={() => {}} />);
  expect(screen.getByRole("button", { name: "Send to queue" })).toHaveAttribute("title", "Pick the Module first");
});

test("the tool's notes are listed and an error keeps the screen", async () => {
  mockIPC((cmd) => {
    if (cmd === "skill_upload") return { done: false, queued: 0, waiting: 2, ado_ids_text: "", notes: ["These cases changed in the design after they were queued."] };
    return null;
  });
  const open = vi.fn();
  render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  expect(await screen.findByText("These cases changed in the design after they were queued.")).toBeInTheDocument();
  expect(open).toHaveBeenCalledTimes(1);
});

test("an error shows its sentence, opens nothing and leaves the button usable", async () => {
  const err = vi.spyOn(toast, "error").mockImplementation(() => "" as never);
  mockIPC((cmd) => (cmd === "skill_upload" ? Promise.reject("The wiki is not reachable right now.") : null));
  const open = vi.fn();
  render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  await waitFor(() => expect(err).toHaveBeenCalledWith("The wiki is not reachable right now."));
  expect(open).not.toHaveBeenCalled();
  await waitFor(() => expect(screen.getByRole("button", { name: "Send to queue" })).toBeEnabled());
  err.mockRestore();
});

test("switching feature mid-send drops the result", async () => {
  let release: (v: unknown) => void = () => {};
  mockIPC((cmd) =>
    cmd === "skill_upload" ? new Promise((res) => { release = res; }) : null,
  );
  const open = vi.fn();
  const { rerender } = render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={open} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  rerender(<SendToQueue org="acme" project="HR" status={status({ feature: "other" })} pbi={pbi} onOpenImport={open} />);
  release({ done: false, queued: 3, waiting: 0, ado_ids_text: "", notes: ["A note for the old feature."] });
  await waitFor(() => expect(screen.getByRole("button", { name: "Send to queue" })).toBeEnabled());
  expect(open).not.toHaveBeenCalled();
  expect(screen.queryByText("A note for the old feature.")).toBeNull();
});

test("the Module mismatch note from the command is shown as it came", async () => {
  const note = "The test design names the Module Documents and the workspace Leave Management. The Module field gets the workspace's, the tag gets the test design's";
  mockIPC((cmd) => (cmd === "skill_upload" ? { done: false, queued: 1, waiting: 0, ado_ids_text: "", notes: [note] } : null));
  render(<SendToQueue org="acme" project="HR" status={status()} pbi={pbi} onOpenImport={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to queue" }));
  expect(await screen.findByText(note)).toBeInTheDocument();
});

test("a local-only workspace shows the sentence in place of the button", () => {
  mockIPC(() => null);
  render(<SendToQueue org="acme" project="HR" status={status({ local_only: true })} pbi={pbi} onOpenImport={() => {}} />);
  expect(screen.getByText("The workspace is local only. Run setup --upload to turn uploads on")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Send to queue" })).toBeNull();
});
