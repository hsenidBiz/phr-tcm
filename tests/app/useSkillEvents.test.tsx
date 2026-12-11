import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { useSkillEvents } from "../../src/app/useBackendEvents";
import { generatorKeys } from "../../src/screens/TestCaseGenerator/queries";

vi.mock("../../src/lib/toast", () => ({ toast: { info: vi.fn(), error: vi.fn(), success: vi.fn() } }));
import { toast } from "../../src/lib/toast";

afterEach(() => {
  clearMocks();
  vi.clearAllMocks();
});

let n = 0;
function Probe({ k, label }: { k: readonly unknown[]; label: string }) {
  const q = useQuery({ queryKey: k, queryFn: async () => `${label}:${(n += 1)}` });
  return <p data-testid={label}>{q.data ?? ""}</p>;
}
function Host({ onGenerator = true }: { onGenerator?: boolean }) {
  useSkillEvents(onGenerator, () => {});
  return (
    <>
      <Probe k={generatorKeys.status("acme", "a", null)} label="status-a" />
      <Probe k={generatorKeys.status("acme", "b", null)} label="status-b" />
      <Probe k={generatorKeys.file("acme", "a", "test-analysis/test-analysis.md", null)} label="file-a" />
      <Probe k={generatorKeys.designCases("acme", "a", null, null)} label="design-a" />
      <Probe k={generatorKeys.designCases("acme", "b", null, null)} label="design-b" />
      <Probe k={generatorKeys.picture("acme", "a", "requirement/attachments/x.png", null)} label="picture-a" />
      <Probe k={generatorKeys.workspaces("acme")} label="list" />
      <Probe k={generatorKeys.ask()} label="ask" />
      <Probe k={generatorKeys.history("acme")} label="history" />
    </>
  );
}

test("a workspace event re-reads only that feature", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Host />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(screen.getByTestId("status-a").textContent).not.toBe(""));
  const now = (id: string) => screen.getByTestId(id).textContent;
  const [a, b, f, l, ask, design, designB, picture, hist] = ["status-a", "status-b", "file-a", "list", "ask", "design-a", "design-b", "picture-a", "history"].map(now);
  await act(async () => {
    await emit("skill-workspace-changed", { feature: "a" });
  });
  await waitFor(() => expect(now("status-a")).not.toBe(a));
  await waitFor(() => expect(now("file-a")).not.toBe(f));
  await waitFor(() => expect(now("list")).not.toBe(l));
  await waitFor(() => expect(now("history")).not.toBe(hist));
  expect(now("status-b")).toBe(b);
  expect(now("ask")).toBe(ask);
  // The titles, tags and pictures the screen shows come from the files too.
  await waitFor(() => expect(now("design-a")).not.toBe(design));
  await waitFor(() => expect(now("picture-a")).not.toBe(picture));
  expect(now("design-b")).toBe(designB);
  await act(async () => {
    await emit("skill-ask-changed", { pending: false });
  });
  await waitFor(() => expect(now("ask")).not.toBe(ask));
});

test("a question event re-reads every workspace's status and files, and the list", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Host />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(screen.getByTestId("status-a").textContent).not.toBe(""));
  const now = (id: string) => screen.getByTestId(id).textContent;
  const [a, b, f, l] = ["status-a", "status-b", "file-a", "list"].map(now);
  await act(async () => {
    await emit("skill-ask-changed", { pending: false });
  });
  await waitFor(() => expect(now("status-a")).not.toBe(a));
  await waitFor(() => expect(now("status-b")).not.toBe(b));
  await waitFor(() => expect(now("file-a")).not.toBe(f));
  await waitFor(() => expect(now("list")).not.toBe(l));
});

test("a question raises one toast while another screen is open", async () => {
  mockIPC(
    (cmd) =>
      cmd === "skill_ask_pending"
        ? { id: 3, feature: "a", kind: "review", title: "Review", text: "", files: [], payload: null }
        : null,
    { shouldMockEvents: true },
  );
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Host onGenerator={false} />
    </QueryClientProvider>,
  );
  await act(async () => {
    await emit("skill-ask-changed", { pending: true });
  });
  await act(async () => {
    await emit("skill-ask-changed", { pending: true });
  });
  await waitFor(() => expect(toast.info).toHaveBeenCalledTimes(1));
  expect(vi.mocked(toast.info).mock.calls[0][0]).toBe("The assistant is waiting for your answer");
});

test("no toast while the generator is open", async () => {
  mockIPC(() => ({ id: 4, feature: "a", kind: "review", title: "R", text: "", files: [], payload: null }), {
    shouldMockEvents: true,
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Host onGenerator />
    </QueryClientProvider>,
  );
  await act(async () => {
    await emit("skill-ask-changed", { pending: true });
  });
  await new Promise((r) => setTimeout(r, 50));
  expect(toast.info).not.toHaveBeenCalled();
});
