// The output of the new repo's listing this screen is waiting for. Its run id
// is not told to whoever asked for it, so the command holding the slot is
// looked up: a listing or dry count of this environment is this screen's.
// Lines of a run not looked up yet wait; another environment's are dropped.

import { useCallback, useEffect, useRef } from "react";
import { commands } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";

/** How often the slot is looked at while a listing is waited for: it often
 * prints only just before it ends, when it can no longer be looked up. */
const LOOK_MS = 250;

export function useOwnListing({
  env,
  listing,
  onLine,
}: {
  /** The new repo's environment; empty for none, or for the current repo. */
  env: string;
  /** This screen's own list is being asked for. */
  listing: boolean;
  onLine: (line: string) => void;
}) {
  const live = useRef({ env, listing, onLine });
  live.current = { env, listing, onLine };
  const own = useRef(new Set<number>());
  const other = useRef(new Set<number>());
  const held = useRef(new Map<number, string[]>());
  const looking = useRef(false);

  const look = useCallback(async () => {
    if (looking.current) return;
    looking.current = true;
    try {
      const asked = live.current.env;
      const now = await unwrapStr(commands.pwRepoRunning());
      const l = live.current;
      if (!now || !l.listing || l.env !== asked) return;
      if (now.brief && now.kind === "New" && now.env === asked) {
        own.current.add(now.run);
        held.current.get(now.run)?.forEach(l.onLine);
      } else other.current.add(now.run);
      held.current.delete(now.run);
    } catch {
      // Not looked up: its lines are not shown.
    } finally {
      looking.current = false;
    }
  }, []);

  useEffect(() => {
    if (!listing || !env) return;
    void look();
    const timer = setInterval(() => void look(), LOOK_MS);
    const [mine, theirs, waiting] = [own.current, other.current, held.current];
    return () => {
      clearInterval(timer);
      for (const of of [mine, theirs, waiting]) of.clear();
    };
  }, [env, listing, look]);

  /** A line that no run of this screen claims. */
  return useCallback(
    (run: number, line: string) => {
      if (!live.current.listing || !live.current.env) return;
      if (own.current.has(run)) return live.current.onLine(line);
      if (other.current.has(run)) return;
      held.current.set(run, [...(held.current.get(run) ?? []), line]);
      void look();
    },
    [look],
  );
}
