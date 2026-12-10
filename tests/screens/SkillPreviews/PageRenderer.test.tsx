import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import type { SkillPageView } from "../../../src/bindings";
import PageRenderer from "../../../src/screens/SkillPreviews/PageRenderer";

function page(over: Partial<SkillPageView> = {}): SkillPageView {
  return {
    id: "p1",
    title: "Test analysis",
    skill: "analyse-feature",
    summary: "A **short** summary.",
    installed: true,
    defined_at: new Date().toISOString(),
    sections: [
      { block: "markdown", title: null, origin: { kind: "stand_in" }, data: { block: "markdown", text: "Hello there" }, problem: null },
      { block: "document_viewer", title: "Spec", origin: { kind: "workspace_file", feature: "login", path: "spec.md" }, data: null, problem: "This file is not in the skill's workspace yet." },
      { block: "stage_table", title: null, origin: { kind: "tool_result", tool: "skill_status" }, data: { block: "stage_table", stages: [{ stage: "Analysis", state: "done", note: "ok" }] }, problem: null },
    ],
    ...over,
  };
}

test("labels every origin, shows problems and falls back to the block name", () => {
  render(<PageRenderer page={page()} />);
  expect(screen.getByText("Stand-in data")).toBeInTheDocument();
  expect(screen.getByText("This file is not in the skill's workspace yet.")).toBeInTheDocument();
  expect(screen.getByText("From skill_status, as the assistant received it")).toBeInTheDocument();
  expect(screen.getByText("From the workspace: login, spec.md")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Notes" })).toBeInTheDocument();
  expect(screen.getByText("Analysis")).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "Stages" })).toBeInTheDocument();
  expect(screen.getByText("Installed")).toBeInTheDocument();
  expect(screen.getByText(/Defined just now/)).toBeInTheDocument();
});

test("a skill that is not installed says so, and nothing names tcm.json", () => {
  const { container } = render(<PageRenderer page={page({ installed: false })} />);
  expect(screen.getByText("Not installed")).toBeInTheDocument();
  expect(container.textContent).not.toContain("tcm.json");
});
