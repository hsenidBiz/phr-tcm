import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, renderHook, waitFor } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { afterEach, expect, test } from "vitest";
import {
  EXPERIMENTAL_SECTIONS,
  isExperimental,
  publishExperimental,
  resetExperimentalStore,
  setExperimentalForTest,
  useExperimental,
  usePublishExperimental,
} from "../../src/lib/experimental";

afterEach(() => {
  resetExperimentalStore();
  clearMocks();
});

test("reads off until the settings answer", () => {
  expect(isExperimental()).toBe(false);
  publishExperimental(true, false);
  expect(isExperimental()).toBe(false);
  publishExperimental(true, true);
  expect(isExperimental()).toBe(true);
});

test("the hook follows the store", () => {
  const { result } = renderHook(() => useExperimental());
  expect(result.current).toBe(false);
  act(() => setExperimentalForTest(true));
  expect(result.current).toBe(true);
});

test("the publisher reads app_settings.experimental", async () => {
  mockIPC((cmd) => (cmd === "get_app_settings" ? { experimental: true } : undefined));
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) =>
    createElement(QueryClientProvider, { client }, children);
  renderHook(() => usePublishExperimental(), { wrapper });
  await waitFor(() => expect(isExperimental()).toBe(true));
});

test("the experimental sections are the generator, Skill previews and the Skill Finder", () => {
  expect(EXPERIMENTAL_SECTIONS).toEqual(["test-case-generator", "skill-previews", "skill-finder"]);
});
