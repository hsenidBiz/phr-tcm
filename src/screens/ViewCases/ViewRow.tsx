import { ChevronDown, ChevronRight, MessageSquare } from "lucide-react";
import { memo, type MouseEvent } from "react";
import type { TestCaseFull } from "../../bindings";
import { Collapse } from "../../components/ui/collapse";
import { cn } from "../../lib/cn";
import CaseDetail from "./CaseDetail";

/** One case of the list. Memo: its handlers are made once by the list and
 * reach the list's current state themselves, so a click on one case draws
 * only the rows whose selection, open state or comment changed. */
export const ViewRow = memo(function ViewRow({
  c,
  selected,
  open,
  note,
  onCardClick,
  onToggleOpen,
  onComment,
  onSaveNote,
  idLabel,
  meta,
  index,
  measure,
  tabbable = false,
  onRowFocus,
}: {
  c: TestCaseFull;
  selected: boolean;
  open: boolean;
  note: string;
  /** Position in the list and the window's measure ref (WindowedList). */
  index?: number;
  measure?: (el: Element | null) => void;
  /** In the Tab order (useRowKeys' roving tabindex). */
  tabbable?: boolean;
  onRowFocus?: (id: number) => void;
  onCardClick: (c: TestCaseFull, e: MouseEvent) => void;
  onToggleOpen: (id: number) => void;
  onComment?: (c: TestCaseFull) => void;
  onSaveNote?: (id: number, text: string) => void;
  /** Shown instead of `#id`, for cases that have no work item yet. */
  idLabel?: string;
  /** Shown instead of the step count and automation status. */
  meta?: string;
}) {
  return (
    <li
      ref={measure}
      data-index={index}
      data-row-key={c.id}
      tabIndex={tabbable ? 0 : -1}
      onFocus={(e) => e.target === e.currentTarget && onRowFocus?.(c.id)}
      className={cn(
        "cv-row cursor-pointer select-none rounded-md border transition-colors",
        selected ? "border-accent bg-accent-soft" : "border-border hover:border-border-strong",
      )}
      onClick={(e) => onCardClick(c, e)}
      onDoubleClick={() => onToggleOpen(c.id)}
    >
      <div className="flex items-center gap-2 px-3 py-2 text-sm">
        <button
          aria-label={`Expand ${idLabel ?? `#${c.id}`}`}
          className="text-muted hover:text-accent"
          onClick={(e) => {
            e.stopPropagation();
            onToggleOpen(c.id);
          }}
        >
          {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        </button>
        <span className="id-mono text-faint">{idLabel ?? `#${c.id}`}</span>
        <span className="text-text">{c.title}</span>
        {note && onComment && (
          <button
            aria-label="Has a local comment"
            title={note}
            className="flex shrink-0 items-center gap-1 rounded-full bg-accent-soft px-2 py-0.5 text-[11px] font-medium text-accent transition-colors hover:bg-accent-soft/80"
            onClick={(e) => {
              // A focused dialog for the comment - no need to
              // expand the whole case.
              e.stopPropagation();
              onComment(c);
            }}
          >
            <MessageSquare size={11} />
            <span className="label-trim">Comment</span>
          </button>
        )}
        <span className="ml-auto text-xs text-faint">
          {meta ?? `${c.steps.length} steps · ${c.automation_status}`}
        </span>
      </div>
      <Collapse open={open}>
        <CaseDetail c={c} note={note} onSaveNote={onSaveNote && ((text) => onSaveNote(c.id, text))} />
      </Collapse>
    </li>
  );
});
