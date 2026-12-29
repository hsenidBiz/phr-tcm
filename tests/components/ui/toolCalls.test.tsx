import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { RecentCall } from "../../../src/bindings";
import ToolCalls from "../../../src/components/ui/tool-calls";

const NOW = 1_700_000_000_000;

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
});
afterEach(() => vi.useRealTimers());

let id = 100;
function call(over: Partial<RecentCall> = {}): RecentCall {
  return { id: id--, tool: "get_guide", started_ms: NOW, duration_ms: 240, outcome: "done", ...over };
}

const running = (over: Partial<RecentCall> = {}) =>
  call({ outcome: "running", duration_ms: null, started_ms: NOW - 3_000, ...over });

const show = (calls: RecentCall[]) => render(<ToolCalls owner="Assistant 1" calls={calls} />);
const open = () => fireEvent.click(screen.getByRole("button"));
const rows = () => within(screen.getByRole("list", { name: "Recent tool calls" })).getAllByRole("listitem");

test("draws nothing with no calls", () => {
  const { container } = show([]);
  expect(container).toBeEmptyDOMElement();
});

test("is closed to one line that counts the calls it lists", () => {
  show([call(), call(), call()]);
  const button = screen.getByRole("button", { name: /Last 3 tool calls$/ });
  expect(button).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("list")).toBeNull();
});

test("says one call in the singular", () => {
  show([call()]);
  expect(screen.getByRole("button", { name: /Last tool call$/ })).toBeInTheDocument();
});

test("names the tool that is running", () => {
  show([running({ tool: "db_query" }), call()]);
  expect(screen.getByRole("button", { name: /Using db_query/ })).toBeInTheDocument();
});

test("open, shows a line per call with its name, outcome in words and time", () => {
  show([running({ tool: "db_query" }), call({ tool: "get_guide" }), call({ tool: "get_bugs", outcome: "failed", duration_ms: 65_000 })]);
  open();
  expect(screen.getByRole("button")).toHaveAttribute("aria-expanded", "true");
  const [first, second, third] = rows();
  expect(first).toHaveTextContent("db_query");
  expect(first).toHaveTextContent("Running");
  expect(first).toHaveTextContent("3s");
  expect(second).toHaveTextContent("get_guide");
  expect(second).toHaveTextContent("Done");
  expect(second).toHaveTextContent("0.2s");
  expect(third).toHaveTextContent("Failed");
  expect(third).toHaveTextContent("1m 05s");
  open();
  expect(screen.queryByRole("list")).toBeNull();
});

test("the timer of a running call moves", () => {
  show([running()]);
  open();
  act(() => void vi.advanceTimersByTime(2_000));
  expect(rows()[0]).toHaveTextContent("5s");
});

test("no timer runs unless a shown call is running", () => {
  const { rerender } = show([running()]);
  expect(vi.getTimerCount()).toBe(0);
  open();
  expect(vi.getTimerCount()).toBe(1);
  rerender(<ToolCalls owner="Assistant 1" calls={[call()]} />);
  expect(vi.getTimerCount()).toBe(0);
});

test("the spinner stops when motion is reduced", () => {
  const { container } = show([running()]);
  open();
  expect(container.querySelector("[data-spinning]")).toHaveClass("motion-reduce:animate-none");
});

test("a clock behind the app's counts from nothing, never below", () => {
  show([running({ started_ms: NOW + 60_000 })]);
  open();
  expect(rows()[0]).toHaveTextContent("Running0s");
});

test("a running call with no start time counts from nothing", () => {
  show([running({ started_ms: null })]);
  open();
  expect(rows()[0]).toHaveTextContent("Running0s");
});

test("stays open while a call it showed is still listed", () => {
  const first = call();
  const { rerender } = show([first]);
  open();
  const second = call();
  rerender(<ToolCalls owner="Assistant 1" calls={[second, first]} />);
  rerender(<ToolCalls owner="Assistant 1" calls={[call(), second]} />);
  expect(screen.getByRole("button")).toHaveAttribute("aria-expanded", "true");
});

test("starts closed for another assistant that takes the same name", () => {
  const first = call();
  const { rerender } = show([first]);
  open();
  rerender(<ToolCalls owner="Assistant 1" calls={[call()]} />);
  expect(screen.getByRole("button")).toHaveAttribute("aria-expanded", "false");
  // And does not spring open again if nothing changes.
  rerender(<ToolCalls owner="Assistant 1" calls={[call()]} />);
  expect(screen.queryByRole("list")).toBeNull();
});

test("starts closed for one that arrives after an assistant with no calls", () => {
  const { rerender } = show([call()]);
  open();
  rerender(<ToolCalls owner="Assistant 1" calls={[]} />);
  rerender(<ToolCalls owner="Assistant 1" calls={[call()]} />);
  expect(screen.getByRole("button")).toHaveAttribute("aria-expanded", "false");
});
