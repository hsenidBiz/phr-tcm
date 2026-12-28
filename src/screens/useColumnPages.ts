// A column draws its cards a page at a time, so a person with thousands of
// items does not draw them all at once. Column counts still count every card.
import { useState } from "react";

const PAGE = 100;

/** `resetOn` names the scope and filters: every column starts over when it
 * changes. */
export function useColumnPages(resetOn: string) {
  const [page, setPage] = useState<{ sig: string; limits: Record<string, number> }>({
    sig: resetOn,
    limits: {},
  });
  if (page.sig !== resetOn) setPage({ sig: resetOn, limits: {} });
  const limits = page.sig === resetOn ? page.limits : {};
  return {
    limitOf: (column: string) => limits[column] ?? PAGE,
    showMore: (column: string) =>
      setPage({ sig: resetOn, limits: { ...limits, [column]: (limits[column] ?? PAGE) + PAGE } }),
    /** What the next press adds. */
    step: (left: number) => Math.min(PAGE, left),
  };
}
