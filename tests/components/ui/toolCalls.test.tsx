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

test("is closed to one line that counts the calls", () => {
  show([call(), call(), call()]);
  const button = screen.getByRole("button", { name: /Used 3 tools/ });
  expect(button).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByRole("list")).toBeNull();
});

test("says one tool in the singular", () => {
  show([call()]);
  expect(screen.getByRole("button", { name: /Used 1 tool$/ })).toBeInTheDocument();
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
