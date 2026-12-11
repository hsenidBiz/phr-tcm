import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import ClearConfirm from "../../../src/screens/TestCaseGenerator/ClearConfirm";

afterEach(() => clearMocks());

/** The primary button once the check has loaded (it is disabled until then). */
async function moveButton(name: string) {
  const b = await screen.findByRole("button", { name });
  await waitFor(() => expect(b).toBeEnabled());
  return b;
}

const ENTRY = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "pending", because: null }, design: { state: "pending", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "analysis", blocked: [], inputs: [], files: [], module: null, local_only: false, names: { module: null, feature: null, area: null }, note: null,
};

type Check = { asking: string | null; queued: number; queued_unreadable: boolean };
const NOTHING: Check = { asking: null, queued: 0, queued_unreadable: false };

function show(over: Partial<typeof ENTRY>, handler: (cmd: string, args: unknown) => unknown, check: Check = NOTHING) {
  mockIPC((cmd, args) => (cmd === "skill_workspace_clear_check" ? check : handler(cmd, args)));
  const onCleared = vi.fn();
  const onCancel = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ClearConfirm org="acme" entry={{ ...ENTRY, ...over }} onCleared={onCleared} onCancel={onCancel} />
    </QueryClientProvider>,
  );
  return { onCleared, onCancel };
}

test("a published feature says its wiki pages and uploaded cases stay", () => {
  show({}, () => null);
  expect(screen.getByText('"Leave" moves to History. Its files stay readable there, read-only.')).toBeInTheDocument();
  expect(screen.getByText(/Its wiki pages and uploaded test cases stay where they are\. Setting it up again brings the published analysis and design back\./)).toBeInTheDocument();
  expect(screen.queryByText(/never published/)).toBeNull();
});

test("a local-only feature says the copy in History is the only one", () => {
  show({ local_only: true }, () => null);
  expect(screen.getByText("This feature was never published: the copy in History is the only one.")).toBeInTheDocument();
  expect(screen.queryByText(/wiki pages and uploaded/)).toBeNull();
});

test("confirming clears once and then reports it", async () => {
  const calls: unknown[] = [];
  const { onCleared } = show({}, (cmd, args) => {
    if (cmd === "skill_workspace_clear") { calls.push(args); return { feature: "leave", cleared: "20261211T093012Z" }; }
    return null;
  });
  fireEvent.click(await moveButton("Move to History"));
  await waitFor(() => expect(onCleared).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ organization: "acme", feature: "leave", discardQueued: false }]);
});

test("a failure is shown in the dialog and nothing is reported", async () => {
  const { onCleared } = show({}, (cmd) => {
    if (cmd === "skill_workspace_clear") throw "That workspace could not be cleared.";
    return null;
  });
  fireEvent.click(await moveButton("Move to History"));
  expect(await screen.findByRole("alert")).toHaveTextContent("That workspace could not be cleared.");
  expect(onCleared).not.toHaveBeenCalled();
});

test("Cancel reports a cancel and clears nothing", () => {
  let cleared = false;
  const { onCancel } = show({}, (cmd) => { if (cmd === "skill_workspace_clear") cleared = true; return null; });
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(onCancel).toHaveBeenCalledTimes(1);
  expect(cleared).toBe(false);
});

test("while the check loads the buttons are disabled", () => {
  mockIPC(() => new Promise(() => undefined));
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ClearConfirm org="acme" entry={ENTRY} onCleared={vi.fn()} onCancel={vi.fn()} />
    </QueryClientProvider>,
  );
  expect(screen.getByRole("button", { name: "Move to History" })).toBeDisabled();
});

test("three queued cases show the sentence and discard on confirm", async () => {
  const calls: unknown[] = [];
  const { onCleared } = show({}, (cmd, args) => {
    if (cmd === "skill_workspace_clear") { calls.push(args); return { feature: "leave", cleared: "20261211T093012Z" }; }
    return null;
  }, { asking: null, queued: 3, queued_unreadable: false });
  expect(await screen.findByText("3 test cases from this feature were sent to the queue but never uploaded.")).toBeInTheDocument();
  expect(screen.getByText(/Move to History takes their queue files with it, and they will not be uploaded\. To keep them, upload them first\./)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Move to History" })).toBeNull();
  fireEvent.click(await moveButton("Discard and move to History"));
  await waitFor(() => expect(onCleared).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ organization: "acme", feature: "leave", discardQueued: true }]);
});

test("one queued case reads in the singular", async () => {
  show({}, () => null, { asking: null, queued: 1, queued_unreadable: false });
  expect(await screen.findByText("1 test case from this feature was sent to the queue but never uploaded.")).toBeInTheDocument();
});

test("an unreadable queue file has its own sentence", async () => {
  show({}, () => null, { asking: null, queued: 0, queued_unreadable: true });
  expect(await screen.findByText("A queue file of this feature could not be read.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Discard and move to History" })).toBeInTheDocument();
});

test("a waiting question disables Move to History and shows its sentence", async () => {
  let cleared = false;
  show({}, (cmd) => { if (cmd === "skill_workspace_clear") cleared = true; return null; }, {
    asking: "The assistant is waiting for your answer on this feature. Answer or cancel it, then clear.", queued: 3, queued_unreadable: false,
  });
  expect(await screen.findByText(/The assistant is waiting for your answer on this feature/)).toBeInTheDocument();
  const b = screen.getByRole("button", { name: /Move to History/ });
  expect(b).toBeDisabled();
  fireEvent.click(b);
  expect(cleared).toBe(false);
});
