// The Experimental switch as the webview sees it. Rust owns the setting
// (AppSettings.experimental); this mirrors it in a module-scope store so a
// plain function (`sectionShown`) and a hook can both read it. The App shell
// publishes the app-settings query into it (`usePublishExperimental`).
//
// While the settings are still loading the store reads as off, so an
// experimental screen never flashes up before the setting is known.
import { useQuery } from "@tanstack/react-query";
import { useEffect, useSyncExternalStore } from "react";
import { commands } from "../bindings";
import type { Section } from "../components/Sidebar";

/** The key the app's settings are cached under (Settings, Background, ...). */
const APP_SETTINGS_KEY = ["app-settings"] as const;

/** The sidebar sections that exist only with Experimental on (and Basic mode
 * off): `test-case-generator`, `skill-previews` and `skill-finder`. */
export const EXPERIMENTAL_SECTIONS: readonly Section[] = ["test-case-generator", "skill-previews", "skill-finder"];

let on = false;
let loaded = false;
const listeners = new Set<() => void>();

function notify(): void {
  for (const l of [...listeners]) l();
}

function subscribe(cb: () => void): () => void {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}

/** Whether Experimental is on right now. False while loading. */
export function isExperimental(): boolean {
  return loaded && on;
}

/** Put what the settings say into the store. `settled` is true once the
 * settings query has answered, successfully or not. */
export function publishExperimental(next: boolean, settled: boolean): void {
  if (next === on && settled === loaded) return;
  on = next;
  loaded = settled;
  notify();
}

/** Whether the settings have answered yet, so a saved experimental tab is
 * not moved before the answer is known. */
export function experimentalSettled(): boolean {
  return loaded;
}

export function useExperimentalSettled(): boolean {
  return useSyncExternalStore(subscribe, experimentalSettled);
}

export function useExperimental(): boolean {
  return useSyncExternalStore(subscribe, isExperimental);
}

/** Mounted once in the app shell: follows the settings query into the store. */
export function usePublishExperimental(): void {
  const settings = useQuery({ queryKey: APP_SETTINGS_KEY, queryFn: () => commands.getAppSettings() });
  const next = settings.data?.experimental === true;
  const settled = settings.data !== undefined || settings.isError;
  useEffect(() => {
    publishExperimental(next, settled);
  }, [next, settled]);
}

/** Tests only: set Experimental and mark the store loaded. */
export function setExperimentalForTest(next: boolean): void {
  publishExperimental(next, true);
}

/** Tests only: back to off and still loading. */
export function resetExperimentalStore(): void {
  on = false;
  loaded = false;
  notify();
}
