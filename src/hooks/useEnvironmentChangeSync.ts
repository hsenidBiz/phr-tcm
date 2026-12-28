// Rust says `autorun-environment-changed` after a switch, a copy into the
// active environment and an import. Everything the webview read for the
// environment that was active is then forgotten and read again, and the
// list of environments is read afresh. An assistant's switch is also
// finished here, as the Environment card finishes the person's, and said.
// Used once, by App, beside `useAutoRunDataSync`.

import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { events, type AutorunEnvironmentChanged } from "../bindings";
import { adoptEnvironment, allowNotUpdated, envKeys, forgetEnvironmentData, readEnvList } from "../lib/environments";
import { toast } from "../lib/toast";

async function followAssistant(qc: QueryClient, change: AutorunEnvironmentChanged, by: string): Promise<void> {
  const allowFailed = change.allow_failed ?? [];
  try {
    // Read directly, not through the list query: the database has to be
    // saved before anything is told which environment is active.
    const view = await readEnvList();
    await adoptEnvironment(view);
    // A read begun before the switch must not put the old list back.
    await qc.cancelQueries({ queryKey: envKeys.list });
    qc.setQueryData(envKeys.list, view);
    void forgetEnvironmentData(qc);
    // Named by the event: a later switch may already have moved the list on.
    const name = view.environments.find((e) => e.id === change.env_id)?.name;
    toast.info(name ? `${by} switched the environment to ${name}` : `${by} switched the environment`);
    if (allowFailed.length > 0) toast.error(allowNotUpdated(allowFailed, name));
  } catch (e) {
    const why = e instanceof Error ? e.message : String(e);
    toast.error(`${by} switched the environment, but it could not be read here: ${why}`);
    if (allowFailed.length > 0) toast.error(allowNotUpdated(allowFailed, undefined));
    // Rust has moved all the same: nothing of the old one stays on screen.
    void qc.invalidateQueries({ queryKey: envKeys.list });
    void forgetEnvironmentData(qc);
  }
}

export function useEnvironmentChangeSync(): void {
  const qc = useQueryClient();
  useEffect(() => {
    // One at a time, so switches close together end on the last one.
    let queue = Promise.resolve();
    const un = events.autorunEnvironmentChanged.listen((e) => {
      const by = e.payload.by_assistant;
      if (by) {
        queue = queue.then(() => followAssistant(qc, e.payload, by));
        return;
      }
      void qc.invalidateQueries({ queryKey: envKeys.list });
      void forgetEnvironmentData(qc);
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [qc]);
}
