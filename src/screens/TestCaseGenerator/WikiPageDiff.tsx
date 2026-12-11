// One wiki page's changes before a publish, one line per row, in the same
// style the queue uses for a test case's changes. The page text is
// assistant-written. The diff rows are drawn as text, never as markup; a new
// page has nothing to diff against, so its content is rendered through
// MarkdownView, which sanitizes it (marked + DOMPurify).

import { useMemo, useState } from "react";
import { InlineSegments } from "../../components/InlineDiff";
import MarkdownView from "../../components/MarkdownView";
import { Button } from "../../components/ui/button";
import { cn } from "../../lib/cn";
import { diffCounts, foldUnchanged, lineDiff, type DiffLine, type LineRow } from "../../lib/lineDiff";
import { isSavedAgain, stripLocalImages, type PublishPage } from "./model";

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

function RowView({ row }: { row: LineRow }) {
  const no = row.kind === "removed" ? row.oldNo : row.newNo;
  const [mark, tone] =
    row.kind === "added"
      ? ["+", "bg-success/10 text-success"]
      : row.kind === "removed"
        ? ["-", "bg-danger/10 text-danger"]
        : row.kind === "changed"
          ? ["±", "bg-surface-2/60 text-text"]
          : [" ", "text-muted"];
  return (
    <div data-kind={row.kind} className={cn("flex gap-2 px-2", tone)}>
      <span className="w-8 shrink-0 select-none text-right tabular-nums text-faint">{no}</span>
      <span className="w-3 shrink-0 select-none whitespace-pre">{mark}</span>
      <span className="min-w-0 whitespace-pre-wrap break-words">
        {row.kind === "changed" ? (
          <>
            {/^\s*/.exec(row.new)![0]}
            <InlineSegments segments={row.segments} />
          </>
        ) : (
          row.text
        )}
      </span>
    </div>
  );
}

function Fold({ line }: { line: Extract<DiffLine, { kind: "fold" }> }) {
  const [open, setOpen] = useState(false);
  if (open) return <>{line.rows.map((r, i) => <RowView key={i} row={r} />)}</>;
  return (
    <div className="px-2 py-0.5">
      <Button variant="ghost" size="sm" onClick={() => setOpen(true)}>
        Show {plural(line.count, "unchanged line", "unchanged lines")}
      </Button>
    </div>
  );
}

export default function WikiPageDiff({ page }: { page: PublishPage }) {
  const omitted = page.omitted !== null;
  const rows = useMemo(
    () =>
      omitted || page.action === "unchanged" || page.action === "create"
        ? []
        : lineDiff(page.oldText ?? "", page.newText ?? ""),
    [omitted, page.action, page.oldText, page.newText],
  );
  const lines = useMemo(() => foldUnchanged(rows), [rows]);

  if (omitted) {
    return <p className="text-sm text-muted">The changes to this page are too large to show here.</p>;
  }
  if (page.action === "unchanged") return <p className="text-sm text-muted">No change.</p>;
  if (page.action === "create") {
    return (
      <div className="space-y-1">
        <p className="text-sm text-muted">This page will be added.</p>
        <div className="max-h-96 overflow-auto rounded border border-border px-2 py-1">
          <MarkdownView text={stripLocalImages(page.newText ?? "")} />
        </div>
      </div>
    );
  }

  const c = diffCounts(rows);
  const alone = !c.added && !c.removed;
  const parts = [
    c.added ? `${plural(c.added, "line", "lines")} added` : "",
    c.removed ? `${plural(c.removed, "line", "lines")} removed` : "",
    c.changed ? (alone ? `${plural(c.changed, "line", "lines")} changed` : `${c.changed} changed`) : "",
  ].filter(Boolean);
  const summary = parts.length
    ? `${parts.join(", ")}.`
    : isSavedAgain(page)
      ? "Saved again with the same text."
      : "No change.";

  return (
    <div className="space-y-1">
      <p className="text-sm text-muted">{summary}</p>
      {rows.length > 0 && parts.length > 0 && (
        <div className="max-h-96 overflow-auto rounded border border-border font-mono text-xs">
          {lines.map((l, i) => (l.kind === "fold" ? <Fold key={i} line={l} /> : <RowView key={i} row={l} />))}
        </div>
      )}
    </div>
  );
}
