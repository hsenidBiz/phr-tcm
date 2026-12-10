// The diagram is drawn from layout JSON an assistant wrote, so its text is
// not ours. It is shown as an image (no script, no handlers, no external
// loads) and never put into the page as markup.
import { StrictMode } from "react";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import DiagramImage from "../../../src/screens/TestCaseGenerator/DiagramImage";

const HOSTILE = `<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><text onclick="alert(2)">Step</text></svg>`;
let made: Blob[] = [];
let urls: string[] = [];
let revoked: string[] = [];

beforeEach(() => {
  made = [];
  urls = [];
  revoked = [];
  // jsdom has no object URLs; give the spies something to wrap.
  const u = URL as unknown as Record<string, unknown>;
  u.createObjectURL ??= () => "";
  u.revokeObjectURL ??= () => {};
  vi.spyOn(URL, "createObjectURL").mockImplementation((b: Blob | MediaSource) => {
    made.push(b as Blob);
    const url = `blob:tcm/${made.length}`;
    urls.push(url);
    return url;
  });
  vi.spyOn(URL, "revokeObjectURL").mockImplementation((u: string) => { revoked.push(u); });
});
afterEach(() => {
  vi.mocked(URL.createObjectURL).mockRestore();
  vi.mocked(URL.revokeObjectURL).mockRestore();
});

test("the diagram is an image from a blob, never inline markup", () => {
  const { container, unmount } = render(<DiagramImage svg={HOSTILE} label="User journeys" />);
  const img = screen.getByRole("img", { name: "User journeys" });
  const live = urls[urls.length - 1];
  expect(img.getAttribute("src")).toBe(live);
  expect(live.startsWith("blob:")).toBe(true);
  expect(made[made.length - 1].type).toBe("image/svg+xml");
  expect(container.querySelector("svg:not(.lucide), script, [onclick]")).toBeNull();
  expect(container.innerHTML).not.toContain("alert");
  unmount();
  expect(revoked).toContain(live);
});

test("a new picture revokes the old address", () => {
  const { rerender } = render(<DiagramImage svg="<svg/>" label="Mind map" />);
  const first = urls[urls.length - 1];
  rerender(<DiagramImage svg="<svg><g/></svg>" label="Mind map" />);
  const live = urls[urls.length - 1];
  expect(live).not.toBe(first);
  expect(screen.getByRole("img", { name: "Mind map" }).getAttribute("src")).toBe(live);
  expect(revoked).toContain(first);
  expect(revoked).not.toContain(live);
});

test("under StrictMode the shown address is never a revoked one and nothing leaks", () => {
  render(<StrictMode><DiagramImage svg="<svg/>" label="Mind map" /></StrictMode>);
  const src = screen.getByRole("img", { name: "Mind map" }).getAttribute("src")!;
  expect(revoked).not.toContain(src);
  expect(urls.filter((u) => u !== src).every((u) => revoked.includes(u))).toBe(true);
});

test("a diagram of known size gets zoom controls and a sized image", () => {
  render(<DiagramImage svg={'<svg viewBox="0 0 1200 400" width="1200" height="400"/>'} label="User journeys" />);
  expect(screen.getByRole("button", { name: "Zoom out" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Zoom in" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Reset view" })).toBeInTheDocument();
  const img = screen.getByRole("img", { name: "User journeys" });
  expect(img).toHaveAttribute("width", "1200");
  expect(img).toHaveAttribute("height", "400");
  expect(img.getAttribute("src")!.startsWith("blob:")).toBe(true);
});

test("a diagram of unknown size stays a plain scrolling figure", () => {
  render(<DiagramImage svg="<svg/>" label="Mind map" />);
  expect(screen.queryByRole("button", { name: "Zoom out" })).toBeNull();
  expect(screen.getByRole("img", { name: "Mind map" }).closest("figure")).not.toBeNull();
});

const SIZED = '<svg viewBox="0 0 1200 400" width="1200" height="400"/>';

test("Full screen opens a dialog named after the diagram, with zoom controls and the same image", async () => {
  render(<DiagramImage svg={SIZED} label="User journeys" />);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = screen.getByRole("dialog", { name: "User journeys" });
  expect(within(dialog).getByRole("button", { name: "Zoom in" })).toBeInTheDocument();
  expect(within(dialog).getByRole("button", { name: "Exit full screen" })).toBeInTheDocument();
  const [inline] = screen.getAllByRole("img", { name: "User journeys" });
  expect(within(dialog).getByRole("img", { name: "User journeys" }).getAttribute("src")).toBe(inline.getAttribute("src"));
  expect(urls).toHaveLength(1);
});

test("Escape closes full screen and focus returns to the Full screen button", async () => {
  render(<DiagramImage svg={SIZED} label="User journeys" />);
  const open = screen.getByRole("button", { name: "Full screen" });
  fireEvent.click(open);
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(open).toHaveFocus();
});

test("Exit full screen closes it and leaves no dialog behind", async () => {
  render(<DiagramImage svg={SIZED} label="User journeys" />);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  fireEvent.click(screen.getByRole("button", { name: "Exit full screen" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(document.body.querySelectorAll("[aria-modal]")).toHaveLength(0);
});

test("an unknown-size diagram opens full screen as a scrolling figure with the same image", async () => {
  render(<DiagramImage svg="<svg/>" label="Mind map" />);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = screen.getByRole("dialog", { name: "Mind map" });
  expect(within(dialog).queryByRole("button", { name: "Zoom in" })).toBeNull();
  expect(within(dialog).getByRole("img", { name: "Mind map" }).closest("figure")).not.toBeNull();
  expect(urls).toHaveLength(1);
});

test("the full-screen dialog holds no inline markup either", () => {
  render(<DiagramImage svg={HOSTILE} label="User journeys" />);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  expect(screen.getByRole("dialog", { name: "User journeys" })).toBeInTheDocument();
  expect(document.body.querySelector("svg:not(.lucide), script, [onclick]")).toBeNull();
  expect(document.body.innerHTML).not.toContain("alert");
});

test("full screen stays open when a new drawing's size becomes unreadable", () => {
  const { rerender } = render(<DiagramImage svg={SIZED} label="User journeys" />);
  fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
  const dialog = screen.getByRole("dialog", { name: "User journeys" });
  rerender(<DiagramImage svg="<svg/>" label="User journeys" />);
  expect(screen.getByRole("dialog", { name: "User journeys" })).toBe(dialog);
  rerender(<DiagramImage svg={SIZED} label="User journeys" />);
  expect(screen.getByRole("dialog", { name: "User journeys" })).toBe(dialog);
});
