import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { ProfileInfo } from "../../../src/bindings";
import AddConfirm from "../../../src/screens/SkillFinder/AddConfirm";
import KitCard from "../../../src/screens/SkillFinder/KitCard";
import ProfilePicker from "../../../src/screens/SkillFinder/ProfilePicker";
import RemoveConfirm from "../../../src/screens/SkillFinder/RemoveConfirm";

const copyText = vi.fn(async (_: string) => {});
vi.mock("../../../src/lib/clipboard", () => ({ copyText: (t: string) => copyText(t) }));
const success = vi.fn();
const failure = vi.fn();
vi.mock("../../../src/lib/toast", () => ({ toast: { success: (m: string) => success(m), error: (m: string) => failure(m) } }));

afterEach(() => vi.clearAllMocks());

const profiles: ProfileInfo[] = [
  { profile: "Dba", label: "DBA", kits: [], pending: [] },
  { profile: "Qa", label: "QA", kits: [], pending: [] },
];

const card = (over: Record<string, unknown> = {}) => (
  <KitCard title="dev-kit" source="phr-foundry" description="Desc." recommended={false} state="add" enabled canChange busy={false} onAdd={() => {}} onRemove={() => {}} {...over} />
);

test("the_picker_marks_the_chosen_profile", () => {
  const onChange = vi.fn();
  render(<ProfilePicker profiles={profiles} value="Dba" onChange={onChange} />);
  expect(screen.getByRole("radiogroup", { name: "Profile" })).toBeTruthy();
  expect(screen.getByRole("radio", { name: "DBA" }).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(screen.getByRole("radio", { name: "QA" }));
  expect(onChange).toHaveBeenCalledWith("Qa");
});

test("a_card_offers_add_and_shows_recommended", () => {
  const onAdd = vi.fn();
  render(card({ recommended: true, onAdd }));
  expect(screen.getByText("Recommended")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Add dev-kit" }));
  expect(onAdd).toHaveBeenCalled();
});

test("an_added_card_offers_remove_and_says_turned_off", () => {
  const onRemove = vi.fn();
  render(card({ state: "added", enabled: false, onRemove }));
  expect(screen.getByText("Added")).toBeTruthy();
  expect(screen.getByText("Turned off in Claude Code")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Remove dev-kit" }));
  expect(onRemove).toHaveBeenCalled();
});

test("an_absent_kit_has_no_button", () => {
  render(card({ state: "absent" }));
  expect(screen.getByText("Not on phr-foundry yet")).toBeTruthy();
  expect(screen.queryAllByRole("button")).toEqual([]);
});

test("add_is_disabled_when_changes_are_not_allowed", () => {
  render(card({ canChange: false }));
  expect((screen.getByRole("button", { name: "Add dev-kit" }) as HTMLButtonElement).disabled).toBe(true);
});

test("more_shows_the_full_description", () => {
  const { container } = render(card({ skills: [{ name: "s1", summary: "A.", description: "A. B." }, { name: "s2", summary: "C.", description: "C." }] }));
  expect(screen.getByText("s1")).toBeTruthy();
  const details = container.querySelectorAll("details");
  expect(details.length).toBe(1);
  expect(details[0].textContent).toContain("A. B.");
});

test("a_terminal_command_is_shown_with_copy", async () => {
  const command = "claude plugin install x@y --scope user";
  const message = "x runs its own install command, so add it from a terminal:";
  const { container } = render(card({ terminal: { message, command } }));
  expect(screen.getByText(message)).toBeTruthy();
  expect(container.querySelector("code")?.textContent).toBe(command);
  fireEvent.click(screen.getByRole("button", { name: "Copy the command for dev-kit" }));
  expect(copyText).toHaveBeenCalledWith(command);
  await vi.waitFor(() => expect(success).toHaveBeenCalledWith("Copied. Paste it into a terminal."));
});

test("a_failed_copy_shows_an_error_toast", async () => {
  copyText.mockRejectedValueOnce(new Error("no clipboard"));
  render(card({ terminal: { message: "m", command: "claude plugin install x@y" } }));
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
  expect(screen.getByText("Add to Claude Code?")).toBeTruthy();
  expect(screen.getByText("Each plugin can run code in Claude Code for your user.")).toBeTruthy();
  expect(screen.getByText("dev-kit from the phr-foundry marketplace (hsenidBiz/phr-foundry)")).toBeTruthy();
  expect(screen.getByText("unslop from the heydamir marketplace (heydamir/unslop)")).toBeTruthy();
  expect(screen.getAllByText("TCM adds the phr-foundry marketplace first.").length).toBe(1);
  expect(screen.queryByText("TCM adds the heydamir marketplace first.")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(onConfirm).toHaveBeenCalled();
});

test("the_remove_dialog_names_the_plugin", () => {
  const onConfirm = vi.fn();
  render(<RemoveConfirm plugin="dev-kit" busy={false} onConfirm={onConfirm} onClose={() => {}} />);
  expect(screen.getByText("Remove dev-kit from Claude Code?")).toBeTruthy();
  expect(screen.getByText("It's removed for your user. You can add it again here.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Remove" }));
  expect(onConfirm).toHaveBeenCalled();
});
