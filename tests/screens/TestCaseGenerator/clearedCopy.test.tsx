import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { beforeEach, expect, test, vi } from "vitest";

const read = vi.hoisted(() => vi.fn());
const questions = vi.hoisted(() => vi.fn());
vi.mock("../../../src/bindings", async (orig) => {
  const mod = await orig<typeof import("../../../src/bindings")>();
  return { ...mod, commands: { ...mod.commands, skillWorkspaceFile: read, skillQuestionsRead: questions } };
});

import { ClearedCopy } from "../../../src/screens/TestCaseGenerator/clearedCopy";
import { generatorKeys, useQuestions, useWorkspaceFile } from "../../../src/screens/TestCaseGenerator/queries";

const STAMP = "20261211T093012Z";

beforeEach(() => {
  read.mockReset();
  questions.mockReset();
  read.mockResolvedValue({ status: "ok", data: "text" });
  questions.mockResolvedValue({ status: "ok", data: { questions: [] } });
});

function setup(stamp: string | null) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>
      <ClearedCopy.Provider value={stamp}>{children}</ClearedCopy.Provider>
    </QueryClientProvider>
  );
  return { client, wrapper };
}

test("a read outside a cleared copy passes null, inside it passes the stamp, under different keys", async () => {
  const bare = setup(null);
  const a = renderHook(() => useWorkspaceFile("org", "feature", "a.md"), { wrapper: bare.wrapper });
  await waitFor(() => expect(a.result.current.isSuccess).toBe(true));
  expect(read).toHaveBeenLastCalledWith("org", "feature", "a.md", null);

  const cleared = setup(STAMP);
  const b = renderHook(() => useWorkspaceFile("org", "feature", "a.md"), { wrapper: cleared.wrapper });
  await waitFor(() => expect(b.result.current.isSuccess).toBe(true));
  expect(read).toHaveBeenLastCalledWith("org", "feature", "a.md", STAMP);

  expect(bare.client.getQueryCache().getAll().map((q) => q.queryKey)).toEqual([generatorKeys.file("org", "feature", "a.md", null)]);
  expect(cleared.client.getQueryCache().getAll().map((q) => q.queryKey)).toEqual([generatorKeys.file("org", "feature", "a.md", STAMP)]);
});

test("a cleared copy never reads the questions page", async () => {
  const live = setup(null);
  renderHook(() => useQuestions("org", { kind: "workspace", feature: "f" }), { wrapper: live.wrapper });
  await waitFor(() => expect(questions).toHaveBeenCalledTimes(1));
  questions.mockClear();

  const cleared = setup(STAMP);
  const r = renderHook(() => useQuestions("org", { kind: "workspace", feature: "f" }), { wrapper: cleared.wrapper });
  await new Promise((res) => setTimeout(res, 50));
  expect(questions).not.toHaveBeenCalled();
  expect(r.result.current.fetchStatus).toBe("idle");
});

test("a cleared copy does not see the live feature's cached questions", async () => {
  const cleared = setup(STAMP);
  cleared.client.setQueryData(generatorKeys.questions("org", "workspace:f"), { questions: [{ id: "live" }] });
  const r = renderHook(() => useQuestions("org", { kind: "workspace", feature: "f" }), { wrapper: cleared.wrapper });
  await new Promise((res) => setTimeout(res, 50));
  expect(r.result.current.data).toBeUndefined();
  expect(questions).not.toHaveBeenCalled();
});

test("stampDate reads the stamp as UTC", async () => {
  const { stampDate } = await import("../../../src/screens/TestCaseGenerator/clearedCopy");
  expect(stampDate(STAMP).toISOString()).toBe("2026-12-11T09:30:12.000Z");
});
