import { expect, test } from "vitest";
import { isTemplatePage, wikiCrumb } from "../../../src/screens/TestCaseGenerator/wikiCrumb";

test("a deep path keeps the first and last parent around an ellipsis", () => {
  expect(
    wikiCrumb(
      "/HRMWiki/PD-AI-Journey-Pilot/PD-Feature-Documentation/Feature-169813-Employee-Attributes/FRD-169813.md",
      "HRMWiki",
    ),
  ).toBe("HRMWiki › … › Feature-169813-Employee-Attributes");
});

test("two or fewer parents follow the wiki name", () => {
  expect(wikiCrumb("/A/B/page.md", "W")).toBe("W › A › B");
  expect(wikiCrumb("/A/page.md", "W")).toBe("W › A");
});

test("no parents falls back to the wiki name", () => {
  expect(wikiCrumb("/page.md", "HRMWiki")).toBe("HRMWiki");
});

test("trailing and duplicate slashes are ignored", () => {
  expect(wikiCrumb("//A///B//page.md//", "W")).toBe("W › A › B");
});

test("a placeholder segment marks a template page", () => {
  expect(isTemplatePage("/X/Feature-{ID}-Multishift/FRD-{ID}.md")).toBe(true);
  expect(isTemplatePage("/X/Feature-169813-Employee-Attributes.md")).toBe(false);
});
