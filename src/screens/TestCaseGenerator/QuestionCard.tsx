import { Input, Textarea } from "../../components/ui/input";
import type { QuestionItem, QuestionTable } from "./questions";
import UacLinks from "./UacLinks";

export type AnswerDraft = { answer: string; doc: string };

function metaLine(item: QuestionItem): string {
  return [
    item.forWhom && `For ${item.forWhom}`,
    item.status,
    item.raised && `Raised ${item.raised}`,
    item.onDiagram && `On the diagram: ${item.onDiagram}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

const UAC_HEADERS = new Set(["uacs", "uac", "source"]);

function TableView({ q, table, onUac }: { q: number; table: QuestionTable; onUac?: (label: string) => void }) {
  const label = table.header.includes("Edge case") ? `Edge cases for Q${q}` : `Table for Q${q}`;
  return (
    <table aria-label={label} className="w-full text-left text-sm">
      <thead>
        <tr className="text-muted">
          {table.header.map((h, i) => (
            <th key={i} className="px-2 py-1 font-medium">
              {h}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {table.rows.map((r, i) => (
          <tr key={i} className="border-t border-border">
            {r.map((c, j) => (
              <td key={j} className="px-2 py-1 align-top">
                {UAC_HEADERS.has((table.header[j] ?? "").trim().toLowerCase()) ? <UacLinks text={c} onUac={onUac} /> : c}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export default function QuestionCard({
  item,
  draft,
  onDraft,
  disabled,
  onUac,
}: {
  item: QuestionItem;
  draft: AnswerDraft;
  onDraft: (d: AnswerDraft) => void;
  disabled: boolean;
  /** Open a UAC reference in Documents; absent where there is no Documents tab. */
  onUac?: (label: string) => void;
}) {
  const meta = metaLine(item);
  const docWithoutAnswer = draft.doc.trim() !== "" && draft.answer.trim() === "";
  return (
    <article
      aria-label={`Q${item.q}. ${item.question}`}
      data-question={item.q}
      data-uac-origin={`Q${item.q}`}
      tabIndex={-1}
      className="flex flex-col gap-2 rounded-md border border-border bg-surface p-3"
    >
      <h4 className="text-sm font-semibold text-text">{`Q${item.q}. ${item.question}`}</h4>
      {meta && <p className="text-xs text-muted">{meta}</p>}
      {item.sources.length > 0 && (
        <ul className="flex flex-col gap-1 text-sm">
          {item.sources.map((s, i) => (
            <li key={i} className="grid grid-cols-[minmax(6rem,auto)_1fr] gap-2">
              <span className="text-muted">{s.source}</span>
              <span>{s.says}</span>
            </li>
          ))}
        </ul>
      )}
      {item.tables.map((t, i) => (
        <TableView key={i} q={item.q} table={t} onUac={onUac} />
      ))}
      {item.answered && (
        <div className="flex flex-col gap-1 text-sm">
          <span className="text-xs text-muted">Current answer</span>
          <p className="whitespace-pre-wrap text-text">{item.answer}</p>
          <p className="text-xs text-muted">{`Answered by ${item.answeredBy} on ${item.answeredOn}`}</p>
          {item.documentUpdated && (
            <p className="text-xs text-muted">{`Document updated: ${item.documentUpdated}`}</p>
          )}
        </div>
      )}
      <Textarea
        aria-label={`Answer to Q${item.q}`}
        className="min-h-20 w-full"
        disabled={disabled}
        value={draft.answer}
        onChange={(e) => onDraft({ ...draft, answer: e.target.value })}
      />
      <Input
        aria-label={`Document updated for Q${item.q}`}
        placeholder="Document updated"
        disabled={disabled}
        value={draft.doc}
        onChange={(e) => onDraft({ ...draft, doc: e.target.value })}
      />
      {docWithoutAnswer && <p className="text-xs text-warning">Write an answer to save Document updated.</p>}
    </article>
  );
}
