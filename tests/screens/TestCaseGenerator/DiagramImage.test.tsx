// The diagram is drawn from layout JSON an assistant wrote, so its text is
// not ours. It is shown as an image (no script, no handlers, no external
// loads) and never put into the page as markup.
import { StrictMode } from "react";
import { render, screen } from "@testing-library/react";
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
  expect(container.querySelector("svg, script, [onclick]")).toBeNull();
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
