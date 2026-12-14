// tests/screens/TestCaseGenerator/MindMapView.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import MindMapView from "../../../src/screens/TestCaseGenerator/MindMapView";
import { ClearedCopy } from "../../../src/screens/TestCaseGenerator/clearedCopy";

beforeEach(() => vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/m"), revokeObjectURL: vi.fn() })));
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"/>';
const KEY = [{ swatch: "<svg/>", label: "Positive" }, { swatch: "<svg/>", label: "Negative" }];

let lastClient: QueryClient;

function renderView(handler: (cmd: string, args: unknown) => unknown, wrap?: (n: React.ReactNode) => React.ReactNode) {
  mockIPC(handler as never);
  lastClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const node = (
    <QueryClientProvider client={lastClient}>
      <MindMapView org="acme" feature="leave" fileSvg="<svg/>" />
    </QueryClientProvider>
  );
  return render(<>{wrap ? wrap(node) : node}</>);
}

test("the keyless drawing shows its key in the top bar, inline and full screen", async () => {
  renderView(() => ({ svg: SVG, key: KEY, reason: null }));
  const list = await screen.findByRole("list", { name: "Key" });
  expect(within(list).getByText("Positive")).toBeInTheDocument();
  expect(within(list).getByText("Negative")).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByRole("list", { name: "Key" })).toBeInTheDocument();
});

async function settled(client: QueryClient) {
  await waitFor(() => expect(client.isFetching()).toBe(0));
}

test("no drawing falls back to the file's svg with no Key", async () => {
  let called = false;
  renderView((cmd) => { if (cmd === "skill_mindmap_view") { called = true; return { svg: null, key: [], reason: "test-cases.json is missing." }; } return null; });
  await waitFor(() => expect(called).toBe(true));
  await settled(lastClient);
  expect(screen.getByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(screen.queryByRole("list", { name: "Key" })).toBeNull();
});

test("a command failure falls back the same way", async () => {
  let called = false;
  renderView((cmd) => { if (cmd === "skill_mindmap_view") { called = true; throw "It could not be read."; } return null; });
  await waitFor(() => expect(called).toBe(true));
  await settled(lastClient);
  expect(screen.getByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(screen.queryByRole("list", { name: "Key" })).toBeNull();
});

test("a drawing with an empty key has no Key list", async () => {
  renderView(() => ({ svg: SVG, key: [], reason: null }));
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  await settled(lastClient);
  expect(screen.queryByRole("list", { name: "Key" })).toBeNull();
});

test("a cleared copy reads through its stamp", async () => {
  const seen: unknown[] = [];
  renderView(
    (cmd, args) => { if (cmd === "skill_mindmap_view") { seen.push(args); return { svg: SVG, key: KEY, reason: null }; } return null; },
    (n) => <ClearedCopy.Provider value="20261201T010101Z">{n}</ClearedCopy.Provider>,
  );
  await screen.findByRole("list", { name: "Key" });
  expect(seen[0]).toMatchObject({ cleared: "20261201T010101Z" });
});
