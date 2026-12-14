// tests/screens/TestCaseGenerator/mindmap/MindMapCanvas.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { MapCase, MapNode, MapTree, SkillWorkspaceView } from "../../../../src/bindings";
import MindMapView from "../../../../src/screens/TestCaseGenerator/MindMapView";
import WorkspaceView from "../../../../src/screens/TestCaseGenerator/WorkspaceView";

beforeEach(() => vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/m"), revokeObjectURL: vi.fn() })));
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const kase = (id: string, kind = "positive", over: Partial<MapCase> = {}): MapCase =>
  ({ id, title: `Title ${id}`, kind, priority: "1", ado: null, tags: [], uac: [], ...over });
const node = (label: string, children: MapNode[] = [], cases: MapCase[] = [], uac: string[] = []): MapNode => ({ label, uac, children, cases });

function tree(): MapTree {
  return {
    root: node("Leave", [
      node("Apply", [
        node("Half day", [], [kase("A1", "positive", { uac: ["UAC 1.2", "UAC 1.10"], ado: "77", tags: ["Smoke"] }), kase("A2", "negative")], ["UAC 2.1"]),
        node("Whole day", [], [kase("A3", "edge")]),
      ]),
      node("<b>x</b>", [node("Approve", [], [kase("B1")])]),
    ]),
    columns: { x: [30, 350, 670], w: [150, 170, 190], leaf_x: 1050, leaf_w: 560, width: 1700 },
    total: 4,
  };
}
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"/>';
const view = (map: MapTree | null) => ({ svg: SVG, key: [{ swatch: "<svg/>", label: "Positive" }], reason: null, map });

function renderMap(map: MapTree | null = tree()) {
  mockIPC(((cmd: string) => (cmd === "skill_mindmap_view" ? view(map) : null)) as never);
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <MindMapView org="acme" feature="leave" fileSvg="<svg/>" />
    </QueryClientProvider>,
  );
}
const nodeBox = (id: string) => document.querySelector(`[data-node="${id}"]`) as HTMLElement;
const caseBox = (id: string) => document.querySelector(`[data-case="${id}"]`) as HTMLElement;

test("with a map the view is native: labels and titles are text, no picture", async () => {
  renderMap();
  const region = await screen.findByRole("group", { name: "Mind map of the test cases" });
  expect(within(region).getByText("Leave")).toBeInTheDocument();
  expect(within(region).getByText("4 test cases")).toBeInTheDocument();
  for (const t of ["Apply", "Half day", "Whole day", "Approve", "Title A1", "Title B1"]) expect(within(region).getByText(t)).toBeInTheDocument();
  expect(within(region).getByText("<b>x</b>")).toBeInTheDocument();
  expect(screen.queryByRole("img")).toBeNull();
  expect(within(region).getByText("ADO 77")).toBeInTheDocument();
  expect(within(region).getByText("Smoke")).toBeInTheDocument();
  expect(within(region).getAllByText("ADO ID")).toHaveLength(3);
  expect(within(region).getByText("UAC 2.1")).toBeInTheDocument();
  expect(within(region).getByText("UAC 1.2 · 1.10")).toBeInTheDocument();
  expect(within(region).getByText("Negative")).toBeInTheDocument();
});

test("the native key lists every meaning", async () => {
  renderMap();
  const key = await screen.findByRole("list", { name: "Key" });
  for (const l of ["Functional layer", "Test scenario", "UAC for every test case after that branch", "Priority of the test case", "Positive", "Negative", "Edge", "Not in ADO yet", "Test case ID in ADO", "Tag of the test case"]) {
    expect(within(key).getByText(l)).toBeInTheDocument();
  }
});

test("hovering a scenario lights its cases and fades the others; leaving clears", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.mouseEnter(nodeBox("n.0.0"));
  expect(caseBox("n.0.0/c0")).toHaveAttribute("data-lit");
  expect(caseBox("n.0.0/c1")).toHaveAttribute("data-lit");
  expect(nodeBox("n.0")).toHaveAttribute("data-lit");
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-faded");
  expect(caseBox("n.0.1/c0")).not.toHaveAttribute("data-lit");
  expect(nodeBox("n.1")).toHaveAttribute("data-faded");
  // lit lines are drawn after the unlit ones
  const lines = Array.from(document.querySelectorAll("[data-line]"));
  const firstLit = lines.findIndex((l) => l.hasAttribute("data-lit"));
  expect(lines.slice(firstLit).every((l) => l.hasAttribute("data-lit"))).toBe(true);
  fireEvent.mouseLeave(nodeBox("n.0.0"));
  expect(caseBox("n.0.1/c0")).not.toHaveAttribute("data-faded");
  expect(document.querySelector("[data-faded]")).toBeNull();
});

test("hovering a case lights only its path", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.mouseEnter(caseBox("n.0.0/c1"));
  expect(caseBox("n.0.0/c1")).toHaveAttribute("data-lit");
  expect(caseBox("n.0.0/c0")).toHaveAttribute("data-faded");
  expect(nodeBox("n")).toHaveAttribute("data-lit");
});

test("the fold button hides a node's cases, says how many, and toggles aria-expanded", async () => {
  renderMap();
  await screen.findByText("Title A1");
  const fold = screen.getByRole("button", { name: "Fold Half day" });
  expect(fold).toHaveAttribute("aria-expanded", "true");
  fireEvent.click(fold);
  expect(screen.queryByText("Title A1")).toBeNull();
  expect(screen.getByText("2 test cases")).toBeInTheDocument();
  const unfold = screen.getByRole("button", { name: "Unfold Half day" });
  expect(unfold).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(unfold);
  expect(screen.getByText("Title A1")).toBeInTheDocument();
  expect(screen.queryByText("2 test cases")).toBeNull();
});

test("a folded node says '1 test case' in the singular", async () => {
  renderMap();
  await screen.findByText("Title B1");
  fireEvent.click(screen.getByRole("button", { name: "Fold Approve" }));
  expect(screen.getByText("1 test case")).toBeInTheDocument();
});

test("Enter and Space on a focused node box fold it", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.keyDown(nodeBox("n.0.0"), { key: "Enter" });
  expect(screen.queryByText("Title A1")).toBeNull();
  fireEvent.keyDown(nodeBox("n.0.0"), { key: " " });
  expect(screen.getByText("Title A1")).toBeInTheDocument();
});

test("a fold keeps focus on the button that stays, and clears a hover on what vanished", async () => {
  renderMap();
  await screen.findByText("Title A1");
  const fold = screen.getByRole("button", { name: "Fold Half day" });
  fold.focus();
  fireEvent.mouseEnter(caseBox("n.0.0/c0"));
  fireEvent.click(fold);
  expect(screen.getByRole("button", { name: "Unfold Half day" })).toHaveFocus();
  expect(document.querySelector("[data-faded]")).toBeNull();
});

test("collapsing while a case holds focus moves focus to its node's button", async () => {
  renderMap();
  await screen.findByText("Title A1");
  caseBox("n.0.0/c0").focus();
  fireEvent.click(screen.getByRole("button", { name: "Collapse all" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Unfold Apply" })).toHaveFocus());
});

test("Collapse all folds every layer and Expand all opens everything", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.click(screen.getByRole("button", { name: "Collapse all" }));
  expect(screen.getByRole("button", { name: "Unfold Apply" })).toHaveAttribute("aria-expanded", "false");
  expect(screen.getByRole("button", { name: "Unfold <b>x</b>" })).toBeInTheDocument();
  expect(screen.queryByText("Half day")).toBeNull();
  expect(screen.getByText("3 test cases")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Expand all" }));
  expect(screen.getByText("Title A1")).toBeInTheDocument();
  expect(screen.getByText("Title B1")).toBeInTheDocument();
});

test("full screen shows the same map with the same folds", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.click(screen.getByRole("button", { name: "Fold Half day" }));
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByRole("button", { name: "Unfold Half day" })).toBeInTheDocument();
  expect(within(dialog).getByRole("list", { name: "Key" })).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole("button", { name: "Exit full screen" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

test("without a map the picture fallbacks still show", async () => {
  renderMap(null);
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Collapse all" })).toBeNull();
});

const STATUS = (feature: string): SkillWorkspaceView => ({
  feature, title: feature, feature_path: `/HR/${feature}`, wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "published", because: null }, design: { state: "published", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "upload", blocked: [], inputs: [], files: ["test-design/test-cases.svg"], module: null, local_only: false,
  names: { module: null, feature: null, area: null }, note: null,
}) as SkillWorkspaceView;

test("folds survive Design, Analysis and back, and reset on another feature", async () => {
  mockIPC(((cmd: string, args: { feature?: string }) => {
    if (cmd === "skill_workspace_status") return STATUS(args.feature ?? "leave");
    if (cmd === "skill_mindmap_view") return view(tree());
    if (cmd === "skill_workspace_file") return "<svg/>";
    return null;
  }) as never);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const ui = (feature: string) => (
    <QueryClientProvider client={client}>
      <WorkspaceView org="acme" project="HR" feature={feature} pbi={null} hidden={false} onOpenImport={vi.fn()} />
    </QueryClientProvider>
  );
  const { rerender } = render(ui("leave"));
  fireEvent.click(await screen.findByRole("tab", { name: "Design" }));
  fireEvent.click(await screen.findByRole("button", { name: "Fold Half day" }));
  fireEvent.click(screen.getByRole("tab", { name: "Analysis" }));
  fireEvent.click(screen.getByRole("tab", { name: "Design" }));
  expect(await screen.findByRole("button", { name: "Unfold Half day" })).toBeInTheDocument();
  rerender(ui("pay"));
  fireEvent.click(await screen.findByRole("tab", { name: "Design" }));
  expect(await screen.findByRole("button", { name: "Fold Half day" })).toBeInTheDocument();
});
