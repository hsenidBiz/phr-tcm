import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { ClaudeState, FinderListing } from "../../../src/bindings";
import { SKILL_PROFILE_KEY } from "../../../src/lib/skillProfile";
import { toast } from "../../../src/lib/toast";
import SkillFinder from "../../../src/screens/SkillFinder";
import { kit, listing, official, ok, pick } from "./fixtures";

vi.mock("../../../src/lib/clipboard", () => ({ copyText: vi.fn(async (_: string) => {}) }));
vi.mock("../../../src/lib/toast", () => ({ toast: { info: vi.fn(), error: vi.fn(), success: vi.fn() } }));

const FOOTER = "Skills work in Claude Code, VS Code and Claude Desktop's Code tab. Start a new session to use them.";
const MISSING = "Neither Claude Code nor Claude Desktop was found on this computer. Install either one, then choose Refresh.";

let calls: { cmd: string; args: unknown }[] = [];
function mock(l: FinderListing, over: Record<string, (args: unknown) => unknown> = {}) {
  calls = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (over[cmd]) return over[cmd](args);
    const plugin = (args as { plugin?: string }).plugin ?? "";
    if (cmd === "skill_finder_list") return l;
    if (cmd === "skill_finder_install") return ok(plugin);
    if (cmd === "skill_finder_install_profile") return [];
    if (cmd === "skill_finder_uninstall") return { ...ok(plugin), message: `Removed ${plugin}.` };
    return null;
  });
}
const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const writes = () => calls.filter((c) => /skill_finder_(install|uninstall)/.test(c.cmd));
function mount() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SkillFinder />
    </QueryClientProvider>,
  );
}
const useRole = (role: string) => localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify(role));
const recommended = () => screen.getByRole("region", { name: "Recommended" });
const browseArea = () => screen.getByRole("region", { name: "Browse skills" });
const count = () => within(browseArea()).getByRole("status").textContent;
const cards = () => within(browseArea()).queryAllByRole("heading", { level: 3 }).map((h) => h.textContent);
const search = (text: string) => fireEvent.change(screen.getByRole("textbox", { name: "Search skills" }), { target: { value: text } });
const filter = (name: string) => fireEvent.click(within(screen.getByRole("group", { name: "Filter skills" })).getByRole("button", { name }));
const choose = (select: string, option: string) => {
  fireEvent.click(screen.getByRole("combobox", { name: select }));
  fireEvent.click(screen.getByRole("option", { name: option }));
};
const openDetails = (name: string) => {
  const button = within(browseArea()).getByRole("button", { name });
  button.focus();
  fireEvent.click(button);
  return screen.getByRole("dialog", { name });
};
const addButtons = () => screen.getAllByRole("button").filter((b) => /^Add /.test(b.getAttribute("aria-label") ?? b.textContent ?? ""));
const confirmAdd = async () => fireEvent.click(within(await screen.findByRole("dialog", { name: "Add to Claude?" })).getByRole("button", { name: "Add" }));
const many = (n: number) => Array.from({ length: n }, (_, i) => official(`plug-${String(i).padStart(3, "0")}`));

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
});
afterEach(() => clearMocks());

test("no_role_asks_for_one", async () => {
  mock(listing());
  mount();
  expect(await screen.findByText("Choose your role to see what's recommended.")).toBeInTheDocument();
  expect(screen.getByRole("combobox", { name: "Role" })).toHaveTextContent("Choose your role");
  expect(screen.queryByRole("button", { name: /Add all recommended/ })).toBeNull();
  expect(screen.getByText(FOOTER)).toBeInTheDocument();
});

test("changing_role_moves_the_rows_badges_and_count_and_is_remembered", async () => {
  mock(listing());
  mount();
  await screen.findByRole("combobox", { name: "Role" });
  choose("Role", "Developer");
  expect(screen.getByRole("button", { name: "Add all recommended (3)" })).toBeInTheDocument();
  expect(within(recommended()).getByText("dev-kit description")).toBeInTheDocument();
  expect(screen.getAllByText("Recommended")).toHaveLength(3);
  choose("Role", "Business Analyst");
  expect(screen.getByRole("button", { name: "Add all recommended (2)" })).toBeInTheDocument();
  expect(within(recommended()).queryByText("dev-kit")).toBeNull();
  expect(JSON.parse(localStorage.getItem(SKILL_PROFILE_KEY) ?? "null")).toBe("BusinessAnalyst");
});

test("installed_kits_lower_the_count_and_all_added_says_so", async () => {
  useRole("Developer");
  mock(listing({}, ["dev-kit"]));
  const { unmount } = mount();
  expect(await screen.findByRole("button", { name: "Add all recommended (2)" })).toBeInTheDocument();
  unmount();
  clearMocks();
  mock(listing({}, ["org-standards", "dev-kit", "dba-kit"]));
  mount();
  expect(await screen.findByText("All added")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Add all recommended/ })).toBeNull();
});

test("qa_shows_the_kit_on_its_way_without_a_button", async () => {
  useRole("Qa");
  mock(listing());
  mount();
  const title = await screen.findByText("Test case generation kit");
  const row = title.closest("li") as HTMLElement;
  expect(within(row).getByText("Not on phr-foundry yet")).toBeInTheDocument();
  expect(within(row).queryByRole("button")).toBeNull();
});

test("add_all_confirms_then_runs_the_profile", async () => {
  useRole("Developer");
  mock(listing({ official: [official("acme")] }));
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add all recommended (3)" }));
  const dialog = await screen.findByRole("dialog", { name: "Add to Claude?" });
  for (const name of ["org-standards", "dev-kit", "dba-kit"]) expect(within(dialog).getByText(new RegExp(`^${name} from`))).toBeInTheDocument();
  expect(within(dialog).queryByText(/acme/)).toBeNull();
  expect(writes()).toHaveLength(0);
  await confirmAdd();
  await waitFor(() => expect(sent("skill_finder_install_profile")).toHaveLength(1));
  expect(sent("skill_finder_install_profile")[0].args).toEqual({ profile: "Developer" });
  await waitFor(() => expect(toast.info).toHaveBeenCalledWith("Nothing was added. Everything recommended is already there."));
});

test("a_card_adds_after_confirming", async () => {
  mock(listing({ official: [official("acme", { title: "Acme Docs" })] }));
  mount();
  fireEvent.click(await within(await screen.findByRole("region", { name: "Browse skills" })).findByRole("button", { name: "Add Acme Docs" }));
  expect(writes()).toHaveLength(0);
  await confirmAdd();
  await waitFor(() => expect(sent("skill_finder_install")).toHaveLength(1));
  expect(sent("skill_finder_install")[0].args).toEqual({ marketplace: "claude-plugins-official", plugin: "acme" });
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Added acme."));
});

test("the_confirm_names_who_publishes_one_from_anthropics_list", async () => {
  mock(listing({ official: [official("theirs", { author: "Adobe" }), official("nobody", { author: null }), official("ours", { author: "Anthropic" })] }));
  mount();
  const ask = async (name: string) => {
    fireEvent.click(await screen.findByRole("button", { name: `Add ${name}` }));
    return screen.getByRole("dialog", { name: "Add to Claude?" });
  };
  const close = (d: HTMLElement) => fireEvent.click(within(d).getByRole("button", { name: "Cancel" }));
  let dialog = await ask("theirs");
  expect(within(dialog).getByText("Anthropic lists this plugin; Adobe publishes it.")).toBeInTheDocument();
  close(dialog);
  dialog = await ask("nobody");
  expect(within(dialog).getByText("Anthropic lists this plugin; someone else publishes it.")).toBeInTheDocument();
  close(dialog);
  dialog = await ask("ours");
  expect(within(dialog).queryByText(/Anthropic lists this plugin/)).toBeNull();
  close(dialog);
  dialog = await ask("superpowers");
  expect(within(dialog).queryByText(/Anthropic lists this plugin/)).toBeNull();
});

test("remove_is_only_in_the_details_and_confirms_first", async () => {
  mock(listing({ picks: [pick("superpowers", "claude-plugins-official", { installed: true })] }));
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  expect(screen.queryByRole("button", { name: /^Remove/ })).toBeNull();
  const details = openDetails("superpowers");
  fireEvent.click(within(details).getByRole("button", { name: "Remove superpowers" }));
  const confirm = screen.getByRole("dialog", { name: "Remove superpowers from Claude?" });
  expect(writes()).toHaveLength(0);
  fireEvent.click(within(confirm).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(sent("skill_finder_uninstall")).toHaveLength(1));
  expect(sent("skill_finder_uninstall")[0].args).toEqual({ marketplace: "claude-plugins-official", plugin: "superpowers" });
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Removed superpowers."));
});

test("details_open_from_the_name_and_give_focus_back", async () => {
  mock(listing());
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  const name = within(browseArea()).getByRole("button", { name: "dev-kit" });
  const dialog = openDetails("dev-kit");
  expect(within(dialog).getByText("hsenidBiz/phr-foundry")).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(name);
  openDetails("dev-kit");
  fireEvent.keyDown(window, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(name);
});

test("search_filters_and_count", async () => {
  mock(listing({ official: [official("acme", { author: "Adobe" })] }, ["ba-kit"]));
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  expect(count()).toBe("8 of 8");
  search("adobe");
  expect(count()).toBe("1 of 8");
  expect(cards()).toEqual(["acme"]);
  search("");
  filter("phr-foundry");
  expect(cards()).toEqual(["org-standards", "dev-kit", "ba-kit", "dba-kit"]);
  filter("Also worth a look");
  expect(cards()).toEqual(["superpowers", "ui-ux-pro-max", "unslop"]);
  filter("Anthropic's list");
  expect(cards()).toEqual(["acme"]);
  filter("Added");
  expect(cards()).toEqual(["ba-kit"]);
  expect(within(screen.getByRole("group", { name: "Filter skills" })).getByRole("button", { name: "Added" })).toHaveAttribute("aria-pressed", "true");
  expect(within(screen.getByRole("group", { name: "Filter skills" })).getByRole("button", { name: "All" })).toHaveAttribute("aria-pressed", "false");
});

test("the_category_dropdown_shows_with_all_and_anthropics_list_only", async () => {
  mock(listing({ official: [official("db", { category: "database" }), official("odd")] }));
  mount();
  await screen.findByRole("combobox", { name: "Category" });
  choose("Category", "Database");
  expect(cards()).toEqual(["db"]);
  filter("Anthropic's list");
  expect(cards()).toEqual(["db"]);
  filter("phr-foundry");
  expect(screen.queryByRole("combobox", { name: "Category" })).toBeNull();
  expect(cards()).toHaveLength(4);
  filter("All");
  expect(screen.getByRole("combobox", { name: "Category" })).toHaveTextContent("All categories");
});

test("cards_come_a_page_at_a_time_and_a_new_search_starts_over", async () => {
  mock(listing({ official: many(60) }));
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  expect(count()).toBe("67 of 67");
  expect(cards()).toHaveLength(24);
  fireEvent.click(screen.getByRole("button", { name: "Show more (43 left)" }));
  expect(cards()).toHaveLength(48);
  search("plug-");
  expect(cards()).toHaveLength(24);
  fireEvent.click(screen.getByRole("button", { name: "Show more (36 left)" }));
  filter("Anthropic's list");
  expect(cards()).toHaveLength(24);
});

test("nothing_found_offers_to_clear", async () => {
  mock(listing({ official: [official("acme")] }));
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  filter("Anthropic's list");
  search("no such thing");
  expect(screen.getByText("No skills match.")).toBeInTheDocument();
  expect(count()).toBe("0 of 8");
  fireEvent.click(screen.getByRole("button", { name: "Clear search and filters" }));
  expect(count()).toBe("8 of 8");
  expect(screen.getByRole("textbox", { name: "Search skills" })).toHaveValue("");
});

test("added_with_nothing_added_says_so_and_offers_nothing_to_clear", async () => {
  mock(listing());
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  filter("Added");
  expect(screen.getByText("Nothing added yet.")).toBeInTheDocument();
  expect(screen.queryByText("No skills match.")).toBeNull();
  expect(screen.queryByRole("button", { name: "Clear search and filters" })).toBeNull();
  search("zzz");
  expect(screen.getByText("No skills match.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Clear search and filters" })).toBeInTheDocument();
});

test("a_search_that_misses_something_added_still_offers_to_clear", async () => {
  mock(listing({}, ["ba-kit"]));
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  filter("Added");
  search("zzz");
  expect(screen.getByText("No skills match.")).toBeInTheDocument();
  expect(screen.queryByText("Nothing added yet.")).toBeNull();
});

test("the_screen_lines_up_with_the_page_title", async () => {
  mock(listing());
  const { container } = mount();
  const padded = /(^|\s)(p|px|pl|pt|py)-\d/;
  expect((container.firstElementChild as HTMLElement).className).not.toMatch(padded);
  await screen.findByRole("region", { name: "Browse skills" });
  expect((container.firstElementChild as HTMLElement).className).not.toMatch(padded);
});

test("the_status_line_says_which_claude_code_is_in_use", async () => {
  mock(listing());
  const { unmount } = mount();
  expect(await screen.findByText("Using Claude Code 2.1.341")).toBeInTheDocument();
  unmount();
  clearMocks();
  mock(listing({ claude: { kind: "Ready", version: "2.1.358", desktop: true } }));
  mount();
  expect(await screen.findByText("Using Claude Desktop's Claude Code 2.1.358")).toBeInTheDocument();
});

test.each<[string, Partial<FinderListing>, string[]]>([
  ["missing", { claude: { kind: "Missing" } as ClaudeState }, [MISSING]],
  ["too_old", { claude: { kind: "TooOld", version: "2.1.220", desktop: false } }, ["Update Claude Code to add skills from here.", "You have 2.1.220; 2.1.287 or later is needed."]],
  ["too_old_desktop", { claude: { kind: "TooOld", version: "2.1.220", desktop: true } }, ["Update Claude Desktop to add skills from here.", "You have 2.1.220; 2.1.287 or later is needed."]],
  ["unreadable", { claude: { kind: "Unreadable" } }, ["Claude Code didn't answer, so TCM can't tell which skills are added. Settings → Logs has the details."]],
  ["development_build", { writes_refused: "A development build never changes Claude Code's settings." }, ["A development build never changes Claude Code's settings."]],
])("when_adding_is_off_%s_says_why_and_disables_every_add", async (_name, over, lines) => {
  useRole("Developer");
  mock(listing({ ...over, official: [official("acme")] }));
  mount();
  for (const line of lines) expect(await screen.findByText(line)).toBeInTheDocument();
  expect(screen.queryByText(/^Using /)).toBeNull();
  expect(screen.getByRole("button", { name: "Add all recommended (3)" })).toBeDisabled();
  expect(addButtons().length).toBeGreaterThan(5);
  for (const b of addButtons()) expect(b).toBeDisabled();
  expect(screen.getByRole("button", { name: "Refresh" })).toBeEnabled();
});

test("a_list_that_could_not_be_read_says_so_and_leaves_the_rest", async () => {
  const note = "Anthropic's list couldn't be read just now. Choose Refresh to try again.";
  const offline = "phr-foundry could not be reached, so the kits shown are the ones TCM knows.";
  mock(listing({ official_note: note, text_note: offline }));
  mount();
  expect(await screen.findByText(note)).toBeInTheDocument();
  expect(screen.getByText(offline)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Add ba-kit" })).toBeEnabled();
});

test("partial_add_all_names_the_failed_kit", async () => {
  useRole("Developer");
  const sentence = "dev-kit could not be added to Claude Code. Settings → Logs has the details.";
  mock(listing(), {
    skill_finder_install_profile: () => [ok("org-standards"), { ...ok("dev-kit"), ok: false, message: sentence }, ok("dba-kit")],
  });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add all recommended (3)" }));
  await confirmAdd();
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Added org-standards and dba-kit."));
  expect(toast.error).toHaveBeenCalledWith(sentence);
  expect(screen.queryByRole("dialog", { name: "dev-kit" })).toBeNull();
});

test.each([
  ["with_a_command", "ba-kit runs its own install command, so add it from a terminal:", "claude plugin install ba-kit@phr-foundry --scope user"],
  ["with_desktop_only", "ba-kit runs its own install command, so it can only be added from Claude Code in a terminal.", null],
])("an_add_that_needs_a_terminal_opens_the_details_%s", async (_name, message, command) => {
  mock(listing(), {
    skill_finder_install: () => ({ ...ok("ba-kit"), ok: false, message, needs_terminal: true, terminal_command: command }),
  });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add ba-kit" }));
  await confirmAdd();
  const details = await screen.findByRole("dialog", { name: "ba-kit" });
  expect(within(details).getByText(message)).toBeInTheDocument();
  if (command) expect(within(details).getByText(command)).toBeInTheDocument();
  else expect(details.querySelector("code")).toBeNull();
  expect(within(details).queryByRole("button", { name: /Copy the command/ }) !== null).toBe(command !== null);
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add to Claude?" })).toBeNull());
});

test("a_command_error_goes_to_a_toast", async () => {
  mock(listing(), {
    skill_finder_install: () => {
      throw "Another skill is being added or removed. Try again when it finishes.";
    },
  });
  mount();
  fireEvent.click(await screen.findByRole("button", { name: "Add ba-kit" }));
  await confirmAdd();
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith("Another skill is being added or removed. Try again when it finishes."));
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
  const dialog = await screen.findByRole("dialog", { name: "Add to Claude?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  await waitFor(() => expect(within(dialog).getByRole("button", { name: "Adding" })).toBeDisabled());
  expect(within(dialog).getByRole("button", { name: "Cancel" })).toBeDisabled();
  fireEvent.keyDown(window, { key: "Escape" });
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Refresh" })).toBeDisabled();
});

test("hostile_text_stays_text", async () => {
  const hostile = '<img src=x onerror="alert(1)"><b>bold</b>';
  mock(listing({ kits: [kit("dev-kit", ["Developer"])], official: [official("evil", { title: hostile, description: hostile, author: hostile, category: hostile })] }));
  mount();
  await screen.findByRole("region", { name: "Browse skills" });
  expect(cards()).toContain(hostile);
  const details = openDetails(hostile);
  expect(within(details).getAllByText(hostile).length).toBeGreaterThan(1);
  expect(document.querySelector("img, b")).toBeNull();
});
