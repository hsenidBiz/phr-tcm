import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { SkillPageSummary, SkillPageView } from "../../../src/bindings";
import SkillPreviews from "../../../src/screens/SkillPreviews";

const h = vi.hoisted(() => ({ copyText: vi.fn(async (_: string) => {}) }));
vi.mock("../../../src/lib/clipboard", () => ({ copyText: h.copyText }));
vi.mock("../../../src/lib/toast", () => ({ toast: { info: vi.fn(), error: vi.fn(), success: vi.fn() } }));

const summaries: SkillPageSummary[] = [
  { id: "a", title: "Alpha page", skill: "analyse-feature", sections: 3, defined_at: "2026-12-01T00:00:00Z", problem: null },
  { id: "b", title: "Beta page", skill: "design-feature", sections: 1, defined_at: "2026-12-01T00:00:00Z", problem: "A section is broken." },
];
const view = (id: string): SkillPageView => ({
  id,
  title: id === "a" ? "Alpha page" : "Beta page",
  skill: id === "a" ? "analyse-feature" : "design-feature",
  summary: null,
  installed: true,
  defined_at: "2026-12-01T00:00:00Z",
  sections: [],
});

let calls: { cmd: string; args: unknown }[] = [];
function mock(over: Record<string, () => unknown> = {}) {
  calls = [];
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (over[cmd]) return over[cmd]();
      if (cmd === "list_skill_previews") return summaries;
      if (cmd === "read_skill_preview") return view((args as { id: string }).id);
      if (cmd === "remove_skill_preview") return null;
      return null;
    },
    { shouldMockEvents: true },
  );
}
const count = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;
function mount() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SkillPreviews />
    </QueryClientProvider>,
  );
}

beforeEach(() => vi.clearAllMocks());
afterEach(() => clearMocks());

test("lists the pages, shows the first and opens another on click", async () => {
  mock();
  mount();
  expect(await screen.findByRole("heading", { name: "Alpha page" })).toBeInTheDocument();
  expect(screen.getByText("A section is broken.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: /Beta page/ }));
  expect(await screen.findByRole("heading", { name: "Beta page" })).toBeInTheDocument();
  expect(calls.filter((c) => c.cmd === "read_skill_preview").map((c) => c.args)).toContainEqual({ id: "b" });
  expect(screen.getByText("/tcm:convert-skill design-feature")).toBeInTheDocument();
});

test("a page-changed event reads the list again", async () => {
  mock();
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  const before = count("list_skill_previews");
  await new Promise((r) => setTimeout(r, 20));
  await emit("skill-page-changed", { id: "a" });
  await waitFor(() => expect(count("list_skill_previews")).toBeGreaterThan(before));
});

test("Remove preview asks first, then removes; Cancel removes nothing", async () => {
  mock();
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  expect(screen.getByText("Remove this preview page? The skill and its workspace files stay.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(count("remove_skill_preview")).toBe(0);
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(count("remove_skill_preview")).toBe(1));
  expect(calls.find((c) => c.cmd === "remove_skill_preview")?.args).toEqual({ id: "a" });
});

test("an empty list says how to make a page and copies the command", async () => {
  mock({ list_skill_previews: () => [] });
  mount();
  expect(await screen.findByText(/No preview pages yet\. Ask an assistant: \/tcm:convert-skill <skill name>/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Copy the convert-skill command" }));
  expect(h.copyText).toHaveBeenCalledWith("/tcm:convert-skill ");
});

test("a command error shows its own sentence", async () => {
  mock({
    list_skill_previews: () => {
      throw "Turn on Experimental features in Settings → General first.";
    },
  });
  mount();
  expect(await screen.findByText("Turn on Experimental features in Settings → General first.")).toBeInTheDocument();
});
