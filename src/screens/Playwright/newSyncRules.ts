// The new repo's Sync and Export, the parts with no React in them: what each
// state is called and coloured, and which rows can be ticked.

import type { NewSyncRow, NewSyncState } from "../../bindings";
import type { Tone } from "./parts";

/** The query keys of the states and of the case text "Case changed" reads. */
export const NEW_SYNC_KEY = "pw-new-sync";
export const NEW_CASES_KEY = "pw-new-cases";

const STATES: Record<NewSyncState["kind"], [label: string, tone: Tone]> = {
  NotInRepo: ["Not in the repo", "info"],
  HandedOver: ["Handed over", "neutral"],
  UpToDate: ["Up to date", "success"],
  ScriptChanged: ["Script changed", "warning"],
  NotLinked: ["Not linked to TCM", "muted"],
  NoScript: ["No script", "muted"],
};

export const stateLabel = (s: NewSyncState): string => STATES[s.kind][0];
export const stateTone = (s: NewSyncState): Tone => STATES[s.kind][1];

/** `changed`: the cases Auto Test marks Case changed. */
export const tickable = (r: NewSyncRow, changed: ReadonlySet<number>): boolean => r.can_prepare && !changed.has(r.case_id);

export const preparedCount = (n: number): string => `Prepared ${n} ${n === 1 ? "case" : "cases"}`;

/** What "all" ticks: a test that is current, or that TCM did not write, is
 * only prepared when a person ticks it. */
export const inAll = (r: NewSyncRow, changed: ReadonlySet<number>): boolean =>
  tickable(r, changed) && r.state.kind !== "NotLinked" && r.state.kind !== "UpToDate";
