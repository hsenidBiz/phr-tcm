// The sentence a board shows when it does not hold everything its scope has.
import type { BoardData } from "../bindings";

/** null when nothing is left out. `canPick`: nobody is chosen on a partial
 * Area board, so choosing someone would show all of theirs. */
export function boardNotice(data: BoardData, canPick: boolean): string | null {
  if (!canPick && !data.total_capped) return null;
  const total = `${data.total_capped ? "more than " : ""}${data.total.toLocaleString()}`;
  return (
    `Showing the ${data.items.length.toLocaleString()} most recently changed of ${total} items. ` +
    "Search looks only at these." +
    (canPick ? " Pick an assignee to see all of theirs." : "")
  );
}
