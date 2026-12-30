// What is said when a run takes more tests than were picked.

import type { Widened } from "../../bindings";
import { plural } from "../../lib/plural";

export function widenedText(widened: Widened, runs: number, failed: boolean): string {
  const asked = failed ? `${plural(widened.picked, "test")} failed.` : `You picked ${plural(widened.picked, "test")}.`;
  return `${asked} This runs ${runs}, because ${widened.reason}.`;
}
