// The one read of a whole work item, shared by the work item drawer and the
// work item preview, so both use the same key and what either read is there
// for the other.

import { commands } from "../bindings";
import { CACHE, cacheKeys, persistentQuery } from "./cache";
import { unwrap } from "./ipc";

export function workItemDetailQuery(org: string, project: string, itemId: number) {
  // Seeded from disk so a reopened item paints instantly, then
  // revalidates. The write is SIZE-CAPPED: details carry inline images as
  // data: URIs, and one multi-megabyte write would trip localStorage's
  // quota handler, which clears the whole cache to recover - a bad trade
  // for one Bug's screenshots. Oversized items just skip the seed and
  // load as before.
  return {
    queryKey: ["wi-detail", org, project, itemId],
    ...persistentQuery({
      key: cacheKeys.workItemDetail(org, project, itemId),
      fetcher: () => unwrap(commands.workItemDetail(org, project, itemId)),
      ...CACHE.outcomes,
      store: (d) => JSON.stringify(d).length <= 400_000,
    }),
    retry: false as const,
  };
}
