import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { stampDate } from "../../../src/screens/TestCaseGenerator/clearedCopy";
import HistoryView from "../../../src/screens/TestCaseGenerator/HistoryView";

afterEach(() => clearMocks());

const row = (feature: string, title: string, cleared: string | null) => ({
  feature, title, feature_path: `/HR/${title}`, wiki: "HR.wiki", local_only: false, module: null, feature_name: null, area: null,
  analysis: "done", design: "pending", upload: "pending", case_ids: [], cleared,
});
const ROWS = [row("payroll", "Payroll", null), row("leave", "Leave", "20261211T093012Z"), row("old", "Old", "20261201T010203Z")];

function show(rows: unknown[]) {
  let calls = 0;
  mockIPC((cmd) => { if (cmd === "skill_history") { calls += 1; return rows; } return null; });
  const props = { onOpenLive: vi.fn(), onOpenCleared: vi.fn(), onClose: vi.fn() };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <HistoryView org="acme" {...props} />
    </QueryClientProvider>,
  );
  return { props, calls: () => calls };
}

test("rows keep the order given; live says Live, a cleared one its date", async () => {
  show(ROWS);
  const items = await screen.findAllByRole("listitem");
  expect(items.map((i) => within(i).getByRole("button").textContent)).toEqual([
    expect.stringContaining("Payroll"), expect.stringContaining("Leave"), expect.stringContaining("Old"),
  ]);
  expect(within(items[0]).getByText("Live")).toBeInTheDocument();
  expect(within(items[1]).getByText(stampDate("20261211T093012Z").toLocaleString())).toBeInTheDocument();
});

test("a cleared row opens the cleared copy, a live row opens the live feature", async () => {
  const { props } = show(ROWS);
  fireEvent.click(await screen.findByRole("button", { name: /Leave/ }));
  expect(props.onOpenCleared).toHaveBeenCalledWith(ROWS[1]);
  fireEvent.click(screen.getByRole("button", { name: /Payroll/ }));
  expect(props.onOpenLive).toHaveBeenCalledWith(ROWS[0]);
});

test("with nothing it says so", async () => {
  show([]);
  expect(await screen.findByText("No features yet.")).toBeInTheDocument();
});

test("Close calls onClose", async () => {
  const { props } = show(ROWS);
  await screen.findAllByRole("listitem");
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(props.onClose).toHaveBeenCalledTimes(1);
});

test("each row, live or cleared, shows the wiki page, publish state and stages reached", async () => {
  const published = { ...row("pub", "Pub", "20261211T093012Z"), analysis: "published", design: "drafted", upload: "stale" };
  const local = { ...row("loc", "Loc", null), local_only: true, analysis: "done", design: "pending", upload: "pending" };
  show([local, published]);
  const items = await screen.findAllByRole("listitem");
  expect(within(items[0]).getByText("/HR/Loc")).toBeInTheDocument();
  expect(within(items[0]).getByText("Local only · Analysis: Done · Design: Not started · Test cases: Not started")).toBeInTheDocument();
  expect(within(items[0]).getByText("Live")).toBeInTheDocument();
  expect(within(items[1]).getByText("/HR/Pub")).toBeInTheDocument();
  expect(within(items[1]).getByText("Published to the wiki · Analysis: Published · Design: Drafted · Test cases: Partly uploaded")).toBeInTheDocument();
  expect(within(items[1]).getByText(stampDate("20261211T093012Z").toLocaleString())).toBeInTheDocument();
});
