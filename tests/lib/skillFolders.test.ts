import { expect, test } from "vitest";
import { folderName } from "../../src/lib/skillFolders";

test("folderName is the last segment of either slash style", () => {
  expect(folderName("C:\\Work\\Proj\\")).toBe("Proj");
  expect(folderName("C:/Work/My Proj")).toBe("My Proj");
  expect(folderName("C:\\")).toBe("C:");
});
