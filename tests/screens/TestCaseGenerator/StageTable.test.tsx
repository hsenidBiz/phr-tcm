import { fireEvent, render, screen, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { SkillWorkspaceView } from "../../../src/bindings";
import StageTable from "../../../src/screens/TestCaseGenerator/StageTable";

vi.mock("../../../src/lib/clipboard", () => ({ copyText: vi.fn(() => Promise.resolve()) }));
import { copyText } from "../../../src/lib/clipboard";

const status = (over: Partial<SkillWorkspaceView> = {}): SkillWorkspaceView => ({
  feature: "leave", title: "Leave", feature_path: "/HR/Leave", wiki: "HR.wiki", requirement_only: false,
  analysis: { state: "published", because: null }, design: { state: "drafted", because: null }, upload: { state: "pending", because: null },
  upload_pbi: null, next: "design", blocked: [{ step: "upload", reason: "the test design is drafted: publish it first" }],
  inputs: [], files: [], module: null, local_only: false, names: { module: null, feature: null, area: null }, note: null, ...over,
});

test("a blocked step shows its reason and offers no command", () => {
  render(<StageTable status={status()} pbiId={42} />);
  const upload = screen.getByRole("row", { name: /Test cases/ });
  expect(within(upload).getByText("The test design is drafted: publish it first")).toBeInTheDocument();
  expect(within(upload).queryByRole("button", { name: /Copy/ })).toBeNull();
  const design = screen.getByRole("row", { name: /Test design/ });
  expect(design).toHaveAttribute("aria-current", "step");
  expect(within(design).getByText("Drafted")).toBeInTheDocument();
  expect(within(design).getByText("/tcm:generate-test-cases design --dir leave")).toBeInTheDocument();
});

test("copying a step puts its exact line on the clipboard", () => {
  render(<StageTable status={status()} pbiId={42} />);
  fireEvent.click(screen.getByRole("button", { name: "Copy the Test design command" }));
  expect(copyText).toHaveBeenCalledWith("/tcm:generate-test-cases design --dir leave");
});

test("upload without a PBI says how to get one, and stale says why", () => {
  render(<StageTable pbiId={null} status={status({
    blocked: [], next: "upload",
    analysis: { state: "stale", because: "Requirement page Doc A changed on the wiki." },
    design: { state: "published", because: null },
  })} />);
  expect(screen.getByText("Pick a PBI in the bar above to upload these.")).toBeInTheDocument();
  expect(screen.getByText("Out of date")).toBeInTheDocument();
  expect(screen.getByText("Requirement page Doc A changed on the wiki.")).toBeInTheDocument();
});

test("with every stage done nothing is marked next", () => {
  render(<StageTable pbiId={42} status={status({ next: null, blocked: [], design: { state: "published", because: null }, upload: { state: "done", because: null } })} />);
  expect(screen.getByText("Every stage is done.")).toBeInTheDocument();
  expect(document.querySelector('[aria-current="step"]')).toBeNull();
});

test("requirement-only and an unreadable cases file are said above the table", () => {
  render(<StageTable pbiId={42} status={status({ requirement_only: true, note: "The cases file could not be read." })} />);
  expect(screen.getByText("Requirement only: this feature has no solution pages.")).toBeInTheDocument();
  expect(screen.getByText("The cases file could not be read.")).toBeInTheDocument();
});

test("the names line shows the three names, and not set for a missing one", () => {
  render(<StageTable pbiId={42} status={status({ names: { module: "My Documents", feature: "Document upload", area: null } })} />);
  expect(screen.getByText("Module: My Documents · Feature: Document upload · Area: not set")).toBeInTheDocument();
  expect(screen.queryByText("Local only")).toBeNull();
});

test("a local-only workspace shows the badge and its done text", () => {
  render(<StageTable pbiId={42} status={status({ local_only: true, next: null, blocked: [{ step: "upload", reason: "the workspace is local only. Run setup --upload to turn uploads on" }] })} />);
  expect(screen.getByText("Local only")).toBeInTheDocument();
  expect(screen.getByText("Nothing left to run here. The workspace is local only. Run setup --upload to turn uploads on")).toBeInTheDocument();
  expect(screen.queryByText("Every stage is done.")).toBeNull();
});

test("a stage's reason is shown as a sentence", () => {
  render(<StageTable pbiId={42} status={status({ analysis: { state: "published", because: "the test analysis was published again" } })} />);
  expect(screen.getByText("The test analysis was published again")).toBeInTheDocument();
});
