import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import SkillsCard from "../../../src/components/settings/SkillsCard";
import { resetExperimentalStore, setExperimentalForTest } from "../../../src/lib/experimental";
import { toast } from "../../../src/lib/toast";

const { openDialog } = vi.hoisted(() => ({ openDialog: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: openDialog }));
vi.mock("../../../src/lib/toast", () => ({
  toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() },
}));

const LIST_FAILED = "The skill list could not be loaded. Check your connection and try Refresh. Settings → Logs has the details.";

function row(over: Record<string, unknown> = {}) {
  return {
    kit: "qa-kit",
    name: "phx-a",
    source: "Foundry",
    commit: "abcdef1234567",
    installed: true,
    update_available: false,
    tcm: { state: "ready" },
    missing: false,
    description: null,
    screen: null,
    tools: ["draw_journeys", "skill_setup"],
    ui_blocks: ["review_panel"],
    ...over,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  setExperimentalForTest(true);
});
afterEach(() => {
  resetExperimentalStore();
  vi.unstubAllEnvs();
  localStorage.removeItem("tcm-v2-dev-capture");
});

function renderIt() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <SkillsCard />
    </QueryClientProvider>,
  );
}

type Handler = (cmd: string, args: unknown) => unknown;
function ipc(over: Handler = () => undefined, installed: unknown[] = [row()], available: unknown[] = []) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    const r = over(cmd, args);
    if (r !== undefined) return r;
    if (cmd === "skills_list_installed") return installed;
    if (cmd === "skills_list_available") return available;
    return null;
  });
  return calls;
}

test("hidden while Experimental is off", async () => {
  setExperimentalForTest(false);
  const calls = ipc();
  renderIt();
  expect(screen.queryByRole("heading", { name: "Skills" })).toBeNull();
  await new Promise((r) => setTimeout(r, 50));
  expect(calls.filter((c) => c.cmd.startsWith("skills_"))).toEqual([]);
});

test("a ready skill says so and lists the tools TCM uses for it", async () => {
  ipc();
  renderIt();
  expect(await screen.findByText("Ready for TCM")).toBeInTheDocument();
  expect(screen.getByText("Uses: draw_journeys, skill_setup")).toBeInTheDocument();
  expect(screen.getByText("Shows: review_panel")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Remove phx-a" })).toBeInTheDocument();
});

test("a skill whose scripts TCM does not cover says why", async () => {
  ipc(undefined, [
    row({
      tcm: { state: "not_ready", reason: "The skill calls scripts/workspace.py rebuild, which Test Case Manager does not replace yet." },
      tools: [],
      ui_blocks: [],
    }),
  ]);
  renderIt();
  expect(
    await screen.findByText(
      "Not ready for TCM: The skill calls scripts/workspace.py rebuild, which Test Case Manager does not replace yet.",
    ),
  ).toBeInTheDocument();
  expect(screen.queryByText("Ready for TCM")).toBeNull();
});

test("a skill with no TCM tools says so", async () => {
  ipc(undefined, [row({ tcm: { state: "no_tools" }, tools: [], ui_blocks: [] })]);
  renderIt();
  expect(await screen.findByText("No TCM tools")).toBeInTheDocument();
});

test("a skill not installed shows no TCM line", async () => {
  ipc(undefined, [], [row({ installed: false, tcm: null, tools: [], ui_blocks: [] })]);
  renderIt();
  expect(await screen.findByRole("button", { name: "Install phx-a" })).toBeInTheDocument();
  expect(screen.queryByText(/for TCM|No TCM tools/)).toBeNull();
});

test("install calls Rust and shows the new installed list", async () => {
  const calls = ipc(
    (cmd) => (cmd === "skills_install" ? [row({ name: "phx-b" })] : undefined),
    [],
    [row({ name: "phx-b", installed: false })],
  );
  renderIt();
  fireEvent.click(await screen.findByRole("button", { name: "Install phx-b" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "skills_install")).toBe(true));
  expect(calls.find((c) => c.cmd === "skills_install")?.args).toEqual({ kit: "qa-kit", name: "phx-b" });
  expect(await screen.findByRole("button", { name: "Remove phx-b" })).toBeInTheDocument();
});

test("update shows only when the listing says one is available", async () => {
  const installed = [row({ update_available: false }), row({ name: "phx-z" })];
  ipc(undefined, installed, [row({ installed: true, update_available: true })]);
  renderIt();
  expect(await screen.findByRole("button", { name: "Update phx-a" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Update phx-z" })).toBeNull();
});

test("no Update button when the listing has no newer copy", async () => {
  ipc(undefined, [row({ update_available: false })], [row({ installed: true, update_available: false })]);
  renderIt();
  await screen.findByRole("button", { name: "Remove phx-a" });
  await waitFor(() => expect(screen.queryByText("No other skills on phr-foundry.")).toBeInTheDocument());
  expect(screen.queryByRole("button", { name: "Update phx-a" })).toBeNull();
});

test("an offered skill shows its kit without a dangling separator", async () => {
  ipc(undefined, [], [row({ name: "phx-b", installed: false, commit: null })]);
  renderIt();
  const kit = await screen.findByText("qa-kit");
  expect(kit.textContent).toBe("qa-kit");
});

test("a listing failure shows Rust's sentence and keeps the installed list", async () => {
  ipc((cmd) => {
    if (cmd === "skills_list_available") throw LIST_FAILED;
  });
  renderIt();
  expect((await screen.findByRole("alert")).textContent).toContain(LIST_FAILED);
  expect(screen.getByRole("button", { name: "Remove phx-a" })).toBeInTheDocument();
});

test("Refresh asks again past the cache", async () => {
  const calls = ipc();
  renderIt();
  fireEvent.click(await screen.findByRole("button", { name: "Refresh the skill list" }));
  await waitFor(() =>
    expect(calls.some((c) => c.cmd === "skills_list_available" && (c.args as { refresh: boolean }).refresh)).toBe(true),
  );
});

test("adding a local folder reports added and skipped", async () => {
  openDialog.mockResolvedValue("C:\\skills");
  const calls = ipc((cmd) =>
    cmd === "skills_add_local" ? { added: ["phx-c"], skipped: [{ name: "phx-d", reason: "R" }] } : undefined,
  );
  renderIt();
  fireEvent.click(await screen.findByRole("button", { name: "Add a local folder" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Added phx-c."));
  expect(calls.find((c) => c.cmd === "skills_add_local")?.args).toEqual({ path: "C:\\skills" });
  expect(toast.warning).toHaveBeenCalledWith("R");
});

test("a local add that fails after part of it worked still refreshes the lists", async () => {
  openDialog.mockResolvedValue("C:\\skills");
  const calls = ipc((cmd) => {
    if (cmd === "skills_add_local") throw "Could not finish.";
  });
  renderIt();
  fireEvent.click(await screen.findByRole("button", { name: "Add a local folder" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("Could not finish."));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "skills_list_installed").length).toBeGreaterThan(1));
});

test("the empty offer list names phr-foundry", async () => {
  ipc();
  renderIt();
  expect(await screen.findByText("No other skills on phr-foundry.")).toBeInTheDocument();
});

test("no button label ends in dots", async () => {
  ipc(undefined, [row({ update_available: true })], [row({ name: "phx-b", installed: false })]);
  renderIt();
  await screen.findByRole("button", { name: "Install phx-b" });
  for (const b of screen.getAllByRole("button")) {
    expect(b.getAttribute("aria-label") ?? b.textContent ?? "").not.toMatch(/(\.\.\.|…)$/);
    expect(b.textContent ?? "").not.toMatch(/(\.\.\.|…)$/);
  }
});
