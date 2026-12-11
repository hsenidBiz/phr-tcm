import { useRef, useState } from "react";
import { commands, type AskAnswer, type PendingAsk } from "../../bindings";
import MarkdownView from "../../components/MarkdownView";
import { Button } from "../../components/ui/button";
import { Textarea } from "../../components/ui/input";
import { IconCancel, IconConfirm, IconEdit, IconGoTo, IconPost } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import { readPublishPlan } from "./model";
import PublishConfirm from "./PublishConfirm";

/** One question the assistant is waiting on. Only a button press answers it (R5, R15). */
function AskBody({ ask }: { ask: PendingAsk }) {
  const [busy, setBusy] = useState(false);
  const [changing, setChanging] = useState(false);
  const [note, setNote] = useState("");
  const inFlight = useRef(false);

  const answer = async (a: AskAnswer) => {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    try {
      await unwrapStr(commands.skillAskAnswer(ask.id, a));
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
      // Only a failure frees the buttons. After a success the panel stays disabled until the
      // keyed remount (the next ask, or none) replaces it.
      inFlight.current = false;
      setBusy(false);
    }
  };
  const yes = (label: string) => (
    <Button disabled={busy} onClick={() => answer({ yes: true, text: null })}>
      <IconConfirm aria-hidden />
      {label}
    </Button>
  );
  const no = (
    <Button variant="outline" disabled={busy} onClick={() => answer({ yes: false, text: null })}>
      <IconCancel aria-hidden />
      No
    </Button>
  );

  const plan = ask.kind === "publish" ? readPublishPlan(ask.payload) : null;

  return (
    <section role="region" aria-label={ask.title} className="space-y-3 rounded-md border border-accent bg-accent-soft p-3">
      <h3 className="text-sm font-semibold text-text">{ask.title}</h3>
      <MarkdownView text={ask.text} />
      {ask.kind === "review" && (
        <>
          {ask.files.length > 0 && (
            <ul className="space-y-0.5 font-mono text-xs text-muted">
              {ask.files.map((f) => (
                <li key={f} className="break-all">
                  {f}
                </li>
              ))}
            </ul>
          )}
          {changing && (
            <Textarea
              aria-label="What needs to change"
              className="h-24 w-full"
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          )}
          <div className="flex flex-wrap gap-2">
            {yes("Looks right")}
            {changing ? (
              <Button
                variant="outline"
                disabled={busy}
                onClick={() => answer({ yes: false, text: note.trim() === "" ? null : note })}
              >
                <IconPost aria-hidden />
                Send
              </Button>
            ) : (
              <Button variant="outline" disabled={busy} onClick={() => setChanging(true)}>
                <IconEdit aria-hidden />
                Needs changes
              </Button>
            )}
          </div>
        </>
      )}
      {ask.kind === "confirm" && (
        <div className="flex flex-wrap gap-2">
          {yes("Yes")}
          {no}
        </div>
      )}
      {ask.kind === "publish" &&
        (plan ? (
          <>
            <PublishConfirm plan={plan} />
            <div className="flex flex-wrap gap-2">
              {yes("Yes, upload to the wiki")}
              {no}
            </div>
          </>
        ) : (
          <>
            <p className="text-sm text-warning">
              The details of this upload could not be read, so it cannot be checked here.
            </p>
            <div className="flex flex-wrap gap-2">{no}</div>
          </>
        ))}
    </section>
  );
}

export default function AskPanels({
  feature,
  ask,
  onShowFeature,
}: {
  feature: string | null;
  ask: PendingAsk | null;
  onShowFeature: (feature: string) => void;
}) {
  if (!ask) return null;
  if (ask.feature !== null && ask.feature !== feature) {
    const other = ask.feature;
    return (
      <div className="flex flex-wrap items-center gap-2 rounded-md border border-accent bg-accent-soft px-3 py-2 text-sm text-text">
        <span>A step for {other} is waiting for you.</span>
        <Button variant="outline" size="sm" onClick={() => onShowFeature(other)}>
          <IconGoTo aria-hidden />
          Show it
        </Button>
      </div>
    );
  }
  // Keyed by the question, so a new one never inherits the last one's state or in-flight answer.
  return <AskBody key={ask.id} ask={ask} />;
}
