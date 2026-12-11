import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

type Payload = { feature: string; done: number; total: number; step: "files" | "pages" | "comment" | "done"; finished: boolean };
const h = vi.hoisted(() => ({
  handler: null as null | ((e: { payload: unknown }) => void),
  unlisten: vi.fn(),
}));

vi.mock("../../../src/bindings", () => ({
  events: {
    skillPublishProgress: {
      listen: (f: (e: { payload: unknown }) => void) => {
        h.handler = f;
        return Promise.resolve(h.unlisten);
      },
    },
  },
}));

import PublishProgressBar from "../../../src/screens/TestCaseGenerator/PublishProgressBar";

const send = (p: Payload) => act(async () => h.handler?.({ payload: p }));
const ev = (over: Partial<Payload>): Payload => ({ feature: "leave", done: 0, total: 5, step: "files", finished: false, ...over });

beforeEach(() => {
  h.handler = null;
  h.unlisten.mockReset();
});
afterEach(() => vi.clearAllMocks());

test("nothing shows until a publish for the open feature is running", async () => {
  render(<PublishProgressBar feature="leave" />);
  await act(async () => {});
  expect(screen.queryByRole("progressbar")).toBeNull();
});

test("the bar names the step and counts the writes", async () => {
  render(<PublishProgressBar feature="leave" />);
  await act(async () => {});
  await send(ev({ done: 0, step: "files" }));
  expect(screen.getByText("Uploading files to the wiki")).toBeInTheDocument();
  await send(ev({ done: 2, step: "pages" }));
  expect(screen.getByText("Updating the wiki pages")).toBeInTheDocument();
  expect(screen.getByText("2 / 5")).toBeInTheDocument();
  expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "2");
  await send(ev({ done: 4, step: "comment" }));
  expect(screen.getByText("Posting the task comment")).toBeInTheDocument();
});

test("another feature's publish is ignored", async () => {
  render(<PublishProgressBar feature="leave" />);
  await act(async () => {});
  await send(ev({ feature: "payroll", done: 1, step: "pages" }));
  expect(screen.queryByRole("progressbar")).toBeNull();
});

test("the bar goes away when the publish finishes", async () => {
  render(<PublishProgressBar feature="leave" />);
  await act(async () => {});
  await send(ev({ done: 2, step: "pages" }));
  expect(screen.getByRole("progressbar")).toBeInTheDocument();
  await send(ev({ done: 5, step: "done", finished: true }));
  expect(screen.queryByRole("progressbar")).toBeNull();
});

test("a bar for one feature is gone when another is opened", async () => {
  const { rerender } = render(<PublishProgressBar feature="leave" />);
  await act(async () => {});
  await send(ev({ done: 2, step: "pages" }));
  rerender(<PublishProgressBar feature="payroll" />);
  expect(screen.queryByRole("progressbar")).toBeNull();
});

test("unmounting stops listening", async () => {
  const { unmount } = render(<PublishProgressBar feature="leave" />);
  await act(async () => {});
  unmount();
  await act(async () => {});
  expect(h.unlisten).toHaveBeenCalledTimes(1);
});
