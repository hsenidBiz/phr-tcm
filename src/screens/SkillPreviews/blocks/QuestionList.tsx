import type { BlockData } from "../../../bindings";

export default function QuestionList({ data, label }: { data: Extract<BlockData, { block: "question_list" }>; label: string }) {
  return (
    <ul aria-label={label} className="space-y-2">
      {data.questions.map((q, i) => (
        <li key={i} className="rounded-md border border-border bg-surface p-2 text-sm">
          <p className="font-medium">{q.question}</p>
          {q.answer ? <p>{q.answer}</p> : <p className="text-muted">Not answered yet</p>}
        </li>
      ))}
    </ul>
  );
}
