import { afterEach, expect, test } from "vitest";
import { GENERATOR_FEATURE_KEY, generatorFeatureSnapshot, setGeneratorFeature } from "../../src/lib/generatorFeature";

afterEach(() => { localStorage.clear(); setGeneratorFeature(null); });

test("the chosen feature survives a reload and can be cleared", () => {
  setGeneratorFeature("leave");
  expect(localStorage.getItem(GENERATOR_FEATURE_KEY)).toBe("leave");
  expect(generatorFeatureSnapshot()).toBe("leave");
  setGeneratorFeature(null);
  expect(localStorage.getItem(GENERATOR_FEATURE_KEY)).toBeNull();
});
