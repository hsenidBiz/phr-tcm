import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import ClearConfirm from "../../../src/screens/TestCaseGenerator/ClearConfirm";

afterEach(() => clearMocks());

const ENTRY = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "pending", because: null }, design: { state: "pending", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "analysis", blocked: [], inputs: [], files: [], module: null, local_only: false, names: { module: null, feature: null, area: null }, note: null,
};

function show(over: Partial<typeof ENTRY>, handler: (cmd: string, args: unknown) => unknown) {
  mockIPC(handler);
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
  fireEvent.click(screen.getByRole("button", { name: "Move to History" }));
  await waitFor(() => expect(onCleared).toHaveBeenCalledTimes(1));
  expect(calls).toEqual([{ organization: "acme", feature: "leave" }]);
});

test("a failure is shown in the dialog and nothing is reported", async () => {
  const { onCleared } = show({}, (cmd) => {
    if (cmd === "skill_workspace_clear") throw "That workspace could not be cleared.";
    return null;
  });
  fireEvent.click(screen.getByRole("button", { name: "Move to History" }));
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
