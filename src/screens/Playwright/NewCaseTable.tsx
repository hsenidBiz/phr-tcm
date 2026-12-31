// The cases of the new repo's Sync and Export: a tick, the case with what is
// worth knowing about it, and where it stands.

import type { NewSyncRow } from "../../bindings";
import { Checkbox } from "../../components/ui/checkbox";
import { IconWarning } from "../../lib/actionIcons";
import { CaseChangedBadge } from "../AutoRun/CaseChanged";
import CopyPrompt from "./CopyPrompt";
import { inAll, stateLabel, stateTone, tickable } from "./newSyncRules";
import { StatusBadge } from "./parts";
import { localTime } from "./syncParts";

const th = "px-3 py-2 text-left text-xs font-medium text-muted";

export default function NewCaseTable({
  rows,
  changed,
  unchecked,
  isTicked,
  tick,
  clearTicks,
  disabled,
  prompts = false,
}: {
  rows: NewSyncRow[];
  changed: ReadonlySet<number>;
  /** Cases nothing could say about: not held back, but said. */
  unchecked: ReadonlySet<number>;
  isTicked: (r: NewSyncRow) => boolean;
  tick: (ids: number[], on: boolean) => void;
  clearTicks: () => void;
  disabled: boolean;
  /** Whether a row with a prompt offers it. */
  prompts?: boolean;
}) {
  const all = rows.filter((r) => inAll(r, changed));
  // Nothing could be checked at all: said once, not on every row.
  const comparable = rows.filter((r) => r.has_script);
  const noneChecked = comparable.length > 1 && comparable.every((r) => unchecked.has(r.case_id));
  const allTicked = all.length > 0 && all.every(isTicked);
  const tickAll = (on: boolean) => {
    if (on) tick(all.map((r) => r.case_id), true);
    else {
      clearTicks();
      // Rows ticked from the start stay unticked too.
      tick(rows.filter((r) => tickable(r, changed)).map((r) => r.case_id), false);
    }
  };
  return (
    <div className="space-y-2">
      {noneChecked && (
        <p className="flex items-start gap-1.5 text-xs text-warning">
          <IconWarning aria-hidden className="mt-0.5 size-3.5 shrink-0" />
          Could not check whether these cases changed since their scripts were written.
        </p>
      )}
      <div className="overflow-x-auto rounded-lg border border-border bg-surface">
        <table className="w-full text-sm" aria-label="Cases">
          <thead className="border-b border-border bg-surface-2">
            <tr>
              <th className="w-10 px-3 py-2 text-left">
                <Checkbox checked={allTicked} disabled={disabled || all.length === 0} ariaLabel="Tick all" onCheckedChange={tickAll} />
              </th>
              <th className={th}>Case</th>
              <th className={th}>Title</th>
              <th className={th}>State</th>
              {prompts && (
                <th className={th}>
                  <span className="sr-only">Prompt</span>
                </th>
              )}
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={r.case_id} className="border-b border-border align-top last:border-b-0 hover:bg-surface-2/60">
                <td className="px-3 py-2">
                  <Checkbox
                    checked={isTicked(r)}
                    disabled={disabled || !tickable(r, changed)}
                    ariaLabel={`Tick #${r.case_id} ${r.title}`}
                    onCheckedChange={(on) => tick([r.case_id], on)}
                  />
                </td>
                <td className="whitespace-nowrap px-3 py-2 font-mono text-xs text-muted">{`#${r.case_id}`}</td>
                <td className="px-3 py-2">
                  <span className="block text-text">{r.title || "(no title)"}</span>
                  {r.problem && r.can_prepare && (
                    <span className="flex items-start gap-1.5 text-xs text-warning">
                      <IconWarning aria-hidden className="mt-0.5 size-3.5 shrink-0" />
                      {r.problem}
                    </span>
                  )}
                  {r.problem && !r.can_prepare && <span className="block text-xs text-danger">{r.problem}</span>}
                  {r.notes.map((note) => (
                    <span key={note} className="block text-xs text-muted">
                      {note}
                    </span>
                  ))}
                </td>
                <td className="px-3 py-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <StatusBadge tone={stateTone(r.state)}>{stateLabel(r.state)}</StatusBadge>
                    {changed.has(r.case_id) && <CaseChangedBadge />}
                  </div>
                  {r.state.kind === "ScriptChanged" && <div className="mt-0.5 text-xs text-muted">{r.state.why}</div>}
                  {changed.has(r.case_id) && <div className="mt-0.5 text-xs text-warning">Update its script in Auto Test first</div>}
                  {!noneChecked && unchecked.has(r.case_id) && (
                    <div className="mt-0.5 text-xs text-muted">Could not check whether the case changed</div>
                  )}
                  {r.prepared_at && <div className="mt-0.5 text-xs text-muted">{`prepared ${localTime(r.prepared_at)}`}</div>}
                </td>
                {prompts && (
                  <td className="whitespace-nowrap px-3 py-2">{r.prompt && <CopyPrompt key={r.prompt} caseId={r.case_id} prompt={r.prompt} />}</td>
                )}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
