import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import TestCaseGenerator from "../../../src/screens/TestCaseGenerator";
import { setGeneratorFeature } from "../../../src/lib/generatorFeature";

afterEach(() => { clearMocks(); localStorage.clear(); setGeneratorFeature(null); });

const INSTALLED = [{ kit: "qa-kit", name: "phx-test-case-generation", source: "Foundry", commit: null, installed: true,
  update_available: false, tcm: null, missing: false, description: null, screen: "test-case-generator", tools: [], ui_blocks: [] }];
const STATUS = {
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "pending", because: null }, design: { state: "pending", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "analysis", blocked: [], inputs: [], files: [], module: null, note: null,
};

function renderScreen(answers: Record<string, unknown>, over: Partial<Parameters<typeof TestCaseGenerator>[0]> = {}) {
  mockIPC((cmd) => (cmd in answers ? answers[cmd] : null));
  const props = { org: "acme", project: "HR", pbi: null, onOpenImport: vi.fn(), onOpenSettings: vi.fn(), ...over };
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TestCaseGenerator {...props} />
    </QueryClientProvider>,
  );
  return props;
}

test("with the skill not installed it points to Settings", async () => {
  const props = renderScreen({ skills_list_installed: [] });
  expect(await screen.findByText("The test case generation skill is not installed.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Open Settings" }));
  expect(props.onOpenSettings).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("table", { name: "Stages" })).toBeNull();
});

test("installed with no workspace says how to start one", async () => {
  renderScreen({ skills_list_installed: INSTALLED, skill_workspaces: [], skill_ask_pending: null });
  expect(await screen.findByText("No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant.")).toBeInTheDocument();
});

test("one workspace opens by itself with its stages and tabs", async () => {
  renderScreen({
    skills_list_installed: INSTALLED,
    skill_workspaces: [{ feature: "leave", title: "Leave", feature_path: "/HR/Leave" }],
    skill_workspace_status: STATUS, skill_ask_pending: null,
  });
  expect(await screen.findByRole("table", { name: "Stages" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "Documents" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: "Analysis" }));
  expect(screen.getByText(/No test analysis yet/)).toBeInTheDocument();
  expect(screen.getByText("No PBI picked. Pick one in the bar above to send cases to its queue.")).toBeInTheDocument();
  expect(document.body.textContent).not.toMatch(/Auto Run/);
});
