import { describe, expect, it } from "vitest";
import { diffCounts, foldUnchanged, lineDiff } from "../../src/lib/lineDiff";
import { inlineWordDiff } from "../../src/lib/wordDiff";

const lines = (n: number, change?: number) =>
  Array.from({ length: n }, (_, i) => (i + 1 === change ? `changed ${i + 1}` : `line ${i + 1}`)).join("\n");

describe("lineDiff", () => {
  it("a new page is every line added", () => {
    expect(lineDiff("", "a\nb")).toEqual([
      { kind: "added", text: "a", newNo: 1 },
      { kind: "added", text: "b", newNo: 2 },
    ]);
    expect(lineDiff("", "")).toEqual([]);
  });

  it("the same text has no changes", () => {
    expect(diffCounts(lineDiff("a\nb", "a\nb"))).toEqual({ added: 0, removed: 0, changed: 0 });
    expect(diffCounts(lineDiff("a\r\nb", "a\nb"))).toEqual({ added: 0, removed: 0, changed: 0 });
  });

  it("an inserted line is one added row between unchanged ones", () => {
    const rows = lineDiff("a\nc", "a\nb\nc");
    expect(rows.map((r) => r.kind)).toEqual(["same", "added", "same"]);
    expect(rows[1]).toMatchObject({ newNo: 2 });
  });

  it("a removed line is one removed row", () => {
    const rows = lineDiff("a\nb\nc", "a\nc");
    expect(rows.map((r) => r.kind)).toEqual(["same", "removed", "same"]);
    expect(rows[1]).toMatchObject({ oldNo: 2 });
  });

  it("a changed line is one row with only the moved words marked", () => {
    const o = "Leave is approved by HR.";
    const n = "Leave is approved by the manager.";
    const rows = lineDiff(o, n);
    expect(rows).toHaveLength(1);
    expect(rows[0].kind).toBe("changed");
    const segs = (rows[0] as { segments: unknown }).segments;
    expect(segs).toEqual(inlineWordDiff(o, n));
    expect(segs).toContainEqual({ kind: "removed", text: "HR." });
    expect(segs).toContainEqual({ kind: "added", text: "the manager." });
  });

  it("a blank line is never paired as a change", () => {
    expect(lineDiff("a\n\nc", "a\nx\nc").map((r) => r.kind)).toEqual(["same", "removed", "added", "same"]);
  });

  it("past the size bound the middle is removed then added", () => {
    expect(lineDiff("a\nx\nb", "a\ny\nz\nb", 1).map((r) => r.kind)).toEqual([
      "same",
      "removed",
      "added",
      "added",
      "same",
    ]);
  });

  it("long unchanged stretches fold, keeping three lines either side", () => {
    const rows = foldUnchanged(lineDiff(lines(20), lines(20, 10)));
    const folds = rows.filter((r) => r.kind === "fold");
    expect(folds.map((f) => (f as { count: number }).count)).toEqual([6, 7]);
    const text = (f: unknown) => (f as { rows: { text: string }[] }).rows.map((r) => r.text);
    expect(text(folds[0])).toEqual([1, 2, 3, 4, 5, 6].map((n) => `line ${n}`));
    expect(text(folds[1])).toEqual([14, 15, 16, 17, 18, 19, 20].map((n) => `line ${n}`));
    expect(rows[0].kind).toBe("fold");
  });

  it("a run of six unchanged lines between two changes is not folded", () => {
    const a = ["x", "1", "2", "3", "4", "5", "6", "y"].join("\n");
    const b = ["X", "1", "2", "3", "4", "5", "6", "Y"].join("\n");
    expect(foldUnchanged(lineDiff(a, b)).some((r) => r.kind === "fold")).toBe(false);
  });

  it("an edge run of six or fewer unchanged lines is not folded", () => {
    const rows = foldUnchanged(lineDiff(lines(9), lines(9, 7)));
    expect(rows.some((r) => r.kind === "fold")).toBe(false);
  });

  it("never folds fewer than two lines", () => {
    const rows = foldUnchanged(lineDiff(lines(10), lines(10, 10)), 1);
    const folds = rows.filter((r) => r.kind === "fold");
    expect(folds).toHaveLength(1);
    expect((folds[0] as { count: number }).count).toBe(8);
    expect(foldUnchanged(lineDiff(lines(4), lines(4, 4)), 1).some((r) => r.kind === "fold")).toBe(true);
    expect(foldUnchanged(lineDiff(lines(3), lines(3, 3)), 1).some((r) => r.kind === "fold")).toBe(false);
  });

  it("different indentation is removed then added, never one changed row", () => {
    expect(lineDiff("  - item one", "- item two").map((r) => r.kind)).toEqual(["removed", "added"]);
    expect(lineDiff("  - item one", "  - item two").map((r) => r.kind)).toEqual(["changed"]);
  });

  it("a trailing newline is not a line", () => {
    expect(lineDiff("", "a\nb\n")).toHaveLength(2);
    expect(lineDiff("a\n", "a")).toEqual([{ kind: "same", text: "a", oldNo: 1, newNo: 1 }]);
  });

  it("a line pair past the word cap is removed then added", () => {
    const words = (w: string) => Array.from({ length: 600 }, (_, i) => `${w}${i}`).join(" ");
    expect(lineDiff(words("a"), words("b")).map((r) => r.kind)).toEqual(["removed", "added"]);
  });

  it("a huge middle does not overflow the stack", () => {
    const big = Array.from({ length: 200000 }, (_, i) => `x${i}`).join("\n");
    expect(() => lineDiff(big, "")).not.toThrow();
    expect(lineDiff(big, "y\n" + big.slice(0, 10)).length).toBeGreaterThan(0);
  });

  it("stays fast on two different 5,000-line texts and never throws", () => {
    const a = Array.from({ length: 5000 }, (_, i) => `alpha ${i}`).join("\n");
    const b = Array.from({ length: 5000 }, (_, i) => `beta ${i * 7}`).join("\n");
    const t = Date.now();
    const rows = lineDiff(a, b);
    expect(Date.now() - t).toBeLessThan(1000);
    expect(rows.length).toBeGreaterThan(0);
    expect(() => lineDiff("\u0000\r\r\n", "x".repeat(100000))).not.toThrow();
  });
});
