// For what stays on screen across a switch of environment but must not
// carry over: a question waiting on a yes, a ticked box, a note about the
// environment before. An editor that holds the other environment's data
// closes instead (`useCloseOnEnvironmentChange`).

import { useEffect, useRef } from "react";
import { activeEnvIdSnapshot, subscribeActiveEnv } from "../lib/activeEnv";
import { toast } from "../lib/toast";

/** Calls `onSwitch` with the new id each time the active environment changes
 * under a mounted screen. Not when the first one arrives: that is the list
 * loading. It listens without rendering, so a whole screen is not drawn
 * again only because the list arrived. */
export function useOnEnvironmentSwitch(onSwitch: (envId: string) => void): void {
  const latest = useRef(onSwitch);
  latest.current = onSwitch;
  useEffect(() => {
    let before = activeEnvIdSnapshot();
    return subscribeActiveEnv(() => {
      const now = activeEnvIdSnapshot();
      const was = before;
      before = now;
      if (was !== "" && was !== now) latest.current(now);
    });
  }, []);
}

/** Runs a file or folder picker, and answers null when the environment
 * changed while it was open: what was picked was picked for the other one. */
export async function pickInSameEnvironment<T>(pick: () => Promise<T>): Promise<T | null> {
  const before = activeEnvIdSnapshot();
  const picked = await pick();
  if (picked === null || before === "" || activeEnvIdSnapshot() === before) return picked;
  toast.info("The environment changed while you were picking, so nothing was imported.");
  return null;
}
