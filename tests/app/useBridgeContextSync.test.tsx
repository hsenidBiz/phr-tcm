// An assistant's switch waits for this window to send the environment's
// settings, so taking an environment on sends them even when nothing they
// say has changed.

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, render, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { useBridgeContextSync } from "../../src/app/useBridgeContextSync";
import type { EnvListView } from "../../src/bindings";
import { adoptEnvironment } from "../../src/lib/environments";

const DEV = {
  id: "env-00000001", name: "Default", start_url: "", allowed_origins: [],
  db_id: "", test_environment: true, has_default_password: false,
};
const VIEW = { active: DEV.id, playwright_export: "", environments: [DEV] } as unknown as EnvListView;

afterEach(() => {
  clearMocks();
  localStorage.clear();
});

function Probe() {
  useBridgeContextSync({
    signedIn: true, org: "acme", project: "Web", bridgeProject: "Web",
    allProjects: false, pbi: null, suite: null, tourOpen: false,
  });
  return null;
}

test("taking on an environment sends its settings again though nothing changed", async () => {
  let pushes = 0;
  mockIPC((cmd) => {
    if (cmd === "set_bridge_context") pushes += 1;
    if (cmd === "env_list") return VIEW;
    if (cmd === "db_databases") return [];
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <Probe />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(pushes).toBeGreaterThan(0));
  // Let every start-up change settle.
  await act(() => new Promise((r) => setTimeout(r, 700)));
  const before = pushes;
  await act(async () => {
    await adoptEnvironment(VIEW);
  });
  await waitFor(() => expect(pushes).toBe(before + 1));
});

test("the first push naming a new environment names its database too", async () => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  localStorage.setItem("tcm-v2-env-db-reconciled", "1");
  const dev = { ...DEV, db_id: "dev-read" };
  const qa = { ...DEV, id: "env-00000002", name: "QA", db_id: "qa-read" };
  const pushes: { env: string; db: string | null }[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "set_bridge_context") {
      const a = args as { dbId: string | null; switches: { envId: string } };
      pushes.push({ env: a.switches.envId, db: a.dbId });
    }
    if (cmd === "env_list") return { ...VIEW, environments: [dev, qa] };
    if (cmd === "db_databases") return [{ id: "dev-read" }, { id: "qa-read" }];
    return null;
  });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <Probe />
    </QueryClientProvider>,
  );
  await waitFor(() => expect(pushes.some((p) => p.env === dev.id)).toBe(true));
  await act(async () => {
    await adoptEnvironment({ ...VIEW, active: qa.id, environments: [dev, qa] } as unknown as EnvListView);
  });
  await waitFor(() => expect(pushes.some((p) => p.env === qa.id)).toBe(true));
  expect(pushes.find((p) => p.env === qa.id)).toEqual({ env: qa.id, db: "qa-read" });
});
