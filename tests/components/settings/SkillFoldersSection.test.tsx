import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { mockIPC } from "@tauri-apps/api/mocks";
import { beforeEach, expect, test, vi } from "vitest";
import SkillFoldersSection from "../../../src/components/settings/SkillFoldersSection";
import { requestSettingsFocus } from "../../../src/lib/settingsFocus";
import { toast } from "../../../src/lib/toast";

const { openDialog } = vi.hoisted(() => ({ openDialog: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: openDialog }));
vi.mock("../../../src/lib/toast", () => ({
  toast: { success: vi.fn(), error: vi.fn(), warning: vi.fn(), info: vi.fn() },
}));

const LIST = [
  { path: "C:\\Work\\Proj", enabled: true },
  { path: "D:\\Other", enabled: false },
];

beforeEach(() => vi.clearAllMocks());

type Handler = (cmd: string, args: unknown) => unknown;
function ipc(settings: unknown = { skill_folders: LIST }, over: Handler = () => undefined) {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    const r = over(cmd, args);
    if (r !== undefined) return r;
    if (cmd === "get_app_settings") return settings;
    return settings;
  });
  return calls;
}
function renderIt() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <SkillFoldersSection />
    </QueryClientProvider>,
  );
}

test("lists each folder with its switch", async () => {
  ipc();
  renderIt();
  expect(await screen.findByText("C:\\Work\\Proj")).toBeTruthy();
  expect(screen.getByText("D:\\Other")).toBeTruthy();
  expect(screen.getByRole("switch", { name: "Skill in C:\\Work\\Proj" }).getAttribute("aria-checked")).toBe("true");
  expect(screen.getByRole("switch", { name: "Skill in D:\\Other" }).getAttribute("aria-checked")).toBe("false");
});

test("Add skill folder adds the picked folder", async () => {
  openDialog.mockResolvedValue("C:\\New");
  const answer = { skill_folders: [{ path: "C:\\New", enabled: true }] };
  let current: unknown = { skill_folders: LIST };
  const calls = ipc(undefined, (cmd) => {
    if (cmd === "skill_folders_add") return (current = answer);
    return cmd === "get_app_settings" ? current : undefined;
  });
  renderIt();
  await screen.findByText("C:\\Work\\Proj");
  fireEvent.click(screen.getByRole("button", { name: "Add skill folder" }));
  await waitFor(() => expect(calls.find((c) => c.cmd === "skill_folders_add")?.args).toEqual({ path: "C:\\New" }));
  await waitFor(() => expect(toast.success).toHaveBeenCalledWith("Added New."));
  expect(await screen.findByText("C:\\New")).toBeTruthy();
});

test("a cancelled picker adds nothing", async () => {
  openDialog.mockResolvedValue(null);
  const calls = ipc();
  renderIt();
  await screen.findByText("C:\\Work\\Proj");
  fireEvent.click(screen.getByRole("button", { name: "Add skill folder" }));
  await waitFor(() => expect(openDialog).toHaveBeenCalled());
  expect(calls.some((c) => c.cmd === "skill_folders_add")).toBe(false);
});

test("the switch and Remove call their commands", async () => {
  const calls = ipc();
  renderIt();
  fireEvent.click(await screen.findByRole("switch", { name: "Skill in C:\\Work\\Proj" }));
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "skill_folders_set_enabled")?.args).toEqual({ path: "C:\\Work\\Proj", on: false }),
  );
  await waitFor(() => expect((screen.getByRole("button", { name: "Remove D:\\Other" }) as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(screen.getByRole("button", { name: "Remove D:\\Other" }));
  await waitFor(() => expect(calls.find((c) => c.cmd === "skill_folders_remove")?.args).toEqual({ path: "D:\\Other" }));
});

test("a refusal is shown as Rust worded it", async () => {
  openDialog.mockResolvedValue("C:\\Gone");
  const msg = "That folder could not be found. Pick it again.";
  ipc(undefined, (cmd) => {
    if (cmd === "skill_folders_add") throw msg;
    return undefined;
  });
  renderIt();
  await screen.findByText("C:\\Work\\Proj");
  fireEvent.click(screen.getByRole("button", { name: "Add skill folder" }));
  await waitFor(() => expect(toast.error).toHaveBeenCalledWith(msg));
});

test("with none it says how to start", async () => {
  ipc({ skill_folders: [] });
  renderIt();
  expect(await screen.findByText("No skill folder yet. Add the folder you start your assistant in.")).toBeTruthy();
});

test("with no settings it renders the empty text and does not throw", () => {
  ipc(undefined, (cmd) => (cmd === "get_app_settings" ? null : undefined));
  expect(() => renderIt()).not.toThrow();
  expect(screen.getByText("No skill folder yet. Add the folder you start your assistant in.")).toBeTruthy();
});

test("a focus request scrolls the section into view", () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  requestSettingsFocus("skill-folders");
  ipc();
  renderIt();
  expect(scroll).toHaveBeenCalledTimes(1);
  expect(scroll.mock.contexts[0]).toBe(document.querySelector('[data-settings-section="skill-folders"]'));
});

test("no button label ends in dots", async () => {
  ipc();
  renderIt();
  await screen.findByText("C:\\Work\\Proj");
  for (const b of screen.getAllByRole("button")) expect(b.textContent ?? "").not.toMatch(/(…|\.\.\.)$/);
});
