// A switch, a copy or an import in Rust reaches the screens through one
// event: the per-environment queries are read again, the list too. An
// assistant's switch is also finished here, as the Environment card finishes
// the person's: the database first, then the active environment.

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useEnvironmentChangeSync } from "../../src/hooks/useEnvironmentChangeSync";
import { activeEnvIdSnapshot, setActiveEnvId, subscribeActiveEnv } from "../../src/lib/activeEnv";
import { selectedDbSnapshot } from "../../src/lib/dbServer";
import { loadEnvironments } from "../../src/lib/environments";
import { toast } from "../../src/lib/toast";

vi.mock("../../src/lib/toast", () => ({ toast: { info: vi.fn(), error: vi.fn(), success: vi.fn() } }));

const env = (id: string, name: string, db: string) => ({
  id, name, start_url: "", allowed_origins: [], db_id: db, test_environment: true, has_default_password: false,
});
const DEV = env("env-00000001", "Default", "dev-read");
const QA = env("env-00000002", "QA", "qa-read");
const UAT = env("env-00000003", "UAT", "uat-read");
const ALL = [DEV, QA, UAT];

beforeEach(() => {
  localStorage.setItem("tcm-v2-db-selected", "dev-read");
  localStorage.setItem("tcm-v2-env-db-reconciled", "1");
  setActiveEnvId(DEV.id);
});

afterEach(() => {
  clearMocks();
  localStorage.clear();
  vi.clearAllMocks();
});

function Probe() {
  useEnvironmentChangeSync();
  return null;
}

/** Rust's side: `active` is what `env_list` answers, and can be made to fail. */
function mock() {
  const state = { active: DEV.id, fail: false, lists: 0 };
  mockIPC(
    (cmd) => {
      if (cmd === "db_databases") return [{ id: "dev-read" }, { id: "qa-read" }, { id: "uat-read" }];
      if (cmd === "env_list") {
        state.lists += 1;
        if (state.fail) throw "The environments could not be read.";
        return { active: state.active, playwright_export: "", environments: ALL };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return state;
}

async function mount(qc = new QueryClient()) {
  render(
    <QueryClientProvider client={qc}>
      <Probe />
    </QueryClientProvider>,
  );
  await new Promise((r) => setTimeout(r, 20));
  return qc;
}

const switched = (env_id: string, by_assistant: string | null, allow_failed: string[] = []) =>
  emit("autorun-environment-changed", { env_id, by_assistant, allow_failed });

test("the person's switch resets per-environment queries and refreshes the list, without a toast", async () => {
  mock();
  const qc = new QueryClient();
  qc.setQueryData(["autorun-script", 5], { steps: [] });
  qc.setQueryData(["test-files", "o", "p"], []);
  qc.setQueryData(["environments"], { active: "a" });
  await mount(qc);
  await switched(QA.id, null);
  await waitFor(() => expect(qc.getQueryData(["autorun-script", 5])).toBeUndefined());
  expect(qc.getQueryData(["test-files", "o", "p"])).toEqual([]);
  expect(qc.getQueryState(["environments"])?.isInvalidated).toBe(true);
  expect(toast.info).not.toHaveBeenCalled();
  expect(toast.error).not.toHaveBeenCalled();
});

test("an assistant's switch saves the database before the environment moves, then forgets and says so once", async () => {
  const state = mock();
  const qc = new QueryClient();
  qc.setQueryData(["autorun-script", 5], { steps: [] });
  qc.setQueryData(["environments"], { active: DEV.id, environments: ALL });
  const dbWhenMoved: string[] = [];
  const stop = subscribeActiveEnv(() => {
    if (activeEnvIdSnapshot() === QA.id) dbWhenMoved.push(selectedDbSnapshot());
  });
  await mount(qc);
  state.active = QA.id;
  await switched(QA.id, "Assistant 2");

  await waitFor(() => expect(toast.info).toHaveBeenCalledTimes(1));
  stop();
  expect(toast.info).toHaveBeenCalledWith("Assistant 2 switched the environment to QA");
  expect(toast.error).not.toHaveBeenCalled();
  expect(activeEnvIdSnapshot()).toBe(QA.id);
  expect(dbWhenMoved.length).toBeGreaterThan(0);
  expect(new Set(dbWhenMoved)).toEqual(new Set(["qa-read"]));
  expect(qc.getQueryData<{ active: string }>(["environments"])?.active).toBe(QA.id);
  // The list was taken, not merely marked to be read again.
  expect(qc.getQueryState(["environments"])?.isInvalidated).toBe(false);
  await waitFor(() => expect(qc.getQueryData(["autorun-script", 5])).toBeUndefined());
});

test("AI tools that could not be updated are named in an error toast", async () => {
  const state = mock();
  await mount();
  state.active = QA.id;
  await switched(QA.id, "Assistant 2", ["Claude Code"]);
  await waitFor(() =>
    expect(toast.error).toHaveBeenCalledWith(
      "Could not update Claude Code to match QA - see Run changes without asking.",
    ),
  );
  expect(toast.info).toHaveBeenCalledTimes(1);
});

test("a list that cannot be read is said and nothing is thrown", async () => {
  const state = mock();
  const qc = new QueryClient();
  qc.setQueryData(["autorun-script", 5], { steps: [] });
  await mount(qc);
  state.active = QA.id;
  state.fail = true;
  await switched(QA.id, "Assistant 2");
  await waitFor(() => expect(toast.error).toHaveBeenCalledTimes(1));
  expect(vi.mocked(toast.error).mock.calls[0][0]).toContain("The environments could not be read.");
  expect(toast.info).not.toHaveBeenCalled();
  // The other environment's data is still not shown.
  await waitFor(() => expect(qc.getQueryData(["autorun-script", 5])).toBeUndefined());
});

test("two switches in a row end on the last environment, each named by its own event", async () => {
  const state = mock();
  await mount();
  state.active = QA.id;
  const first = switched(QA.id, "Assistant 2");
  state.active = UAT.id;
  await Promise.all([first, switched(UAT.id, "Assistant 3")]);
  await waitFor(() => expect(toast.info).toHaveBeenCalledTimes(2));
  expect(vi.mocked(toast.info).mock.calls).toEqual([
    ["Assistant 2 switched the environment to QA"],
    ["Assistant 3 switched the environment to UAT"],
  ]);
  expect(activeEnvIdSnapshot()).toBe(UAT.id);
  expect(selectedDbSnapshot()).toBe("uat-read");
});

test("an environment no longer in the list is not given another one's name", async () => {
  const state = mock();
  await mount();
  state.active = QA.id;
  await switched("env-gone", "Assistant 2", ["Claude Code"]);
  await waitFor(() => expect(toast.info).toHaveBeenCalledWith("Assistant 2 switched the environment"));
  expect(toast.error).toHaveBeenCalledWith(
    "Could not update Claude Code to match this environment - see Run changes without asking.",
  );
  expect(activeEnvIdSnapshot()).toBe(QA.id);
});

test("AI tools that could not be updated are still named when the list cannot be read", async () => {
  const state = mock();
  await mount();
  state.fail = true;
  await switched(QA.id, "Assistant 2", ["Claude Code"]);
  await waitFor(() =>
    expect(toast.error).toHaveBeenCalledWith(
      "Could not update Claude Code to match this environment - see Run changes without asking.",
    ),
  );
  expect(toast.error).toHaveBeenCalledTimes(2);
});

test("a list read by another screen mid-switch saves the database before the environment moves", async () => {
  const state = mock();
  const dbWhenMoved: string[] = [];
  const stop = subscribeActiveEnv(() => {
    if (activeEnvIdSnapshot() === QA.id) dbWhenMoved.push(selectedDbSnapshot());
  });
  state.active = QA.id;
  await loadEnvironments();
  stop();
  expect(dbWhenMoved).toEqual(["qa-read"]);
});
