import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { ClaudeState, FinderListing, InstallOutcome, KitRow, PickRow } from "../../../src/bindings";
import { SKILL_PROFILE_KEY } from "../../../src/lib/skillProfile";
import { toast } from "../../../src/lib/toast";
import SkillFinder from "../../../src/screens/SkillFinder";

vi.mock("../../../src/lib/clipboard", () => ({ copyText: vi.fn(async (_: string) => {}) }));
vi.mock("../../../src/lib/toast", () => ({ toast: { info: vi.fn(), error: vi.fn(), success: vi.fn() } }));

const FOOTER = "Skills install into Claude Code for your user. Start a new Claude Code session, or run /reload-plugins in an open one, to use them.";

const kit = (name: string, recommended_for: KitRow["recommended_for"], installed = false): KitRow => ({
  kit: name,
  marketplace: "phr-foundry",
  repo: "hsenidBiz/phr-foundry",
  description: `${name} description`,
  skills: [],
  on_foundry: true,
  installed,
  enabled: true,
  marketplace_known: true,
  recommended_for,
});
const pick = (plugin: string, marketplace: string, installed = false): PickRow => ({
  plugin,
  marketplace,
  repo: `${marketplace}/repo`,
  blurb: `${plugin} blurb`,
  installed,
  enabled: true,
  marketplace_known: true,
});

function listing(over: Partial<FinderListing> = {}, installedKits: string[] = [], installedPicks: string[] = []): FinderListing {
  return {
    profiles: [
      { profile: "Developer", label: "Developer", kits: ["org-standards", "dev-kit", "dba-kit"], pending: [] },
      { profile: "BusinessAnalyst", label: "Business Analyst", kits: ["org-standards", "ba-kit"], pending: [] },
      { profile: "Dba", label: "DBA", kits: ["org-standards", "dba-kit"], pending: [] },
      { profile: "Qa", label: "QA", kits: ["org-standards"], pending: ["Test case generation kit"] },
    ],
    kits: [
      kit("org-standards", ["Developer", "BusinessAnalyst", "Dba", "Qa"]),
      kit("dev-kit", ["Developer"]),
      kit("ba-kit", ["BusinessAnalyst"]),
      kit("dba-kit", ["Developer", "Dba"]),
    ].map((k) => ({ ...k, installed: installedKits.includes(k.kit) })),
    pending: [{ label: "Test case generation kit", recommended_for: ["Qa"] }],
    picks: [pick("superpowers", "claude-plugins-official"), pick("ui-ux-pro-max", "ui-ux-pro-max-skill"), pick("unslop", "heydamir")].map((p) => ({
      ...p,
      installed: installedPicks.includes(p.plugin),
    })),
    claude: { kind: "Ready", version: "2.1.290", desktop: false },
    writes_refused: null,
    text_note: null,
    ...over,
  };
}

const ok = (plugin: string, marketplace = "phr-foundry"): InstallOutcome => ({ plugin, marketplace, ok: true, message: `${plugin} added.`, terminal_command: null });

let calls: { cmd: string; args: unknown }[] = [];
function mock(l: FinderListing, over: Record<string, (args: unknown) => unknown> = {}) {
  calls = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (over[cmd]) return over[cmd](args);
    if (cmd === "skill_finder_list") return l;
    if (cmd === "skill_finder_install") return ok((args as { plugin: string }).plugin);
    if (cmd === "skill_finder_install_profile") return [];
    if (cmd === "skill_finder_uninstall")
      return { plugin: (args as { plugin: string }).plugin, marketplace: "x", ok: true, message: `Removed ${(args as { plugin: string }).plugin}.`, terminal_command: null };
    return null;
  });
}
const writes = () => calls.filter((c) => c.cmd !== "skill_finder_list");
function mount() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SkillFinder />
    </QueryClientProvider>,
  );
}
const pickProfile = (name: string) => fireEvent.click(screen.getByRole("radio", { name }));
const addButtons = () => screen.getAllByRole("button").filter((b) => /^Add/.test(b.getAttribute("aria-label") ?? b.textContent ?? ""));

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
});
afterEach(() => clearMocks());

test("no_profile_asks_for_one", async () => {
  mock(listing());
  mount();
  expect(await screen.findByText("Pick your profile to see what's recommended.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Add recommended/ })).toBeNull();
  expect(screen.getByText(FOOTER)).toBeInTheDocument();
});

test("switching_profile_moves_badges_and_count", async () => {
  mock(listing());
  mount();
  await screen.findByRole("radio", { name: "Developer" });
  pickProfile("Developer");
  expect(await screen.findByRole("button", { name: "Add recommended skills (3)" })).toBeInTheDocument();
  expect(screen.getAllByText("Recommended")).toHaveLength(3);
  pickProfile("Business Analyst");
  expect(await screen.findByRole("button", { name: "Add recommended skills (2)" })).toBeInTheDocument();
  expect(JSON.parse(localStorage.getItem(SKILL_PROFILE_KEY) ?? "null")).toBe("BusinessAnalyst");
});

test("installed_kits_lower_the_count_and_all_added_says_so", async () => {
  localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify("Developer"));
  mock(listing({}, ["dev-kit"]));
  const { unmount } = mount();
  expect(await screen.findByRole("button", { name: "Add recommended skills (2)" })).toBeInTheDocument();
  unmount();
  clearMocks();
  mock(listing({}, ["org-standards", "dev-kit", "dba-kit"]));
  mount();
  expect(await screen.findByText("All recommended skills are added")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Add recommended/ })).toBeNull();
});

test("qa_shows_the_pending_kit_without_a_button", async () => {
  mock(listing());
  mount();
  await screen.findByRole("radio", { name: "QA" });
  pickProfile("QA");
  expect(await screen.findByRole("button", { name: "Add recommended skills (1)" })).toBeInTheDocument();
  const title = screen.getByText("Test case generation kit");
  expect(screen.getByText("Not on phr-foundry yet")).toBeInTheDocument();
  const card = title.closest("div.rounded-md") as HTMLElement;
  expect(within(card).queryByRole("button")).toBeNull();
});

test("add_recommended_confirms_then_runs_the_profile", async () => {
  localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify("Developer"));
  mock(listing());
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add recommended skills (3)" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText("Add to Claude Code?")).toBeInTheDocument();
  for (const name of ["org-standards", "dev-kit", "dba-kit"]) expect(within(dialog).getByText(new RegExp(`^${name} from`))).toBeInTheDocument();
  expect(writes()).toHaveLength(0);
  fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "skill_finder_install_profile")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "skill_finder_install_profile")?.args).toEqual({ profile: "Developer" });
});

test("add_and_remove_each_confirm_first", async () => {
  mock(listing({}, [], ["superpowers"]));
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add ba-kit" }));
  let dialog = await screen.findByRole("dialog");
  expect(writes()).toHaveLength(0);
  fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "skill_finder_install")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "skill_finder_install")?.args).toEqual({ marketplace: "phr-foundry", plugin: "ba-kit" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

  calls = calls.filter(() => false);
  fireEvent.click(screen.getByRole("button", { name: "Remove superpowers" }));
  dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText("Remove superpowers from Claude Code?")).toBeInTheDocument();
  expect(writes()).toHaveLength(0);
  fireEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(calls.filter((c) => c.cmd === "skill_finder_uninstall")).toHaveLength(1));
  expect(calls.find((c) => c.cmd === "skill_finder_uninstall")?.args).toEqual({ marketplace: "claude-plugins-official", plugin: "superpowers" });
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Removed superpowers."));
});

test("missing_claude_disables_every_add", async () => {
  localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify("Developer"));
  mock(listing({ claude: { kind: "Missing" } as ClaudeState }));
  mount();
  expect(await screen.findByText("Claude Code isn't installed on this computer.")).toBeInTheDocument();
  const buttons = addButtons();
  expect(buttons.length).toBeGreaterThan(0);
  for (const b of buttons) expect(b).toBeDisabled();
});

test("too_old_shows_the_version_and_disables_add", async () => {
  mock(listing({ claude: { kind: "TooOld", version: "2.1.220", desktop: false } }));
  mount();
  expect(await screen.findByText("Update Claude Code to add skills from here.")).toBeInTheDocument();
  expect(screen.getByText("You have 2.1.220; 2.1.287 or later is needed.")).toBeInTheDocument();
  expect(addButtons().length).toBeGreaterThan(0);
  for (const b of addButtons()) expect(b).toBeDisabled();
});

test("a_development_build_disables_add_with_the_sentence", async () => {
  const sentence = "A development build never changes Claude Code's settings.";
  mock(listing({ writes_refused: sentence }));
  mount();
  expect(await screen.findByText(sentence)).toBeInTheDocument();
  expect(addButtons().length).toBeGreaterThan(0);
  for (const b of addButtons()) expect(b).toBeDisabled();
});

test("unreadable_shows_its_sentence", async () => {
  const sentence = "Claude Code didn't answer, so TCM can't tell which skills are added. Settings → Logs has the details.";
  mock(listing({ claude: { kind: "Unreadable" } }));
  mount();
  expect(await screen.findByText(sentence)).toBeInTheDocument();
  expect(addButtons().length).toBeGreaterThan(0);
  for (const b of addButtons()) expect(b).toBeDisabled();
});

test("partial_add_names_the_failed_kit", async () => {
  localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify("Developer"));
  const sentence = "dev-kit could not be added to Claude Code. Settings → Logs has the details.";
  mock(listing(), {
    skill_finder_install_profile: () => [ok("org-standards"), { plugin: "dev-kit", marketplace: "phr-foundry", ok: false, message: sentence, terminal_command: null }, ok("dba-kit")],
  });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add recommended skills (3)" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Added org-standards and dba-kit."));
  expect(toast.error).toHaveBeenCalledWith(sentence);
});

test("a_terminal_outcome_shows_on_its_card", async () => {
  mock(listing(), {
    skill_finder_install: () => ({ plugin: "ba-kit", marketplace: "phr-foundry", ok: false, message: "ba-kit runs its own install command, so add it from a terminal:", terminal_command: "claude plugin install ba-kit@phr-foundry" }),
  });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add ba-kit" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Add" }));
  expect(await screen.findByText("claude plugin install ba-kit@phr-foundry")).toBeInTheDocument();
  expect(screen.getByText("ba-kit runs its own install command, so add it from a terminal:")).toBeInTheDocument();
});

test("a_command_error_goes_to_a_toast", async () => {
  mock(listing(), {
    skill_finder_install: () => {
      throw "Another skill is being added or removed. Try again when it finishes.";
    },
  });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add ba-kit" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("Another skill is being added or removed. Try again when it finishes."));
});

test("offline_shows_the_note_and_keeps_add", async () => {
  const note = "phr-foundry could not be reached, so the kits shown are the ones TCM knows.";
  mock(listing({ text_note: note }));
  mount();
  expect(await screen.findByText(note)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Add ba-kit" })).toBeEnabled();
});

test("refresh_asks_for_a_fresh_listing", async () => {
  mock(listing());
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Refresh" }));
  await waitFor(() => expect(calls.some((c) => c.cmd === "skill_finder_list" && (c.args as { refresh: boolean }).refresh)).toBe(true));
});

test("a_change_in_flight_keeps_the_dialog_open_and_refresh_off", async () => {
  mock(listing(), { skill_finder_install: () => new Promise(() => {}) });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add ba-kit" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(within(dialog).getByRole("button", { name: "Adding" })).toBeDisabled());
  expect(within(dialog).getByRole("button", { name: "Cancel" })).toBeDisabled();
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  fireEvent.keyDown(document, { key: "Escape" });
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Refresh" })).toBeDisabled();
});

test("an_empty_add_recommended_result_says_so", async () => {
  localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify("Developer"));
  mock(listing());
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add recommended skills (3)" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(toast.info).toHaveBeenCalledWith("Nothing was added. Everything recommended is already there."));
});
