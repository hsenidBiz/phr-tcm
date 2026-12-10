import { useState } from "react";
import type { BlockData } from "../../../bindings";
import { Button } from "../../../components/ui/button";
import { IconCancel, IconConfirm, IconUndo } from "../../../lib/actionIcons";

/** An inline card, not a modal: a preview must not trap focus or cover the screen. */
function ConfirmCard({ data, label }: { data: Extract<BlockData, { block: "confirm_dialog" }>; label: string }) {
  const [answer, setAnswer] = useState<string | null>(null);
  return (
    <div role="group" aria-label={label} className="space-y-2 rounded-md border border-border bg-surface p-3 text-sm">
      <p className="font-medium">{data.question}</p>
      {data.detail && <p className="text-muted">{data.detail}</p>}
      {answer !== null ? (
        <div className="space-y-2">
          <p>{`You answered: ${answer}. In a preview this answer stays on this screen.`}</p>
          <Button size="sm" variant="ghost" onClick={() => setAnswer(null)}>
            <IconUndo aria-hidden />
            Change answer
          </Button>
        </div>
      ) : (
        <div className="flex gap-2">
          <Button size="sm" onClick={() => setAnswer("Yes")}>
            <IconConfirm aria-hidden />
            Yes
          </Button>
          <Button size="sm" variant="outline" onClick={() => setAnswer("No")}>
            <IconCancel aria-hidden />
            No
          </Button>
        </div>
      )}
    </div>
  );
}

/** Keyed on the question, so a changed question starts unanswered. */
export default function ConfirmDialog(props: { data: Extract<BlockData, { block: "confirm_dialog" }>; label: string }) {
  return <ConfirmCard key={JSON.stringify([props.data.question, props.data.detail])} {...props} />;
}
