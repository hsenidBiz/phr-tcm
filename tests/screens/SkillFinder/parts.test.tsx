import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import AddButton from "../../../src/screens/SkillFinder/AddButton";
import AddConfirm from "../../../src/screens/SkillFinder/AddConfirm";
import { rowsOf, type SkillRow } from "../../../src/screens/SkillFinder/browse";
import RemoveConfirm from "../../../src/screens/SkillFinder/RemoveConfirm";
import SkillCard from "../../../src/screens/SkillFinder/SkillCard";
import SkillDetails from "../../../src/screens/SkillFinder/SkillDetails";
import { kit, listing, official, pick } from "./fixtures";

const copyText = vi.fn(async (_: string) => {});
vi.mock("../../../src/lib/clipboard", () => ({ copyText: (t: string) => copyText(t) }));
const success = vi.fn();
const failure = vi.fn();
vi.mock("../../../src/lib/toast", () => ({ toast: { success: (m: string) => success(m), error: (m: string) => failure(m) } }));

afterEach(() => {
  vi.clearAllMocks();
  clearMocks();
});

const row = (over: Partial<SkillRow> = {}): SkillRow => ({
  ...rowsOf(listing({ kits: [kit("dev-kit", [], { description: "Desc." })], picks: [] }), null)[0],
  ...over,
});

const card = (over: Partial<SkillRow> = {}, locked = false, onAdd = () => {}, onOpen = () => {}) =>
  render(<SkillCard row={row(over)} locked={locked} onAdd={onAdd} onOpen={onOpen} />);

const details = (props: Partial<Parameters<typeof SkillDetails>[0]> = {}) =>
  render(<SkillDetails row={row()} locked={false} onAdd={() => {}} onRemove={() => {}} onClose={() => {}} {...props} />);

test("a_card_offers_add_shows_recommended_and_opens_from_its_name", () => {
  const onAdd = vi.fn();
  const onOpen = vi.fn();
  card({ recommended: true }, false, onAdd, onOpen);
  expect(screen.getByText("Recommended")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Add dev-kit" }));
  expect(onAdd).toHaveBeenCalled();
  expect(onOpen).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "dev-kit" }));
  expect(onOpen).toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "dev-kit" }).querySelector("button")).toBeNull();
});

test("an_added_card_says_so_and_has_no_remove", () => {
  card({ installed: true });
  expect(screen.getByText("Added")).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Add|Remove/ })).toBeNull();
});

test("a_kit_not_published_yet_has_no_button", () => {
  render(<AddButton name="x" installed={false} available={false} disabled={false} onAdd={() => {}} />);
  expect(screen.getByText("Not on phr-foundry yet")).toBeTruthy();
  expect(screen.queryAllByRole("button")).toEqual([]);
});

test("add_is_disabled_when_changes_are_not_allowed", () => {
  card({}, true);
  expect((screen.getByRole("button", { name: "Add dev-kit" }) as HTMLButtonElement).disabled).toBe(true);
});

test("a_cards_bottom_row_counts_skills_or_names_the_publisher_or_source", () => {
  const skill = { name: "s", summary: null, description: null };
  const { unmount } = card({ skills: [skill, { ...skill, name: "t" }] });
  expect(screen.getByText("2 skills")).toBeTruthy();
  unmount();
  const [first, second, third] = rowsOf(
    listing({ kits: [], picks: [pick("unslop", "heydamir")], official: [official("a", { author: "Adobe" }), official("b", { author: null })] }),
    null,
  );
  for (const [r, text] of [[first, "heydamir/repo"], [second, "by Adobe"], [third, "Anthropic's list"]] as const) {
    const view = render(<SkillCard row={r} locked={false} onAdd={() => {}} onOpen={() => {}} />);
    expect(screen.getByText(text)).toBeTruthy();
    view.unmount();
  }
});

test("details_show_the_skills_in_full_and_the_facts", () => {
  details({
    row: row({ skills: [{ name: "s1", summary: "A.", description: "A. B." }], publisher: "Adobe", category: "Database" }),
  });
  expect(screen.getByText("s1")).toBeTruthy();
  expect(screen.getByText("A. B.")).toBeTruthy();
  expect(screen.getByText("hsenidBiz/phr-foundry")).toBeTruthy();
  expect(screen.getByText("Adobe")).toBeTruthy();
  expect(screen.getByText("Database")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Open website" })).toBeNull();
});

test("an_added_one_offers_remove_and_says_turned_off", () => {
  const onRemove = vi.fn();
  details({ row: row({ installed: true, enabled: false }), onRemove });
  expect(screen.getByText("Turned off in Claude")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Remove dev-kit" }));
  expect(onRemove).toHaveBeenCalled();
});

test("open_website_uses_the_system_browser", async () => {
  const opened: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd.startsWith("plugin:opener")) opened.push((args as { url: string }).url);
  });
  details({ row: row({ homepage: "https://example.com/" }) });
  fireEvent.click(screen.getByRole("button", { name: "Open website" }));
  await vi.waitFor(() => expect(opened).toEqual(["https://example.com/"]));
});

test("a_terminal_command_is_shown_with_copy", async () => {
  const command = "claude plugin install x@y --scope user";
  const message = "x runs its own install command, so add it from a terminal:";
  details({ note: { message, command } });
  expect(screen.getByText(message)).toBeTruthy();
  expect(document.querySelector("code")?.textContent).toBe(command);
  fireEvent.click(screen.getByRole("button", { name: "Copy the command for dev-kit" }));
  expect(copyText).toHaveBeenCalledWith(command);
  await vi.waitFor(() => expect(success).toHaveBeenCalledWith("Copied. Paste it into a terminal."));
});

test("a_failed_copy_shows_an_error_toast", async () => {
  copyText.mockRejectedValueOnce(new Error("no clipboard"));
  details({ note: { message: "m", command: "claude plugin install x@y" } });
  fireEvent.click(screen.getByRole("button", { name: "Copy the command for dev-kit" }));
  await vi.waitFor(() => expect(failure).toHaveBeenCalledWith("Could not copy to clipboard."));
  expect(success).not.toHaveBeenCalled();
});

test("the_add_dialog_names_plugin_repo_and_new_marketplace", () => {
  const onConfirm = vi.fn();
  render(
    <AddConfirm
      items={[
        { plugin: "dev-kit", marketplace: "phr-foundry", repo: "hsenidBiz/phr-foundry", marketplaceKnown: false },
        { plugin: "ba-kit", marketplace: "phr-foundry", repo: "hsenidBiz/phr-foundry", marketplaceKnown: false },
        { plugin: "unslop", marketplace: "heydamir", repo: "heydamir/unslop", marketplaceKnown: true },
      ]}
      busy={false}
      onConfirm={onConfirm}
      onClose={() => {}}
    />,
  );
  expect(screen.getByText("Add to Claude?")).toBeTruthy();
  expect(screen.getByText("Each plugin can run code in Claude for your user.")).toBeTruthy();
  expect(screen.getByText("dev-kit from the phr-foundry marketplace (hsenidBiz/phr-foundry)")).toBeTruthy();
  expect(screen.getByText("unslop from the heydamir marketplace (heydamir/unslop)")).toBeTruthy();
  expect(screen.getAllByText("TCM adds the phr-foundry marketplace first.").length).toBe(1);
  expect(screen.queryByText("TCM adds the heydamir marketplace first.")).toBeNull();
  expect(screen.queryByText(/Anthropic lists this plugin/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(onConfirm).toHaveBeenCalled();
});

test("the_remove_dialog_names_the_plugin", () => {
  const onConfirm = vi.fn();
  render(<RemoveConfirm plugin="dev-kit" busy={false} onConfirm={onConfirm} onClose={() => {}} />);
  expect(screen.getByText("Remove dev-kit from Claude?")).toBeTruthy();
  expect(screen.getByText("It's removed for your user. You can add it again here.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  expect(onConfirm).toHaveBeenCalled();
});

test("the_picture_says_what_the_plugin_is_for_on_the_card_and_in_details", () => {
  const described = row({ plugin: "a", name: "a", category: "Database" });
  for (const show of [() => card(described), () => details({ row: described })]) {
    const view = show();
    const tile = view.getByTitle("Database");
    expect(tile.querySelector("svg")?.getAttribute("aria-hidden")).toBe("true");
    view.unmount();
  }
});
