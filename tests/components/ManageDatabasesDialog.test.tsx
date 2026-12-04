import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { DbDatabase } from "../../src/bindings";

const forgetLogin = vi.fn();
// Two environments share "dev-read"; a third uses the other database.
const ENVS = [
  { id: "env-1", name: "Default", db_id: "dev-read" },
  { id: "env-2", name: "QA", db_id: "dev-read" },
  { id: "env-3", name: "Other", db_id: "custom-1a2b3c4d" },
];
vi.mock("../../src/bindings", () => ({
  commands: {
    dbForgetLogin: (...a: unknown[]) => forgetLogin(...a),
    envList: async () => ({ status: "ok", data: { active: "env-1", playwright_export: "", environments: ENVS } }),
    dbDatabases: async () => [],
    dbRemoveCustom: vi.fn(),
    dbWriteVerdicts: async () => [],
    dbCheckWrite: vi.fn(),
  },
}));
const toastSuccess = vi.fn();
vi.mock("../../src/lib/toast", () => ({ toast: { success: (m: string) => toastSuccess(m), error: vi.fn() } }));

import { ManageDatabasesDialog } from "../../src/components/ManageDatabasesDialog";

const WITH_LOGIN: DbDatabase = {
  id: "dev-read",
  label: "Dev - read only",
  shipped: true,
  server: "sgdev01db02.cloud",
  port: 1433,
  database: "hrmmain",
  user: "reader",
  trust_cert: true,
  has_password: true,
  customised: false,
};
const NO_LOGIN: DbDatabase = {
  ...WITH_LOGIN,
  id: "custom-1a2b3c4d",
  label: "Staging",
  shipped: false,
  user: "",
  has_password: false,
  customised: true,
};

function open() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const spy = vi.spyOn(qc, "invalidateQueries");
  render(
    <QueryClientProvider client={qc}>
      <ManageDatabasesDialog databases={[WITH_LOGIN, NO_LOGIN]} onClose={vi.fn()} />
    </QueryClientProvider>,
  );
  return spy;
}

beforeEach(() => {
  forgetLogin.mockReset();
  toastSuccess.mockReset();
});

test("Remove login shows only on a row that has a saved login", () => {
  open();
  expect(screen.getByRole("button", { name: "Remove login for Dev - read only" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Remove login for Staging" })).toBeNull();
});

test("Cancel keeps the login and calls nothing", () => {
  open();
  fireEvent.click(screen.getByRole("button", { name: "Remove login for Dev - read only" }));
  expect(
    screen.getByText("Remove the saved login for Dev - read only? The database stays, so you can save a login again."),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(forgetLogin).not.toHaveBeenCalled();
  expect(screen.queryByText(/The database stays/)).toBeNull();
});

test("confirming removes that one database's login and refreshes the list", async () => {
  forgetLogin.mockResolvedValue({ status: "ok", data: { ...WITH_LOGIN, user: "", has_password: false } });
  const invalidate = open();
  fireEvent.click(screen.getByRole("button", { name: "Remove login for Dev - read only" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove login" }));
  await waitFor(() => expect(forgetLogin).toHaveBeenCalledWith("dev-read"));
  await waitFor(() => expect(toastSuccess).toHaveBeenCalledWith("Removed the login for Dev - read only."));
  expect(invalidate).toHaveBeenCalledWith({ queryKey: ["db-databases"] });
});

test("a refusal is shown on the row and nothing is toasted", async () => {
  forgetLogin.mockResolvedValue({ status: "error", error: "That database is not one the app knows." });
  open();
  fireEvent.click(screen.getByRole("button", { name: "Remove login for Dev - read only" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove login" }));
  expect(await screen.findByText("That database is not one the app knows.")).toBeInTheDocument();
  expect(toastSuccess).not.toHaveBeenCalled();
});

test("removing a login turns writes off in every environment that uses that database, active or not", async () => {
  forgetLogin.mockResolvedValue({ status: "ok", data: { ...WITH_LOGIN, user: "", has_password: false } });
  localStorage.setItem("tcm-v2-db-writes:env-1", "1");
  localStorage.setItem("tcm-v2-db-writes:env-2", "1");
  localStorage.setItem("tcm-v2-db-writes:env-3", "1");
  open();
  // The environments are in before the click.
  await waitFor(() => expect(screen.getByRole("button", { name: "Remove login for Dev - read only" })).toBeInTheDocument());
  await new Promise((r) => setTimeout(r, 50));
  fireEvent.click(screen.getByRole("button", { name: "Remove login for Dev - read only" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove login" }));
  await waitFor(() => expect(toastSuccess).toHaveBeenCalled());
  expect(localStorage.getItem("tcm-v2-db-writes:env-1")).toBeNull();
  expect(localStorage.getItem("tcm-v2-db-writes:env-2")).toBeNull();
  // An environment on another database keeps its switch.
  expect(localStorage.getItem("tcm-v2-db-writes:env-3")).toBe("1");
  localStorage.clear();
});
