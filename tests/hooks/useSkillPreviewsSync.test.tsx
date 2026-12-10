// A preview page changed in Rust: the list and that page are read again.

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { render, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { useSkillPreviewsSync } from "../../src/hooks/useSkillPreviewsSync";
import { skillPreviewKeys } from "../../src/screens/SkillPreviews/queries";

afterEach(() => clearMocks());

function Probe() {
  useSkillPreviewsSync();
  return null;
}

test("skill-page-changed invalidates the list and that page only", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  const qc = new QueryClient();
  qc.setQueryData(skillPreviewKeys.list, [{ id: "a" }, { id: "b" }]);
  qc.setQueryData(skillPreviewKeys.page("a"), {});
  qc.setQueryData(skillPreviewKeys.page("b"), {});
  render(
    <QueryClientProvider client={qc}>
      <Probe />
    </QueryClientProvider>,
  );
  await new Promise((r) => setTimeout(r, 20));
  await emit("skill-page-changed", { id: "a" });
  await waitFor(() => {
    expect(qc.getQueryState(["skill-previews"])?.isInvalidated).toBe(true);
    expect(qc.getQueryState(["skill-previews", "a"])?.isInvalidated).toBe(true);
  });
  expect(qc.getQueryState(["skill-previews", "b"])?.isInvalidated).toBe(false);
});

test("a page that is gone from the list has its read query dropped, not refetched", async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  const qc = new QueryClient();
  qc.setQueryData(skillPreviewKeys.list, [{ id: "b" }]);
  qc.setQueryData(skillPreviewKeys.page("a"), {});
  qc.setQueryData(skillPreviewKeys.page("b"), {});
  render(
    <QueryClientProvider client={qc}>
      <Probe />
    </QueryClientProvider>,
  );
  await new Promise((r) => setTimeout(r, 20));
  await emit("skill-page-changed", { id: "a" });
  await waitFor(() => expect(qc.getQueryState(["skill-previews", "a"])).toBeUndefined());
  expect(qc.getQueryState(["skill-previews", "b"])).toBeDefined();
});
