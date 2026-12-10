import { expect, test } from "vitest";
import { requestSettingsFocus, takeSettingsFocus } from "../../src/lib/settingsFocus";

test("a focus request is taken once, and only by its own id", () => {
  requestSettingsFocus("skill-folders");
  expect(takeSettingsFocus("other")).toBe(false);
  expect(takeSettingsFocus("skill-folders")).toBe(true);
  expect(takeSettingsFocus("skill-folders")).toBe(false);
});
