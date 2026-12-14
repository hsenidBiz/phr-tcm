// tests/screens/TestCaseGenerator/MindMapView.test.tsx
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import MindMapView from "../../../src/screens/TestCaseGenerator/MindMapView";
import { ClearedCopy } from "../../../src/screens/TestCaseGenerator/clearedCopy";

beforeEach(() => vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:tcm/m"), revokeObjectURL: vi.fn() })));
afterEach(() => { clearMocks(); vi.unstubAllGlobals(); });

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"/>';
const KEY = [{ swatch: "<svg/>", label: "Positive" }, { swatch: "<svg/>", label: "Negative" }];

function renderView(handler: (cmd: string, args: unknown) => unknown, wrap?: (n: React.ReactNode) => React.ReactNode) {
  mockIPC(handler as never);
  const node = (
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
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

test("no drawing falls back to the file's svg with no Key", async () => {
  renderView(() => ({ svg: null, key: [], reason: "test-cases.json is missing." }));
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
  expect(screen.queryByRole("list", { name: "Key" })).toBeNull();
});

test("a command failure falls back the same way", async () => {
  renderView((cmd) => { if (cmd === "skill_mindmap_view") throw "It could not be read."; return null; });
  expect(await screen.findByRole("img", { name: "Mind map of the test cases" })).toBeInTheDocument();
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
