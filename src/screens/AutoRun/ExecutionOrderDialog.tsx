// Auto Test's own execution order for a PBI. The list starts in the planned
// order (the saved one, else the suggested one). When the run pauses, the
// list is split into batches: a "Batch N (k cases)" heading, then the pause
// before that batch (settings to set, shared state to put back), then its
// cases - the order the review, Past runs and the report use too. Run Tests
// has its own order and this does not touch it.

import { useCloseOnEnvironmentChange } from "../../hooks/useCloseOnEnvironmentChange";
import { useSetUpEnvironment } from "../../hooks/useSetUpEnvironment";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { commands, type AutoRunSuiteRef, type PlanView } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Modal } from "../../components/ui/modal";
import { MODAL_LARGE } from "./modalWidths";
import { IconCancel, IconConfirm, IconUndo } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { logUi } from "../../lib/uiLog";
import type { SuiteCase } from "../../lib/suiteOrder";
import CaseOrderList from "../ManageCases/CaseOrderList";
import { runScopeOf } from "../../lib/scope";
import { batchLabel, fetchPlan, pauseLines, planBatches } from "./plan";
import { useHoldsUnsavedWork } from "../../hooks/useHoldsUnsavedWork";

export default function ExecutionOrderDialog({
  org,
  project,
  pbiId,
  suite = null,
  cases,
  onClose,
}: {
  org: string;
  project: string;
  pbiId: number;
  /** Set when the cases are a test suite's: the order belongs to the suite
   * then, and `pbiId` is 0. */
  suite?: AutoRunSuiteRef | null;
  /** The cases to order, in list order, with their titles. */
  cases: SuiteCase[];
  onClose: () => void;
}) {
  // What it holds is this environment's: it never outlives a switch.
  useCloseOnEnvironmentChange(onClose);
  const setUpIn = useSetUpEnvironment();
  const titleId = useId();
  const scope = runScopeOf(pbiId, suite);
  const scopeLabel = suite ? `suite ${suite.plan_id}/${suite.suite_id}` : `PBI ${pbiId}`;
  const titles = useMemo(() => new Map(cases.map((c) => [c.id, c.title])), [cases]);
  const titleOf = (id: number) => titles.get(id);
  const [plan, setPlan] = useState<PlanView | null>(null);
  const [loaded, setLoaded] = useState(false);
  /** The first plan's order, and whether an order of its own was saved: the
   * baseline Save and Use suggested order are judged against. */
  const [baseline, setBaseline] = useState<number[] | null>(null);
  const [savedOnDisk, setSavedOnDisk] = useState(false);
  const [failed, setFailed] = useState(false);
  /** Counts the questions asked, so an old answer cannot overwrite a newer one. */
  const asked = useRef(0);
  const [order, setOrder] = useState<SuiteCase[]>(cases);
  const [touched, setTouched] = useState(false);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let live = true;
    const mine = ++asked.current;
    void fetchPlan(org, project, scope, cases.map((c) => c.id)).catch(() => null).then((p) => {
      if (!live || mine !== asked.current) return;
      setPlan(p);
      setFailed(p == null);
      if (p) {
        setOrder(p.order.map((id) => ({ id, title: titles.get(id) ?? "" })));
        setBaseline(p.order);
        setSavedOnDisk(p.saved);
      }
      setLoaded(true);
    });
    return () => {
      live = false;
    };
    // The dialog is mounted fresh on every open with the cases it was given.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const unchanged = baseline != null && order.every((c, i) => c.id === baseline[i]);
  // With no first plan to compare with, anything moved counts.
  useHoldsUnsavedWork(baseline != null ? !unchanged : loaded && touched);

  /** The list was moved: work out its reset points again. The old lines
   * stay on screen until the answer arrives. */
  const moved = (next: SuiteCase[]) => {
    setOrder(next);
    setTouched(true);
    const mine = ++asked.current;
    void fetchPlan(org, project, scope, cases.map((c) => c.id), next.map((c) => c.id)).catch(() => null).then((p) => {
      if (mine !== asked.current) return;
      setFailed(p == null);
      if (p) setPlan(p);
    });
  };

  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    setError("");
    try {
      await work();
      onClose();
    } catch (e) {
      // The raw error can name the profile folder: it goes to the app log,
      // and the person gets a sentence.
      logUi(`auto-run: the execution order for ${scopeLabel} was not saved: ${e instanceof Error ? e.message : String(e)}`);
      setError("Could not save the order. Try again, or see Settings → Logs.");
      setBusy(false);
    }
  };
  const save = () => run(() => unwrapStr(commands.autoRunSaveOrder(scope, order.map((c) => c.id), setUpIn())));
  const useSuggested = () => run(() => unwrapStr(commands.autoRunClearOrder(scope, setUpIn())));

  return (
    <Modal
      onClose={() => !busy && onClose()}
      labelledBy={titleId}
      className={`${MODAL_LARGE} flex flex-col gap-3 p-4`}
    >
      <h2 id={titleId} className="text-sm font-semibold text-text">Execution order</h2>
      <p className="text-xs text-muted">
        The order Auto Test uses for this PBI on this machine. Run Tests keeps its own order.
      </p>
      {plan?.counts && (
        <p className="text-xs text-warning">
          {`this order needs ${plan.counts[0]} pauses; the suggested order needs ${plan.counts[1]}`}
        </p>
      )}
      {!loaded && <p className="text-xs text-muted">Working out the order…</p>}
      {failed && <p className="text-xs text-danger">Could not work out the order.</p>}
      {error && <p className="text-xs text-danger">{error}</p>}
      {loaded && (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <CaseOrderList
            cases={order}
            selected={selected}
            onChange={moved}
            onSelect={setSelected}
            ariaLabel="Auto Test execution order"
            disabled={busy}
            noteBefore={(id) => {
              const batch = planBatches(plan).find((b) => b.ids[0] === id);
              if (!batch) return null;
              const lines = batch.pause ? pauseLines(batch.pause, titleOf) : [];
              return (
                <div className="space-y-1 pt-1">
                  <h3 className="text-xs font-semibold text-text">{batchLabel(batch.n, batch.ids.length)}</h3>
                  {lines.length > 0 && (
                    <div className="space-y-0.5 border-l-2 border-l-warning bg-surface-2 px-3 py-1.5 text-xs text-warning">
                      {lines.map((l) => (
                        <p key={l}>{l}</p>
                      ))}
                    </div>
                  )}
                </div>
              );
            }}
          />
        </div>
      )}
      <div className="flex items-center justify-end gap-2">
        <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        {savedOnDisk && (
          <Button variant="outline" size="sm" disabled={busy} onClick={useSuggested}>
            <IconUndo aria-hidden />
            Use suggested order
          </Button>
        )}
        <Button size="sm" disabled={busy || !loaded || failed || unchanged} onClick={save}>
          <IconConfirm aria-hidden />
          Save order
        </Button>
      </div>
    </Modal>
  );
}
