import { beforeEach, expect, test } from "vitest";
import { SKILL_PROFILE_KEY, loadSkillProfile, saveSkillProfile } from "../../src/lib/skillProfile";

beforeEach(() => localStorage.clear());

test("remembers_a_profile", () => {
  saveSkillProfile("Dba");
  expect(loadSkillProfile()).toBe("Dba");
});

test("ignores_junk", () => {
  expect(loadSkillProfile()).toBeNull();
  localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify("Wizard"));
  expect(loadSkillProfile()).toBeNull();
  localStorage.setItem(SKILL_PROFILE_KEY, "not json {");
  expect(loadSkillProfile()).toBeNull();
});
