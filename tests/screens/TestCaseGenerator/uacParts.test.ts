import { expect, test } from "vitest";
import { uacParts } from "../../../src/screens/TestCaseGenerator/uacParts";

const labels = (s: string) => uacParts(s).flatMap((p) => (p.label ? [p.label] : []));
const joined = (s: string) => uacParts(s).map((p) => p.text).join("");

test("one reference is one labelled part", () => {
  expect(uacParts("UAC 7.2")).toEqual([{ text: "UAC 7.2", label: "UAC 7.2" }]);
});

test("two references keep the text between them", () => {
  const parts = uacParts("UAC 7.2, UAC 7.3");
  expect(labels("UAC 7.2, UAC 7.3")).toEqual(["UAC 7.2", "UAC 7.3"]);
  expect(parts.find((p) => p.label === null)?.text).toBe(", ");
});

test("a bare number after a reference takes its prefix", () => {
  expect(labels("UAC 7.2, 7.3")).toEqual(["UAC 7.2", "UAC 7.3"]);
  expect(labels("uac7.2 and 7.4")).toEqual(["UAC 7.2", "UAC 7.4"]);
  expect(labels("UAC 1; 2 / 3 & 4")).toEqual(["UAC 1", "UAC 2", "UAC 3", "UAC 4"]);
});

test("anything else is text", () => {
  expect(labels("None")).toEqual([]);
  expect(labels("See 7.2")).toEqual([]);
  expect(labels("")).toEqual([]);
});

test("the parts always join back to the input", () => {
  for (const s of ["UAC 7.2", "UAC 7.2, UAC 7.3", "UAC 7.2, 7.3", "uac7.2 and 7.4", "None", "See 7.2", "x UAC 3 y", "UAC 7.2 and so on", ""]) {
    expect(joined(s)).toBe(s);
  }
});
