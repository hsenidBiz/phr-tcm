// tests/screens/TestCaseGenerator/mindmap/MindMapCanvas.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { MapCase, MapNode, MapTree, SkillWorkspaceView } from "../../../../src/bindings";
import MindMapView from "../../../../src/screens/TestCaseGenerator/MindMapView";
import WorkspaceView from "../../../../src/screens/TestCaseGenerator/WorkspaceView";

beforeEach(() => vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/m"), revokeObjectURL: vi.fn() })));
afterEach(() => { vi.restoreAllMocks(); clearMocks(); vi.unstubAllGlobals(); });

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
// jsdom never matches :focus-visible; this makes focus look like it came from the keyboard.
function asKeyboard() {
  const real = Element.prototype.matches;
  vi.spyOn(Element.prototype, "matches").mockImplementation(function (this: Element, sel: string) {
    return sel === ":focus-visible" ? true : real.call(this, sel);
  });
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

test("folding from the keyboard keeps focus on the box, and a fold clears a hover on what vanished", async () => {
  renderMap();
  asKeyboard();
  await screen.findByText("Title A1");
  const box = nodeBox("n.0.0");
  box.focus();
  expect(box).toHaveFocus();
  fireEvent.mouseEnter(caseBox("n.0.0/c0"));
  fireEvent.keyDown(box, { key: "Enter" });
  expect(screen.queryByText("Title A1")).toBeNull();
  expect(document.activeElement).toBe(nodeBox("n.0.0"));
  expect(document.querySelector("[data-faded]")).not.toBeNull();
  // the hovered row is gone: its hover must not keep the rest faded once focus is the only holder
  fireEvent.mouseLeave(nodeBox("n.0.0"));
  expect(nodeBox("n.0.0")).toHaveAttribute("data-lit");
});

test("a focused case row that a fold removes hands focus to its node's button", async () => {
  renderMap();
  await screen.findByText("Title A1");
  const row = caseBox("n.0.0/c0");
  row.focus();
  expect(row).toHaveFocus();
  // a fold from elsewhere (the keyboard shortcut on the box, no blur in between)
  fireEvent.keyDown(nodeBox("n.0.0"), { key: "Enter" });
  await waitFor(() => expect(screen.getByRole("button", { name: "Unfold Half day" })).toHaveFocus());
});

test("keyboard focus lights its path while the mouse is away, and the mouse wins while over something", async () => {
  renderMap();
  asKeyboard();
  await screen.findByText("Title A1");
  act(() => caseBox("n.0.1/c0").focus());
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-lit");
  fireEvent.mouseEnter(nodeBox("n.1"));
  expect(nodeBox("n.1")).toHaveAttribute("data-lit");
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-faded");
  fireEvent.mouseLeave(nodeBox("n.1"));
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-lit");
});

test("the DOM follows the tree: a scenario's cases come before the next scenario's box", async () => {
  renderMap();
  await screen.findByText("Title A1");
  const stops = Array.from(document.querySelectorAll("[data-node], [data-case]")).map((e) => e.getAttribute("data-node") ?? e.getAttribute("data-case"));
  expect(stops).toEqual(["n", "n.0", "n.0.0", "n.0.0/c0", "n.0.0/c1", "n.0.1", "n.0.1/c0", "n.1", "n.1.0", "n.1.0/c0"]);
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

test("a click that focuses a fold button leaves no fade behind", async () => {
  renderMap();
  await screen.findByText("Title A1");
  const btn = screen.getByRole("button", { name: "Fold Half day" });
  act(() => btn.focus());
  fireEvent.mouseEnter(nodeBox("n.0.0"));
  fireEvent.click(btn);
  fireEvent.mouseLeave(nodeBox("n.0.0"));
  expect(document.querySelector("[data-faded]")).toBeNull();
});

test("clicking a scenario pins its branch lit until it is clicked again", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.click(nodeBox("n.0.0"));
  expect(nodeBox("n.0.0")).toHaveAttribute("data-pinned");
  expect(caseBox("n.0.0/c0")).toHaveAttribute("data-lit");
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-faded");
  // the pin holds while the mouse moves over and off other things
  fireEvent.mouseEnter(caseBox("n.0.1/c0"));
  fireEvent.mouseLeave(caseBox("n.0.1/c0"));
  expect(caseBox("n.0.0/c0")).toHaveAttribute("data-lit");
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-faded");
  fireEvent.click(nodeBox("n.0.0"));
  expect(nodeBox("n.0.0")).not.toHaveAttribute("data-pinned");
  expect(document.querySelector("[data-faded]")).toBeNull();
});

test("clicking a case pins its path; another click moves the pin; the background and Esc let it go", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.click(caseBox("n.0.0/c1"));
  expect(caseBox("n.0.0/c1")).toHaveAttribute("data-pinned");
  expect(caseBox("n.0.0/c0")).toHaveAttribute("data-faded");
  fireEvent.click(caseBox("n.0.1/c0"));
  expect(caseBox("n.0.0/c1")).not.toHaveAttribute("data-pinned");
  expect(caseBox("n.0.1/c0")).toHaveAttribute("data-lit");
  fireEvent.click(screen.getByRole("group", { name: "Mind map of the test cases" }));
  expect(document.querySelector("[data-pinned]")).toBeNull();
  expect(document.querySelector("[data-faded]")).toBeNull();
  fireEvent.click(nodeBox("n.1"));
  expect(document.querySelector("[data-faded]")).not.toBeNull();
  fireEvent.keyDown(nodeBox("n.1"), { key: "Escape" });
  expect(document.querySelector("[data-faded]")).toBeNull();
});

test("the fold button folds without pinning, and a fold that hides the pinned case lets the pin go", async () => {
  renderMap();
  await screen.findByText("Title A1");
  fireEvent.click(screen.getByRole("button", { name: "Fold Whole day" }));
  expect(document.querySelector("[data-pinned]")).toBeNull();
  fireEvent.click(caseBox("n.0.0/c0"));
  fireEvent.click(screen.getByRole("button", { name: "Fold Half day" }));
  expect(document.querySelector("[data-pinned]")).toBeNull();
  expect(document.querySelector("[data-faded]")).toBeNull();
});

test("a case row's hover area is the whole 28px pitch", async () => {
  renderMap();
  await screen.findByText("Title A1");
  expect(caseBox("n.0.0/c0").style.height).toBe("28px");
  const a = parseFloat(caseBox("n.0.0/c0").style.top);
  const b = parseFloat(caseBox("n.0.0/c1").style.top);
  expect(b - a).toBe(28);
});
