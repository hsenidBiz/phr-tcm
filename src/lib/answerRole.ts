// The role the person answers the wiki questions as (BA or Solution Engineer),
// remembered per machine the way generatorFeature.ts remembers the feature.
// A preference, not cached data. The strings are the generated `AnswerRole`.
import { useSyncExternalStore } from "react";

export const ANSWER_ROLE_KEY = "tcm-v2-answer-role";

export type AnswerRoleChoice = "ba" | "solution_engineer";

const listeners = new Set<() => void>();

export function answerRoleSnapshot(): AnswerRoleChoice | null {
  try {
    const v = localStorage.getItem(ANSWER_ROLE_KEY);
    return v === "ba" || v === "solution_engineer" ? v : null;
  } catch {
    return null;
  }
}

export function setAnswerRole(role: AnswerRoleChoice | null): void {
  try {
    if (role === null) localStorage.removeItem(ANSWER_ROLE_KEY);
    else localStorage.setItem(ANSWER_ROLE_KEY, role);
  } catch {
    // storage unavailable -> nothing is remembered
  }
  for (const l of listeners) l();
}

function subscribe(cb: () => void): () => void {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}

export function useAnswerRole(): AnswerRoleChoice | null {
  return useSyncExternalStore(subscribe, answerRoleSnapshot);
}
