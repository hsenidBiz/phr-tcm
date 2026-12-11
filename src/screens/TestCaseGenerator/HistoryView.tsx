import type { SkillHistoryEntry } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Skeleton } from "../../components/ui/skeleton";
import { IconCancel } from "../../lib/actionIcons";
import { stampDate } from "./clearedCopy";
import { stageLabel } from "./model";
import { useHistory } from "./queries";
import RetryLine from "./RetryLine";

/** Every feature the organization has had, as the app returns them: a live one, or a cleared copy with its date. */
export default function HistoryView({
  org,
  onOpenLive,
  onOpenCleared,
  onClose,
}: {
  org: string;
  onOpenLive: (entry: SkillHistoryEntry) => void;
  onOpenCleared: (entry: SkillHistoryEntry) => void;
  onClose: () => void;
}) {
  const history = useHistory(org);
  return (
    <section aria-label="History" className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold text-text">History</h2>
        <Button variant="outline" size="sm" onClick={onClose}>
          <IconCancel aria-hidden />
          Close
        </Button>
      </div>
      {history.isLoading && <Skeleton className="h-24 w-full" />}
      {history.error && <RetryLine error={history.error} refetch={history.refetch} />}
      {history.data && history.data.length === 0 && <p className="text-sm text-muted">No features yet.</p>}
      {history.data && history.data.length > 0 && (
        <ul className="divide-y divide-border rounded border border-border">
          {history.data.map((e) => (
            <li key={`${e.feature}|${e.cleared ?? ""}`}>
              <button
                type="button"
                onClick={() => (e.cleared === null ? onOpenLive(e) : onOpenCleared(e))}
                className="flex w-full items-baseline justify-between gap-3 px-3 py-2 text-left text-sm hover:bg-surface-2"
              >
                <span className="min-w-0">
                  <span className="block break-words font-medium text-text">{e.title}</span>
                  <span className="block break-all text-xs text-muted">{e.feature_path}</span>
                  <span className="block text-xs text-muted">
                    {[e.local_only ? "Local only" : "Published to the wiki", `Analysis: ${stageLabel(e.analysis).text}`, `Design: ${stageLabel(e.design).text}`, `Test cases: ${stageLabel(e.upload, true).text}`].join(" · ")}
                  </span>
                </span>
                <span className="shrink-0 text-xs text-muted">{e.cleared === null ? "Live" : stampDate(e.cleared).toLocaleString()}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
