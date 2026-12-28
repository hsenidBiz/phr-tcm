// The environment a window that starts work was opened in. The app refuses a
// start naming another one: an assistant's switch can land before the window
// has caught up.
import { useCallback, useRef } from "react";
import { activeEnvIdSnapshot } from "../lib/activeEnv";

export function useSetUpEnvironment(): () => string {
  const held = useRef(activeEnvIdSnapshot());
  return useCallback(() => {
    // None was known at the first render: the list had not loaded yet.
    if (held.current === "") held.current = activeEnvIdSnapshot();
    return held.current;
  }, []);
}
