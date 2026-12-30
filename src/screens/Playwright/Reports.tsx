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

/** What a run's report says when its sign-in or another setup step failed. */
export const SETUP_FAILED = "Sign-in or another setup step failed, so no test ran.";

/** When a run started. The new repo's ids are in UTC and are shown in local
 * time; the current repo's are local already. */
export function startedAt(runId: string) {
  const utc = /^(\d{4})(\d\d)(\d\d)T(\d\d)(\d\d)(\d\d)Z-/.exec(runId);
  if (!utc) return runId.replace("T", " ").replace(/-(\d\d)-(\d\d)$/, ":$1:$2");
  const [y, mo, d, h, mi, s] = utc.slice(1).map(Number);
  const t = new Date(Date.UTC(y, mo - 1, d, h, mi, s));
  const two = (n: number) => String(n).padStart(2, "0");
  return `${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())} ${two(t.getHours())}:${two(t.getMinutes())}:${two(t.getSeconds())}`;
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
            <span className="font-mono text-xs text-text">{startedAt(r.run_id)}</span>
            {r.env && <span className="text-xs text-muted">{r.env}</span>}
            <span
              className={`min-w-0 flex-1 text-xs ${r.stats?.failed || r.stats?.setup_failed ? "text-danger" : r.stats ? "text-success" : "text-muted"}`}
            >
              {r.stats?.setup_failed ? SETUP_FAILED : stats(r.stats)}
            </span>
            <Button size="sm" variant="ghost" aria-label={`Open the report of ${r.env ? `${r.env}, ${startedAt(r.run_id)}` : r.run_id}`} onClick={() => onOpen(r.run_id)}>
              <IconOpenInBrowser aria-hidden />
              Open
            </Button>
          </li>
        ))}
      </ul>
    </Card>
  );
}
