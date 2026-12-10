import { useState } from "react";
import type { BlockData } from "../../../bindings";
import { Button } from "../../../components/ui/button";
import { Textarea } from "../../../components/ui/input";
import { IconConfirm, IconEdit, IconUndo } from "../../../lib/actionIcons";

const STAYS = "In a preview this answer stays on this screen.";

function ReviewCard({ data, label }: { data: Extract<BlockData, { block: "review_panel" }>; label: string }) {
  const [answer, setAnswer] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [note, setNote] = useState("");
  return (
    <div role="group" aria-label={label} className="space-y-2 rounded-md border border-border bg-surface p-3 text-sm">
      <p className="font-medium">{data.prompt}</p>
      <ul className="list-disc space-y-0.5 pl-5">
        {data.items.map((it, i) => (
          <li key={i}>{it}</li>
        ))}
      </ul>
      {answer !== null ? (
        <div className="space-y-2">
          <p>{`You answered: ${answer}. ${STAYS}`}</p>
          <Button size="sm" variant="ghost" onClick={() => { setAnswer(null); setAsking(false); setNote(""); }}>
            <IconUndo aria-hidden />
            Change answer
          </Button>
        </div>
      ) : (
        <div className="space-y-2">
          <div className="flex gap-2">
            <Button size="sm" onClick={() => setAnswer("Looks right")}>
              <IconConfirm aria-hidden />
              Looks right
            </Button>
            <Button size="sm" variant="outline" aria-expanded={asking} onClick={() => setAsking(true)}>
              <IconEdit aria-hidden />
              Needs changes
            </Button>
          </div>
          {asking && (
            <div className="space-y-2">
              <Textarea aria-label="What needs changing" value={note} onChange={(e) => setNote(e.target.value)} rows={3} />
              <Button size="sm" onClick={() => setAnswer(note.trim() ? `Needs changes (${note.trim()})` : "Needs changes")}>
                <IconConfirm aria-hidden />
                Save answer
              </Button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** Keyed on the prompt and items, so changed content starts unanswered. */
export default function ReviewPanel(props: { data: Extract<BlockData, { block: "review_panel" }>; label: string }) {
  return <ReviewCard key={JSON.stringify([props.data.prompt, props.data.items])} {...props} />;
}
