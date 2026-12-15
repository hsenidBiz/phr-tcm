import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import FeaturePicker from "../../../src/screens/TestCaseGenerator/FeaturePicker";

afterEach(() => clearMocks());

function mount(workspaces: { feature: string; title: string; feature_path: string }[]) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <FeaturePicker org="acme" project="HR" workspaces={workspaces} feature={null} onFeature={() => {}} />
    </QueryClientProvider>,
  );
}

test("a wiki hit becomes the setup line to paste, with its wiki", async () => {
  const asked: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "search_wiki_pages") {
      asked.push(args);
      return [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" }];
    }
    return null;
  });
  mount([]);
  expect(screen.queryByRole("combobox", { name: "Feature" })).toBeNull();
  fireEvent.change(screen.getByLabelText("Find the feature's wiki page"), { target: { value: "leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  expect(asked).toEqual([{ organization: "acme", project: "HR", query: "leave" }]);
  expect(screen.getByText('/tcm:generate-test-cases setup "/HR/Leave" --wiki "HR.wiki"')).toBeInTheDocument();
});

test("workspaces show a Feature combobox", () => {
  mockIPC(() => null);
  mount([{ feature: "leave", title: "Leave", feature_path: "/x" }]);
  expect(screen.getByRole("combobox", { name: "Feature" })).toBeInTheDocument();
});

test("with a workspace the search stays hidden until Set up another feature is pressed, and hides again", () => {
  mockIPC(() => null);
  mount([{ feature: "leave", title: "Leave", feature_path: "/x" }]);
  expect(screen.queryByLabelText("Find the feature's wiki page")).toBeNull();
  const toggle = screen.getByRole("button", { name: "Set up another feature" });
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(toggle);
  expect(screen.getByRole("button", { name: "Hide" })).toHaveAttribute("aria-expanded", "true");
  const box = screen.getByLabelText("Find the feature's wiki page");
  fireEvent.change(box, { target: { value: "leave" } });
  fireEvent.click(screen.getByRole("button", { name: "Hide" }));
  expect(screen.queryByLabelText("Find the feature's wiki page")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Set up another feature" }));
  expect(screen.getByLabelText("Find the feature's wiki page")).toHaveValue("");
});

test("with no workspaces the search shows directly and there is no toggle", () => {
  mockIPC(() => null);
  mount([]);
  expect(screen.getByLabelText("Find the feature's wiki page")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Set up another feature" })).toBeNull();
});

test("the Local only box adds --no-upload to the setup line", async () => {
  mockIPC((cmd) => (cmd === "search_wiki_pages"
    ? [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" }]
    : null));
  mount([]);
  fireEvent.change(screen.getByLabelText("Find the feature's wiki page"), { target: { value: "leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Local only (no publish or upload)" }));
  expect(screen.getByText('/tcm:generate-test-cases setup "/HR/Leave" --wiki "HR.wiki" --no-upload')).toBeInTheDocument();
});

test("without set up, a pick goes straight to answering", async () => {
  mockIPC((cmd) => (cmd === "search_wiki_pages"
    ? [{ file_name: "Leave.md", path: "/HR/Leave", wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" }]
    : null));
  const onAnswer = vi.fn();
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <FeaturePicker org="acme" project="HR" workspaces={[]} feature={null} onFeature={() => {}} canSetUp={false} onAnswer={onAnswer} />
    </QueryClientProvider>,
  );
  fireEvent.change(screen.getByLabelText("Find the feature's wiki page"), { target: { value: "leave" } });
  fireEvent.click(await screen.findByRole("button", { name: /^Leave/ }, { timeout: 2000 }));
  expect(onAnswer).toHaveBeenCalledWith({ project: "HR", wiki: "HR.wiki", path: "/HR/Leave", title: "Leave" });
  expect(screen.queryByRole("checkbox", { name: /Local only/ })).toBeNull();
  expect(screen.queryByText(/generate-test-cases setup/)).toBeNull();
});

const hit = (file_name: string, path: string) => ({ file_name, path, wiki_name: "HR.wiki", wiki_id: "w", project: "HR", highlights: "" });

test("a template hit is not listed; a normal hit shows its name and location and still picks", async () => {
  mockIPC((cmd) => (cmd === "search_wiki_pages"
    ? [hit("FRD-{ID}.md", "/X/Feature-{ID}-Multishift/FRD-{ID}.md"), hit("FRD-1.md", "/X/Leave/FRD-1.md")]
    : null));
  mount([]);
  fireEvent.change(screen.getByLabelText("Find the feature's wiki page"), { target: { value: "frd" } });
  const row = await screen.findByRole("button", { name: "FRD 1" }, { timeout: 2000 });
  expect(screen.queryByRole("button", { name: /\{ID\}/ })).toBeNull();
  expect(screen.getByText("HR.wiki › X › Leave")).toBeInTheDocument();
  fireEvent.click(row);
  expect(screen.getByText('/tcm:generate-test-cases setup "/X/Leave/FRD-1.md" --wiki "HR.wiki"')).toBeInTheDocument();
});

test("a name shows spaces and its %2D hyphen, but the set-up line keeps the real path", async () => {
  mockIPC((cmd) => (cmd === "search_wiki_pages" ? [hit("Geo-Fencing-Re%2DRun.md", "/X/Geo-Fencing-Re%2DRun.md")] : null));
  mount([]);
  fireEvent.change(screen.getByLabelText("Find the feature's wiki page"), { target: { value: "geo" } });
  const row = await screen.findByRole("button", { name: "Geo Fencing Re-Run" }, { timeout: 2000 });
  expect(screen.queryByText(/%2D/)).toBeNull();
  fireEvent.click(row);
  expect(screen.getByText('/tcm:generate-test-cases setup "/X/Geo-Fencing-Re%2DRun.md" --wiki "HR.wiki"')).toBeInTheDocument();
});

test("when every hit is a template the no-match line shows", async () => {
  mockIPC((cmd) => (cmd === "search_wiki_pages" ? [hit("FRD-{ID}.md", "/X/Feature-{ID}/FRD-{ID}.md")] : null));
  mount([]);
  fireEvent.change(screen.getByLabelText("Find the feature's wiki page"), { target: { value: "frd" } });
  expect(await screen.findByText(/No wiki pages match/, {}, { timeout: 2000 })).toBeInTheDocument();
});
