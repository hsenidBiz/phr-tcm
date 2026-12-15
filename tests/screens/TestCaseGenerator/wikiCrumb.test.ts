import { expect, test } from "vitest";
import { isTemplatePage, wikiCrumb, wikiName } from "../../../src/screens/TestCaseGenerator/wikiCrumb";

test("up to four parents show in full", () => {
  expect(
    wikiCrumb(
      "/HRMWiki/PD-AI-Journey-Pilot/PD-Feature-Documentation/Feature-169813-Employee-Attributes/FRD-169813.md",
      "HRMWiki",
    ),
  ).toBe("HRMWiki › HRMWiki › PD AI Journey Pilot › PD Feature Documentation › Feature 169813 Employee Attributes");
  expect(wikiCrumb("/A/B/page.md", "W")).toBe("W › A › B");
  expect(wikiCrumb("/A/page.md", "W")).toBe("W › A");
});

test("a deeper path keeps the first parent and the last two around an ellipsis", () => {
  expect(wikiCrumb("/A/B/C/D/E/page.md", "W")).toBe("W › A › … › D › E");
});

test("a dash shows as a space and %2D as a hyphen, in names and in the location", () => {
  expect(wikiName("Geo-Fencing-Re%2DRun.md")).toBe("Geo Fencing Re-Run");
  expect(wikiName("Hot%2dFix")).toBe("Hot-Fix");
  expect(wikiName("Q%26A")).toBe("Q&A");
  expect(wikiName("100%-done")).toBe("100% done");
  expect(wikiName("Plain")).toBe("Plain");
  expect(wikiCrumb("/US%2D&%2DUACs/Re%2DRun/page.md", "W")).toBe("W › US-&-UACs › Re-Run");
  expect(wikiCrumb("/US-%26-UACs/Feature-1/page.md", "W")).toBe("W › US & UACs › Feature 1");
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
