// The generator's heading carries the Experimental pill, and its screen is
// drawn only while Experimental is on, with the bridge's project.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { resetExperimentalStore, setExperimentalForTest } from "../../src/lib/experimental";
import type { Module } from "../../src/lib/modules";

vi.mock("../../src/app/lazyScreens", () => {
  const Stub = () => null;
  return {
    AiBridge: Stub, ApiTemplates: Stub, AutoRun: Stub, CrystalReports: Stub, EditCases: Stub, ImportFile: Stub,
    ManageCases: Stub, ManualEntry: Stub, Playwright: Stub, RunTests: Stub, Settings: Stub, Suites: Stub, ViewCases: Stub,
    SkillPreviews: Stub,
    SkillFinder: Stub,
    TestCaseGenerator: (p: { pbi: unknown; project: string }) => <p>generator screen {p.project} {p.pbi ? "with PBI" : "without PBI"}</p>,
  };
});
import CaseScreens from "../../src/app/CaseScreens";

afterEach(() => { clearMocks(); resetExperimentalStore(); });

function renderGenerator(over: Record<string, unknown> = {}) {
  mockIPC(() => null);
  const noop = () => {};
  const props = {
    section: "test-case-generator", org: "acme", project: "HR", homeProject: "HR", allProjects: false, pbi: null, suite: null,
    modules: new Set<Module>(), caseSelection: null, runFolder: null, manageFocus: null, settingsFill: false, startOnModules: false,
    setPbi: noop, setSuite: noop, setCaseSelection: noop, setRunFolder: noop, setManageFocus: noop, setSection: noop,
    setWorkMode: noop, setSettingsFill: noop, setStartOnModules: noop, goToSection: noop, changeHomeProject: noop, ...over,
  } as unknown as Parameters<typeof CaseScreens>[0];
  return render(<QueryClientProvider client={new QueryClient()}><CaseScreens {...props} /></QueryClientProvider>);
}

test("the heading says Experimental and the screen shows while Experimental is on", () => {
  setExperimentalForTest(true);
  renderGenerator();
  expect(screen.getByRole("heading", { name: "Test Case Generator" })).toBeInTheDocument();
  expect(screen.getByText("Experimental")).toBeInTheDocument();
  expect(screen.getByText("generator screen HR without PBI")).toBeInTheDocument();
});

test("with all projects on, the screen works in the home project, as the bridge does", () => {
  setExperimentalForTest(true);
  renderGenerator({ project: "Payroll", homeProject: "HR", allProjects: true });
  expect(screen.getByText("generator screen HR without PBI")).toBeInTheDocument();
});

test("with Experimental off the screen is not drawn", () => {
  setExperimentalForTest(false);
  renderGenerator();
  expect(screen.queryByText(/generator screen/)).toBeNull();
});
