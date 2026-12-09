import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import WikiPageDiff from "../../../src/screens/TestCaseGenerator/WikiPageDiff";
import type { PublishPage } from "../../../src/screens/TestCaseGenerator/model";

const page = (p: Partial<PublishPage>): PublishPage => ({
  file: "f.md",
  path: "/Feature/Leave",
  action: "update",
  newText: null,
  oldText: null,
  omitted: null,
  ...p,
});
const twenty = (change?: number) =>
  Array.from({ length: 20 }, (_, i) => (i + 1 === change ? `changed ${i + 1}` : `line ${i + 1}`)).join("\n");

describe("WikiPageDiff", () => {
  it("a new page shows every line as added", () => {
    const { container } = render(
      <WikiPageDiff page={page({ action: "create", newText: "# Leave\nApply here." })} />,
    );
    expect(screen.getByText("New page, 2 lines.")).toBeTruthy();
    expect(screen.getByText("# Leave").closest("[data-kind]")?.getAttribute("data-kind")).toBe("added");
    expect(container.querySelector('[data-kind="removed"]')).toBeNull();
  });

  it("an update shows only the moved words", () => {
    const { container } = render(
      <WikiPageDiff
        page={page({ oldText: "A\nApproved by HR.\nC", newText: "A\nApproved by the manager.\nC" })}
      />,
    );
    expect(screen.getByText("1 changed.")).toBeTruthy();
    expect(container.querySelectorAll('[data-kind="changed"]')).toHaveLength(1);
    expect(screen.getByText("HR.").className).toContain("line-through");
    expect(screen.getByText("the manager.").className).toContain("text-success");
    expect(screen.getByText("A").closest("[data-kind]")?.getAttribute("data-kind")).toBe("same");
    expect(screen.getByText("C").closest("[data-kind]")?.getAttribute("data-kind")).toBe("same");
  });

  it("a page too large to diff says so instead", () => {
    for (const action of ["update", "create"] as const) {
      const { container, unmount } = render(
        <WikiPageDiff page={page({ action, omitted: "too large to show the changes" })} />,
      );
      expect(screen.getByText("The changes to this page are too large to show here.")).toBeTruthy();
      expect(container.querySelector("[data-kind]")).toBeNull();
      unmount();
    }
  });

  it("an unchanged page shows no diff", () => {
    const { container } = render(<WikiPageDiff page={page({ action: "unchanged" })} />);
    expect(screen.getByText("No change.")).toBeTruthy();
    expect(container.querySelector("[data-kind]")).toBeNull();
  });

  it("a long unchanged stretch can be opened", () => {
    render(<WikiPageDiff page={page({ oldText: twenty(), newText: twenty(10) })} />);
    expect(screen.queryByText("line 1")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Show 6 unchanged lines" }));
    expect(screen.getByText("line 1")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show 6 unchanged lines" })).toBeNull();
  });

  it("renders page text as text, never markup", () => {
    const { container } = render(
      <WikiPageDiff page={page({ action: "create", newText: "<img src=x onerror=alert(1)>" })} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(screen.getByText("<img src=x onerror=alert(1)>")).toBeTruthy();
  });
});
