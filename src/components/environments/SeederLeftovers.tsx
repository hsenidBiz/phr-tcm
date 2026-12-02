// The Seeder card's Leftovers panel: what a clean-up could not delete, the
// tags nothing has cleaned up, and the latest deletions. Find leftovers asks
// the seeder, through the browser signed in to the environment, which live
// cycles carry a tag from this machine whose run is over; each can be
// deleted after a dry run says what would go. A delete is permanent.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { commands, type SeederCycle, type SeederDeleteReport } from "../../bindings";
import { IconCancel, IconRemove, IconSearch } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import { Button } from "../ui/button";
import { Modal } from "../ui/modal";

/** What the confirm says. Exported so a test reads the same words. */
export function confirmText(name: string, totalRows: number): string {
  return `Permanently delete ${name}? This removes ${totalRows} rows and can't be undone.`;
}

/** The react-query key of an environment's trace. */
export const seederTraceKey = (envId: string) => ["seeder-trace", envId] as const;

function when(ms: number | null): string {
  return ms === null ? "" : new Date(ms).toLocaleString();
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

type Pending = { cycle: SeederCycle; report: SeederDeleteReport };

export default function SeederLeftovers({ envId, disabled = false }: { envId: string; disabled?: boolean }) {
  const qc = useQueryClient();
  const trace = useQuery({
    queryKey: seederTraceKey(envId),
    queryFn: () => unwrapStr(commands.seederTrace(envId)),
  });
  const [found, setFound] = useState<SeederCycle[] | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [problem, setProblem] = useState("");
  const [busy, setBusy] = useState(false);

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setProblem("");
    try {
      await work();
    } catch (e) {
      setProblem(message(e));
    } finally {
      setBusy(false);
    }
  };

  const find = () =>
    run(async () => {
      setFound(await unwrapStr(commands.seederFindLeftovers(envId)));
      await qc.invalidateQueries({ queryKey: seederTraceKey(envId) });
    });

  /** The dry run first: the confirm shows what the seeder says would go. */
  const ask = (cycle: SeederCycle) =>
    run(async () => {
      const report = await unwrapStr(commands.seederDeleteCycle(envId, cycle.id, true));
      setPending({ cycle, report });
    });

  const confirm = () =>
    run(async () => {
      if (!pending) return;
      const { cycle } = pending;
      setPending(null);
      const done = await unwrapStr(commands.seederDeleteCycle(envId, cycle.id, false));
      setFound((list) => (list ? list.filter((c) => c.id !== cycle.id) : list));
      toast.success(`Deleted ${done.name} (${done.total_rows ?? 0} rows).`);
      await qc.invalidateQueries({ queryKey: seederTraceKey(envId) });
    });

  const view = trace.data;
  const earlier = (view?.open_tags ?? []).filter((t) => t.from_earlier_start);
  const leftovers = view?.leftovers ?? [];
  const deletions = view?.deletions ?? [];

  return (
    <div className="space-y-2 rounded-md border border-border p-2">
      <div className="flex flex-wrap items-center gap-2">
        <h4 className="min-w-0 flex-1 text-xs font-semibold text-text">Leftovers</h4>
        <Button size="sm" variant="outline" disabled={busy || disabled} onClick={find}>
          <IconSearch aria-hidden />
          Find leftovers
        </Button>
      </div>

      {trace.isError && <p className="text-xs text-danger">{message(trace.error)}</p>}

      {(leftovers.length > 0 || earlier.length > 0) && (
        <ul className="space-y-1" aria-label="Not cleaned up">
          {leftovers.map((l, i) => (
            <li key={`l${i}`} className="text-xs text-muted">
              <span className="font-medium text-text">{l.name || `Tag ${l.tag}`}</span> - {l.reason}{" "}
              <span className="text-faint">{when(l.at_ms)}</span>
            </li>
          ))}
          {earlier.map((t) => (
            <li key={`t${t.tag}`} className="text-xs text-muted">
              <span className="font-medium text-text">Tag {t.tag}</span> from {t.owner} was never cleaned up{" "}
              <span className="text-faint">{when(t.issued_ms)}</span>
            </li>
          ))}
        </ul>
      )}

      {found !== null && (
        <div className="space-y-1">
          {found.length === 0 ? (
            <p className="text-xs text-faint">No leftover cycles on the site.</p>
          ) : (
            <ul className="space-y-1" aria-label="Leftover cycles">
              {found.map((c) => (
                <li key={c.id ?? c.name} className="flex items-center gap-2 text-xs">
                  <span className="min-w-0 flex-1 truncate text-text">{c.name}</span>
                  <span className="text-faint">{c.status}</span>
                  {c.id !== null && (
                    <Button size="sm" variant="outline" disabled={busy || disabled} aria-label={`Delete ${c.name}`} onClick={() => ask(c)}>
                      <IconRemove aria-hidden />
                      Delete
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      {deletions.length > 0 && (
        <div className="space-y-1">
          <h5 className="text-xs font-medium text-muted">Recent deletions</h5>
          <ul className="space-y-0.5" aria-label="Recent deletions">
            {deletions.map((d, i) => (
              <li key={`d${i}`} className="text-xs text-faint">
                {d.name} ({d.total_rows ?? 0} rows) by {d.by}, {when(d.at_ms)}
              </li>
            ))}
          </ul>
        </div>
      )}

      {!trace.isPending && leftovers.length === 0 && earlier.length === 0 && deletions.length === 0 && found === null && (
        <p className="text-xs text-faint">Nothing to clean up.</p>
      )}

      {problem && (
        <p role="alert" className="text-xs text-danger">
          {problem}
        </p>
      )}

      {pending && (
        <Modal onClose={() => setPending(null)} className="flex w-full max-w-md flex-col gap-3 p-5" label="Delete a leftover cycle">
          <p className="text-sm text-text">{confirmText(pending.cycle.name, pending.report.total_rows ?? 0)}</p>
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="ghost" onClick={() => setPending(null)}>
              <IconCancel aria-hidden />
              Cancel
            </Button>
            <Button size="sm" variant="danger" disabled={busy} onClick={confirm}>
              <IconRemove aria-hidden />
              Delete
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
