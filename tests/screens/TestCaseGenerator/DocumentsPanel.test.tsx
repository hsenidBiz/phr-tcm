import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import DocumentsPanel from "../../../src/screens/TestCaseGenerator/DocumentsPanel";

afterEach(() => clearMocks());

const inputs = [
  { kind: "requirement", page: "/HR/Leave/Requirement/Doc A", file: "requirement/Doc A.md", version: "\"938790baae767b0fa9190caebf15ee88d1c7ab12\"" },
  { kind: "solution", page: "/HR/Leave/Solution/Design", file: "solution/Design.md", version: null },
];

function renderPanel() {
  const reads: unknown[] = [];
  const pictures: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "skill_workspace_file") {
      reads.push(args);
      const path = (args as { path: string }).path;
      return path.startsWith("requirement") ? "# Doc A\n\n#Employee Attributes\n\n###Description\n\nUAC 1.1 <img src=x onerror=alert(1)>\n\n![shot](attachments/screen%201.png =400x)\n\n![gone](other/x.png)" : "# Design";
    }
    if (cmd === "skill_workspace_picture") { pictures.push(args); return { mime: "image/png", data: "AAAA" }; }
    return null;
  });
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={qc}>
      <DocumentsPanel org="acme" feature="leave" inputs={inputs} />
    </QueryClientProvider>,
  );
  return { reads, pictures, ...view };
}

test("documents are read from the workspace and drawn sanitised and read only", async () => {
  const { reads, container } = renderPanel();
  expect(await screen.findByRole("heading", { name: "Doc A" })).toBeInTheDocument();
  expect(reads).toEqual([{ organization: "acme", feature: "leave", path: "requirement/Doc A.md" }]);
  expect(container.querySelector("[onerror]")).toBeNull();
  expect(screen.getByRole("button", { name: /Doc A/ })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText("/tcm:generate-test-cases setup --dir leave")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: /Design/ }));
  expect(await screen.findByRole("heading", { name: "Design" })).toBeInTheDocument();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("the list shows names only, never a version id, and wiki headings without a space render as headings", async () => {
  const { container } = renderPanel();
  await screen.findByRole("heading", { name: "Doc A" });
  expect(screen.getByRole("button", { name: "Doc A" })).toBeInTheDocument();
  expect(container.textContent).not.toContain("938790baae767b0fa9190caebf15ee88d1c7ab12");
  expect(screen.getByRole("heading", { level: 1, name: "Employee Attributes" })).toBeInTheDocument();
  expect(screen.getByRole("heading", { level: 3, name: "Description" })).toBeInTheDocument();
});

test("no documents yet says what to run", () => {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <DocumentsPanel org="acme" feature="leave" inputs={[]} />
    </QueryClientProvider>,
  );
  expect(screen.getByText("No documents yet. Run setup to download the requirement and solution pages.")).toBeInTheDocument();
});

test("a picture under attachments is fetched through the command and shown as a data URL", async () => {
  const { pictures, container } = renderPanel();
  await waitFor(() => expect(container.querySelector('img[src^="data:image/png"]')).not.toBeNull());
  expect(pictures).toEqual([{ organization: "acme", feature: "leave", path: "requirement/attachments/screen 1.png" }]);
  expect(container.querySelector('img[src^="data:image/png;base64,AAAA"]')).not.toBeNull();
  expect(container.querySelectorAll("img")).toHaveLength(1);
});
