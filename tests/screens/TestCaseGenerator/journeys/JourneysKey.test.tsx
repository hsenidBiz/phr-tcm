import { render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import JourneysKey from "../../../../src/screens/TestCaseGenerator/journeys/JourneysKey";
import JourneysToolbar from "../../../../src/screens/TestCaseGenerator/journeys/JourneysToolbar";
import type { JourneyGeometry } from "../../../../src/bindings";
import { GEOMETRY } from "./geometry.fixture";

const plain: JourneyGeometry = {
  ...GEOMETRY,
  nodes: GEOMETRY.nodes.filter((n) => n.kind === "human" || n.kind === "system").map((n) => ({ ...n, uac: [], q: [], existing: null })),
};

test("the key lists the kinds present, by their words", () => {
  render(<JourneysKey geometry={plain} />);
  const key = screen.getByRole("list", { name: "Key" });
  expect(within(key).getByText("User action")).toBeInTheDocument();
  expect(within(key).getByText("System response")).toBeInTheDocument();
  expect(within(key).queryByText("Decision")).toBeNull();
  expect(within(key).queryByText("UAC that states the step")).toBeNull();
  expect(within(key).queryByText("Open question")).toBeNull();
  expect(within(key).queryByText("In the product today")).toBeNull();
});

test("chip entries appear only when some step carries that chip", () => {
  const { rerender } = render(<JourneysKey geometry={GEOMETRY} />);
  const key = screen.getByRole("list", { name: "Key" });
  expect(within(key).getByText("UAC that states the step")).toBeInTheDocument();
  expect(within(key).getByText("Question about this step")).toBeInTheDocument();
  expect(within(key).getByText("In the product today")).toBeInTheDocument();
  rerender(<JourneysKey geometry={{ ...GEOMETRY, nodes: GEOMETRY.nodes.map((n) => ({ ...n, existing: null })) }} />);
  expect(screen.queryByText("In the product today")).toBeNull();
});

test("the toolbar puts the key to the right of the filter in one row", () => {
  render(<JourneysToolbar geometry={GEOMETRY} uacs={[]} uac={null} onUac={() => {}} />);
  const row = screen.getByRole("list", { name: "Key" }).parentElement!;
  expect(row.className).toContain("justify-between");
  expect(row.contains(screen.getByRole("combobox", { name: "Show steps for" }))).toBe(true);
});

test("a UAC on an existing or question step draws no chip, so the key does not list it", () => {
  const base = plain.nodes[0];
  const geometry: JourneyGeometry = {
    ...plain,
    nodes: [
      { ...base, existing: "Already there", uac: ["UAC 1.1"] },
      { ...plain.nodes[1], kind: "question", uac: ["UAC 1.2"], q: [] },
    ],
  };
  render(<JourneysKey geometry={geometry} />);
  const key = screen.getByRole("list", { name: "Key" });
  expect(within(key).queryByText("UAC that states the step")).toBeNull();
});
