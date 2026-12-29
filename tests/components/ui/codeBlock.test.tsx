import { render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { CodeBlock, type CodeLine } from "../../../src/components/ui/code-block";

let drawn = 0;
vi.mock("../../../src/lib/cn", () => ({
  cn: (...parts: unknown[]) => {
    if (typeof parts[0] === "string" && parts[0].startsWith("code-line")) drawn += 1;
    return parts.filter(Boolean).join(" ");
  },
}));

beforeEach(() => {
  drawn = 0;
});

const make = (n: number): CodeLine[] => Array.from({ length: n }, (_, i) => ({ text: `line ${i}` }));

test("lines are numbered, a marked line says so, and wrap changes how text runs", () => {
  const { rerender } = render(
    <CodeBlock wrap lines={[{ text: "one", stamp: "09:00" }, { text: "bad", tone: "text-danger", marked: true }]} />,
  );
  expect(screen.getByText("2")).toBeInTheDocument();
  expect(screen.getByText("09:00")).toBeInTheDocument();
  expect(screen.getByText("bad").className).toContain("text-danger");
  expect(screen.getByText("bad").closest("[data-marked]")).not.toBeNull();
  expect(screen.getByText("one").className).toContain("whitespace-pre-wrap");

  rerender(<CodeBlock wrap={false} lines={[{ text: "one" }]} />);
  expect(screen.getByText("one").className).not.toContain("pre-wrap");
});

test("a refresh with the same text and new lines draws only the new ones", () => {
  const { rerender } = render(<CodeBlock wrap lines={make(2000)} />);
  expect(drawn).toBe(2000);
  drawn = 0;
  // Fresh objects, as a re-read log makes them.
  rerender(<CodeBlock wrap lines={make(2002)} />);
  expect(drawn).toBe(2);
});

test("wrapped lines off screen are skipped, never the last 200, and never unwrapped ones", () => {
  const { rerender } = render(<CodeBlock wrap lines={[{ text: "one" }]} />);
  const row = () => screen.getByText("one").closest(".code-line")!.className;
  expect(row()).toContain("[&:nth-last-child(n+201)]:[content-visibility:auto]");
  expect(row()).toContain("[contain-intrinsic-size:auto_20px]");
  rerender(<CodeBlock wrap={false} lines={[{ text: "one" }]} />);
  expect(row()).not.toContain("content-visibility");
});
