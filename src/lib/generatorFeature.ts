// The last feature the person looked at in the Test Case Generator, remembered
// per machine the way prefs.ts remembers the org and project. A preference,
// not cached data (R6).
import { useSyncExternalStore } from "react";

export const GENERATOR_FEATURE_KEY = "tcm-v2-generator-feature";

const listeners = new Set<() => void>();

export function generatorFeatureSnapshot(): string | null {
  try {
    return localStorage.getItem(GENERATOR_FEATURE_KEY);
  } catch {
    return null;
  }
}

export function setGeneratorFeature(feature: string | null): void {
  try {
    if (feature === null) localStorage.removeItem(GENERATOR_FEATURE_KEY);
    else localStorage.setItem(GENERATOR_FEATURE_KEY, feature);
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

export function useGeneratorFeature(): string | null {
  return useSyncExternalStore(subscribe, generatorFeatureSnapshot);
}
