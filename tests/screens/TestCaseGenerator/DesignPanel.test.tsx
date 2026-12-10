// tests/screens/TestCaseGenerator/DesignPanel.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import DesignPanel from "../../../src/screens/TestCaseGenerator/DesignPanel";

beforeEach(() => vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/m"), revokeObjectURL: vi.fn() })));
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const JSON_TEXT = JSON.stringify({ title: "Test design: Leave", common_preconditions: [], topics: [{ label: "Apply", cases: [
  { id: "TC01", type: "positive", priority: 2, title: "Form opens", preconditions: [], steps: [{ do: "Open Leave.", expect: "The form opens." }], ado: 1234 },
  { id: "TC02", type: "negative", priority: 3, title: "No balance", preconditions: [], steps: [{ do: "Apply with none left.", expect: "It is refused." }] },
  { id: "TC03", type: "negative", priority: 3, title: "Half day", preconditions: [], steps: [] },
] }] });

function renderPanel(json = JSON_TEXT, moduleSaved?: boolean) {
  const files: Record<string, string> = { "test-design/test-cases.svg": "<svg/>", "test-design/test-cases.json": json };
  mockIPC((cmd, args) => {
    if (cmd === "skill_workspace_file") return files[(args as { path: string }).path];
    if (cmd === "skill_design_cases") {
      return [
        { id: "TC01", title: "Document upload | My Documents | Verify a PDF is accepted", tags: ["Module: My Documents", "RTM/UAC 1.1"] },
        { id: "TC02", title: "Document upload | My Documents | No balance", tags: [] },
      ];
    }
    return null;
  });
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <DesignPanel org="acme" feature="leave" files={Object.keys(files)} moduleSaved={moduleSaved} />
    </QueryClientProvider>,
  );
}

test("the mind map and the cases, drawn with View Test Cases' rows", async () => {
  renderPanel();
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(await screen.findByText("3 test cases, 1 with an Azure DevOps ID.")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Apply" })).toBeInTheDocument();
  expect(screen.getByText("TC01 · #1234")).toBeInTheDocument();
  expect(screen.getByText("P3 · negative · 0 steps")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand TC01 · #1234" }));
  expect(await screen.findByText("Open Leave.")).toBeInTheDocument();
});

test("two cases with no Azure DevOps ID open one at a time", async () => {
  renderPanel();
  fireEvent.click(await screen.findByRole("button", { name: "Expand TC02" }));
  expect(await screen.findByText("Apply with none left.")).toBeInTheDocument();
  expect(screen.queryByText("This test case has no steps.")).toBeNull();
});

test("a broken test-cases.json says so instead of crashing", async () => {
  renderPanel("{ nope");
  expect(await screen.findByText(/^test-cases\.json could not be read: /)).toBeInTheDocument();
});

test("a case shows the full title and tags Rust computed, RTM tag included", async () => {
  renderPanel();
  expect(await screen.findByText("Document upload | My Documents | Verify a PDF is accepted")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand TC01 · #1234" }));
  expect(await screen.findByText("RTM/UAC 1.1")).toBeInTheDocument();
  expect(screen.getByText("Module: My Documents")).toBeInTheDocument();
});

test("before a Module is saved the screen says the Module tag is still to come", async () => {
  renderPanel(JSON_TEXT, false);
  expect(await screen.findByText(/^The Module tag is added once a Module is saved/)).toBeInTheDocument();
});

test("no such line when a Module is saved or the design names its own", async () => {
  const { unmount } = renderPanel(JSON_TEXT, true);
  await screen.findByText("3 test cases, 1 with an Azure DevOps ID.");
  expect(screen.queryByText(/The Module tag is added/)).toBeNull();
  unmount();
  renderPanel(JSON.stringify({ ...JSON.parse(JSON_TEXT), module: "Leave" }), false);
  await screen.findByText("3 test cases, 1 with an Azure DevOps ID.");
  expect(screen.queryByText(/The Module tag is added/)).toBeNull();
});
