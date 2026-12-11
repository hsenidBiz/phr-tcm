import { useEffect, useState } from "react";
import { events, type PublishStep } from "../../bindings";

export type PublishProgressNow = { feature: string; done: number; total: number; step: PublishStep };

/**
 * How far a publish for `feature` has got, or null when none is running. Events for
 * another feature are ignored; the one that says `finished` ends it.
 */
export function usePublishProgress(feature: string | null): PublishProgressNow | null {
  const [now, setNow] = useState<PublishProgressNow | null>(null);
  useEffect(() => {
    const un = events.skillPublishProgress.listen((e) => {
      const p = e.payload;
      if (p.feature !== feature) return;
      setNow(p.finished ? null : { feature: p.feature, done: p.done, total: p.total, step: p.step });
    });
    return () => {
      setNow(null);
      un.then((f) => f()).catch(() => {});
    };
  }, [feature]);
  return now && now.feature === feature ? now : null;
}
