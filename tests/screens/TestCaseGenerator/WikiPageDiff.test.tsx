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
  answersRemoved: [],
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
    expect(screen.getByText("1 line changed.")).toBeTruthy();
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

  it("names every part of the summary", () => {
    render(<WikiPageDiff page={page({ oldText: "a\nb\nc\nd", newText: "a\nc\nx\ny\nd" })} />);
    expect(screen.getByText("2 lines added, 1 line removed.")).toBeTruthy();
    render(<WikiPageDiff page={page({ oldText: "a\nb", newText: "a" })} />);
    expect(screen.getByText("1 line removed.")).toBeTruthy();
    render(<WikiPageDiff page={page({ oldText: "a\nx y\nb", newText: "a\nx z\nb\nc" })} />);
    expect(screen.getByText("1 line added, 1 changed.")).toBeTruthy();
  });

  it("an update with no line changes lists no rows", () => {
    const { container } = render(<WikiPageDiff page={page({ oldText: "a\nb", newText: "a\nb\n" })} />);
    expect(screen.getByText("Saved again with the same text.")).toBeTruthy();
    expect(container.querySelector("[data-kind]")).toBeNull();
  });

  it("a new page with a trailing newline counts its real lines", () => {
    const { container } = render(<WikiPageDiff page={page({ action: "create", newText: "a\nb\n" })} />);
    expect(screen.getByText("New page, 2 lines.")).toBeTruthy();
    expect(container.querySelectorAll("[data-kind]")).toHaveLength(2);
  });

  it("a changed row keeps its indentation", () => {
    const { container } = render(
      <WikiPageDiff page={page({ oldText: "  - item one", newText: "  - item two" })} />,
    );
    const row = container.querySelector('[data-kind="changed"]')!;
    expect(row.textContent).toContain("  - item");
  });

  it("renders page text as text, never markup", () => {
    const { container } = render(
      <WikiPageDiff page={page({ action: "create", newText: "<img src=x onerror=alert(1)>" })} />,
    );
    expect(container.querySelector("img")).toBeNull();
    expect(screen.getByText("<img src=x onerror=alert(1)>")).toBeTruthy();
  });
});
