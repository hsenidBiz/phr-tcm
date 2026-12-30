// Coverage's output, kept apart for each environment: the lines of the newest
// ask of that environment, and of no other.

import { useEffect, useRef, useState } from "react";
import { events } from "../../bindings";
import { isLatest } from "./asks";
import { OUTPUT_CAP } from "./OutputPanel";

type Kept = { ask: string; lines: string[] };

export function useAskOutput(env: string, keyOf: (env: string) => string): string[] {
  const [kept, setKept] = useState<Record<string, Kept>>({});
  const key = useRef(keyOf);
  key.current = keyOf;
  useEffect(() => {
    const listening = events.pwOutput.listen((e) => {
      const { ask, env: of, line } = e.payload;
      if (!ask || !of || !isLatest(key.current(of), ask)) return;
      setKept((all) => {
        const before = all[of]?.ask === ask ? all[of].lines : [];
        return { ...all, [of]: { ask, lines: [...before, line].slice(-OUTPUT_CAP) } };
      });
    });
    return () => void listening.then((un) => un()).catch(() => {});
  }, []);
  const now = kept[env];
  return now && isLatest(keyOf(env), now.ask) ? now.lines : [];
}
