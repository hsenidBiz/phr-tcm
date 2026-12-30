// The Runner's list of past reports.

import type { PwReport } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconOpenInBrowser } from "../../lib/actionIcons";
import { Card, Hint } from "./parts";

function stats(s: { passed: number; failed: number; flaky: number; skipped: number } | null) {
  if (!s) return "";
  return [`${s.passed} passed`, `${s.failed} failed`, s.flaky ? `${s.flaky} flaky` : "", s.skipped ? `${s.skipped} skipped` : ""]
    .filter(Boolean)
    .join(", ");
}

export default function Reports({
  reports,
  error,
  onOpen,
}: {
  /** Undefined until read. */
  reports: PwReport[] | undefined;
  /** Why they could not be read; empty when they could. */
  error: string;
  onOpen: (runId: string) => void;
}) {
  return (
    <Card title="Reports" aria-label="Reports" className="shrink-0" bodyClassName="max-h-64 overflow-auto">
      {error && <p className="p-3 text-xs text-danger">{error}</p>}
      {reports && reports.length === 0 && <Hint className="p-3">No report yet. Run something first.</Hint>}
      <ul className="divide-y divide-border">
        {(reports ?? []).map((r) => (
          <li key={r.run_id} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-1.5">
            <span className="font-mono text-xs text-text">{r.run_id.replace("T", " ").replace(/-(\d\d)-(\d\d)$/, ":$1:$2")}</span>
            <span
              className={`min-w-0 flex-1 text-xs ${r.stats?.failed ? "text-danger" : r.stats ? "text-success" : "text-muted"}`}
            >
              {stats(r.stats)}
            </span>
            <Button size="sm" variant="ghost" aria-label={`Open the report of ${r.run_id}`} onClick={() => onOpen(r.run_id)}>
              <IconOpenInBrowser aria-hidden />
              Open
            </Button>
          </li>
        ))}
      </ul>
    </Card>
  );
}
