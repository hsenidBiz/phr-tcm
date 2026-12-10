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
const titles: Record<string, string> = { a: "Alpha page", b: "Beta page", n: "Newcomer", "0-new": "Brand new" };
const view = (id: string): SkillPageView => ({
  id,
  title: titles[id] ?? "Beta page",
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
  expect(await screen.findByText(/No preview pages yet\. In a skill folder, ask an assistant: \/tcm:convert-skill <skill name>/)).toBeInTheDocument();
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

const sum = (id: string, title: string): SkillPageSummary => ({ id, title, skill: "s", sections: 1, defined_at: "2026-12-01T00:00:00Z", problem: null });
const tick = () => new Promise((r) => setTimeout(r, 30));

test("Remove removes the page the dialog was opened for, even if a new page sorts first meanwhile", async () => {
  let list = summaries;
  mock({ list_skill_previews: () => list });
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  await tick();
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  list = [sum("0-new", "Brand new"), ...summaries];
  await emit("skill-page-changed", { id: "0-new" });
  await waitFor(() => expect(screen.getByRole("button", { name: /Brand new/ })).toBeInTheDocument());
  // the dialog's heading and the page's own heading both still say Alpha
  expect(screen.getAllByRole("heading", { name: "Alpha page" })).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(count("remove_skill_preview")).toBe(1));
  expect(calls.find((c) => c.cmd === "remove_skill_preview")?.args).toEqual({ id: "a" });
});

test("the dialog does not come back by itself after the list empties and a page arrives", async () => {
  let list = summaries;
  mock({ list_skill_previews: () => list });
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  await tick();
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  list = [];
  await emit("skill-page-changed", { id: "a" });
  await screen.findByText(/No preview pages yet/);
  list = [sum("n", "Newcomer")];
  await emit("skill-page-changed", { id: "n" });
  expect(await screen.findByRole("heading", { name: "Newcomer" })).toBeInTheDocument();
  expect(screen.queryByText(/Remove this preview page\?/)).toBeNull();
});

test("Remove is disabled while the removal is pending", async () => {
  let release: () => void = () => {};
  const gate = new Promise<void>((r) => { release = r; });
  mockIPC(
    async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "list_skill_previews") return summaries;
      if (cmd === "read_skill_preview") return view((args as { id: string }).id);
      if (cmd === "remove_skill_preview") { await gate; return null; }
      return null;
    },
    { shouldMockEvents: true },
  );
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Remove" })).toBeDisabled());
  release();
  await waitFor(() => expect(screen.queryByText(/Remove this preview page\?/)).toBeNull());
});

test("removing the page on screen shows no read error for it", async () => {
  let list = summaries;
  let gone = false;
  // read_skill_preview succeeds until the page is gone
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "list_skill_previews") return list;
      if (cmd === "read_skill_preview") {
        const id = (args as { id: string }).id;
        if (gone && id === "a") throw "\"a\" is not a preview page";
        return view(id);
      }
      if (cmd === "remove_skill_preview") { gone = true; list = [summaries[1]]; return null; }
      return null;
    },
    { shouldMockEvents: true },
  );
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  expect(await screen.findByRole("heading", { name: "Beta page" })).toBeInTheDocument();
  await tick();
  expect(screen.queryByText(/is not a preview page/)).toBeNull();
});

test("an assistant removing the page on screen shows no read error for it either", async () => {
  let list = summaries;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "list_skill_previews") return list;
      if (cmd === "read_skill_preview") {
        const id = (args as { id: string }).id;
        if (list.every((p) => p.id !== id)) throw `"${id}" is not a preview page`;
        return view(id);
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  await tick();
  list = [summaries[1]];
  await emit("skill-page-changed", { id: "a" });
  expect(await screen.findByRole("heading", { name: "Beta page" })).toBeInTheDocument();
  await tick();
  expect(screen.queryByText(/is not a preview page/)).toBeNull();
});

test("the selection is kept across a list refresh", async () => {
  mock();
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  fireEvent.click(screen.getByRole("button", { name: /Beta page/ }));
  await screen.findByRole("heading", { name: "Beta page" });
  const before = count("list_skill_previews");
  await emit("skill-page-changed", { id: "a" });
  await waitFor(() => expect(count("list_skill_previews")).toBeGreaterThan(before));
  await tick();
  expect(screen.getByRole("heading", { name: "Beta page" })).toBeInTheDocument();
});

test("a read error shows the screen's own sentence", async () => {
  mock({
    read_skill_preview: () => {
      throw "This preview no longer matches the page format. Ask the assistant to define it again.";
    },
  });
  mount();
  expect(await screen.findByText("This preview no longer matches the page format. Ask the assistant to define it again.")).toBeInTheDocument();
});

test("a broken page with no title is named by its id in the list and the Remove dialog", async () => {
  mock({ list_skill_previews: () => [{ ...sum("broken-one", ""), problem: "bad" }], read_skill_preview: () => { throw "bad"; } });
  mount();
  expect(await screen.findByRole("button", { name: /broken-one/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Remove preview" }));
  expect(screen.getByRole("heading", { name: "broken-one" })).toBeInTheDocument();
});

test("block answers do not carry from one page to another", async () => {
  const confirmSection = {
    block: "confirm_dialog" as const, title: null, origin: { kind: "stand_in" as const }, problem: null,
    data: { block: "confirm_dialog" as const, question: "Publish it?", detail: null },
  };
  mock({});
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "list_skill_previews") return summaries;
      if (cmd === "read_skill_preview") return { ...view((args as { id: string }).id), sections: [confirmSection] };
      return null;
    },
    { shouldMockEvents: true },
  );
  mount();
  await screen.findByRole("heading", { name: "Alpha page" });
  fireEvent.click(screen.getByRole("button", { name: "Yes" }));
  expect(screen.getByText(/You answered: Yes/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: /Beta page/ }));
  await screen.findByRole("heading", { name: "Beta page" });
  expect(screen.queryByText(/You answered/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "No" }));
  fireEvent.click(screen.getByRole("button", { name: /Alpha page/ }));
  await screen.findByRole("heading", { name: "Alpha page" });
  expect(screen.queryByText(/You answered/)).toBeNull();
});
