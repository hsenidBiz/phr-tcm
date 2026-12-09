// The diagram is drawn from layout JSON an assistant wrote, so its text is
// not ours. It is shown as an image (no script, no handlers, no external
// loads) and never put into the page as markup.
import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import DiagramImage from "../../../src/screens/TestCaseGenerator/DiagramImage";

const HOSTILE = `<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><text onclick="alert(2)">Step</text></svg>`;
let made: Blob[] = [];
const revoked: string[] = [];

beforeEach(() => {
  made = [];
  revoked.length = 0;
  vi.stubGlobal("URL", Object.assign(URL, {
    createObjectURL: vi.fn((b: Blob) => { made.push(b); return `blob:tcm/${made.length}`; }),
    revokeObjectURL: vi.fn((u: string) => { revoked.push(u); }),
  }));
});
afterEach(() => vi.unstubAllGlobals());

test("the diagram is an image from a blob, never inline markup", () => {
  const { container, unmount } = render(<DiagramImage svg={HOSTILE} label="User journeys" />);
  const img = screen.getByRole("img", { name: "User journeys" });
  expect(img.getAttribute("src")).toBe("blob:tcm/1");
  expect(made[0].type).toBe("image/svg+xml");
  expect(container.querySelector("svg, script, [onclick]")).toBeNull();
  expect(container.innerHTML).not.toContain("alert");
  unmount();
  expect(revoked).toEqual(["blob:tcm/1"]);
});

test("a new picture revokes the old address", () => {
  const { rerender } = render(<DiagramImage svg="<svg/>" label="Mind map" />);
  rerender(<DiagramImage svg="<svg><g/></svg>" label="Mind map" />);
  expect(screen.getByRole("img", { name: "Mind map" }).getAttribute("src")).toBe("blob:tcm/2");
  expect(revoked).toEqual(["blob:tcm/1"]);
});
