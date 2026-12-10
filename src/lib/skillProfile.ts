import type { Profile } from "../bindings";

export const SKILL_PROFILE_KEY = "tcm-v2-skill-profile";

const PROFILES: readonly Profile[] = ["Developer", "BusinessAnalyst", "Dba", "Qa"];

/** The profile this person chose last, or null when none is stored or the value is not one of ours. */
export function loadSkillProfile(): Profile | null {
  try {
    const raw = localStorage.getItem(SKILL_PROFILE_KEY);
    if (raw === null) return null;
    const value: unknown = JSON.parse(raw);
    return PROFILES.find((p) => p === value) ?? null;
  } catch {
    return null;
  }
}

export function saveSkillProfile(p: Profile): void {
  try {
    localStorage.setItem(SKILL_PROFILE_KEY, JSON.stringify(p));
  } catch {
    // Storage unavailable: the choice just isn't remembered.
  }
}
