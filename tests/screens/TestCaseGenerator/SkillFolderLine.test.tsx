import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { takeSettingsFocus } from "../../../src/lib/settingsFocus";
import SkillFolderLine from "../../../src/screens/TestCaseGenerator/SkillFolderLine";

afterEach(() => clearMocks());

function show(settings: () => unknown) {
  mockIPC((cmd) => (cmd === "get_app_settings" ? settings() : null));
  const onOpenSettings = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SkillFolderLine onOpenSettings={onOpenSettings} />
    </QueryClientProvider>,
  );
  return onOpenSettings;
}

test("names only the switched-on folders", async () => {
  show(() => ({
    skill_folders: [
      { path: "C:\\Work\\Proj", enabled: true },
      { path: "D:\\Other", enabled: false },
      { path: "E:\\Two", enabled: true },
    ],
  }));
  expect(await screen.findByText("Set up for: Proj, Two")).toBeInTheDocument();
});

test("with none it offers to set one up", async () => {
  const onOpenSettings = show(() => ({ skill_folders: [] }));
  expect(await screen.findByText("No skill folder yet")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Set up a skill folder" }));
  expect(onOpenSettings).toHaveBeenCalledTimes(1);
  expect(takeSettingsFocus("skill-folders")).toBe(true);
});

test("with every folder switched off it says so and offers the same button", async () => {
  const onOpenSettings = show(() => ({
    skill_folders: [
      { path: "C:\\Work\\Proj", enabled: false },
      { path: "D:\\Other", enabled: false },
    ],
  }));
  expect(await screen.findByText("Skill folders are switched off")).toBeInTheDocument();
  expect(screen.queryByText("No skill folder yet")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Set up a skill folder" }));
  expect(onOpenSettings).toHaveBeenCalledTimes(1);
  expect(takeSettingsFocus("skill-folders")).toBe(true);
});

test("says nothing until the settings answer", async () => {
  show(() => new Promise(() => {}));
  await new Promise((r) => setTimeout(r, 50));
  expect(screen.queryByText("No skill folder yet")).toBeNull();
  expect(screen.queryByText(/Set up for:/)).toBeNull();
});
