// The new repo's overview: its modules with their spec counts, and totals.
// The same answer carries the header's health line.

import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { commands } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { Card, Hint, Stat } from "./parts";

/** The query key of the overview; the folder, then the environment. */
export const OVERVIEW_KEY = "pw-new-overview";

/** The overview of the new repo at `clone`; empty reads nothing. */
export function useNewOverview(clone: string, env: string) {
  return useQuery({
    queryKey: [OVERVIEW_KEY, clone, env],
    queryFn: () => unwrapStr(commands.pwNewOverview(clone)),
    enabled: clone !== "",
    retry: false,
    staleTime: Infinity,
    refetchOnMount: "always",
    // Only the same folder's answer stands in while another is read.
    placeholderData: (before, query) => (query?.queryKey[1] === clone ? before : undefined),
  });
}

export default function NewOverview({ clone, env, shown }: { clone: string; env: string; shown: boolean }) {
  const overview = useNewOverview(clone, env);
  // Read again each time it is shown: the repo may have changed meanwhile.
  const was = useRef(shown);
  const { refetch } = overview;
  useEffect(() => {
    if (shown && !was.current) void refetch({ cancelRefetch: false });
    was.current = shown;
  }, [shown, refetch]);
  const o = overview.data;
  return (
    <section className="space-y-4" aria-label="Repo overview">
      {overview.isError && (
        <p role="alert" className="whitespace-pre-wrap text-xs text-danger">
          {overview.error.message}
        </p>
      )}
      {overview.isLoading && <Hint>Reading the repo…</Hint>}
      {o && (
        <>
          <div className="grid grid-cols-3 gap-3">
            <Stat play={shown} value={o.modules.length} label={o.modules.length === 1 ? "module" : "modules"} />
            <Stat play={shown} value={o.specs} label={o.specs === 1 ? "spec" : "specs"} />
            <Stat play={shown} value={o.environments} label={o.environments === 1 ? "environment" : "environments"} />
          </div>
          <Card title="Modules">
            {o.modules.length === 0 ? (
              <Hint className="p-3">No specs under tests/specs yet.</Hint>
            ) : (
              <ul className="divide-y divide-border" aria-label="Modules and their specs">
                {o.modules.map((m) => (
                  <li key={m.path.join("/")} className="flex flex-wrap items-center gap-x-3 px-3 py-1.5">
                    <span className="min-w-0 flex-1 break-words text-sm text-text">{m.path.join(" / ")}</span>
                    <span className="text-xs tabular-nums text-muted">{`${m.specs} ${m.specs === 1 ? "spec" : "specs"}`}</span>
                  </li>
                ))}
              </ul>
            )}
          </Card>
        </>
      )}
      <Hint>Accounts and Sync for this repo come later. Both still work for the current repo.</Hint>
    </section>
  );
}
