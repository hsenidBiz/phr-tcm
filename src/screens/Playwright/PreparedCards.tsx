// What Prepare wrote: a card per case with its prompt, the folder of the
// files, and how the prompts are used.

import { useEffect, useRef, useState } from "react";
import { commands, type Prepared, type PrepareResult } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconBrowse, IconWarning } from "../../lib/actionIcons";
import { unwrapStr } from "../../lib/ipc";
import CopyPrompt from "./CopyPrompt";
import { Hint } from "./parts";

export default function PreparedCards({
  clone,
  result,
}: {
  clone: string;
  /** `notes`: what a person should know before using a case's prompt. */
  result: Omit<PrepareResult, "cases"> & { cases: (Prepared & { notes?: string[] })[] };
}) {
  const [error, setError] = useState("");
  // What Prepare made takes the focus: the button that made it may be gone.
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), [result]);
  const openFolder = () => {
    setError("");
    void unwrapStr(commands.pwNewOpenHandover(clone)).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  };
  return (
    <section className="space-y-2" aria-label="Prepared">
      <div className="flex flex-wrap items-center gap-2">
        <h3 ref={heading} tabIndex={-1} className="min-w-0 flex-1 text-sm font-semibold text-text">
          Prepared
        </h3>
        <Button size="sm" variant="outline" onClick={openFolder}>
          <IconBrowse aria-hidden />
          Open folder
        </Button>
      </div>
      <Hint>Paste each prompt into Claude Code, opened in the new repo. One case at a time.</Hint>
      {result.record_error && <p className="text-xs text-warning">{result.record_error}</p>}
      {error && (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
      <ul className="space-y-2" aria-label="Prepared cases">
        {result.cases.map((c) => (
          <li key={c.case_id} className="flex items-start gap-3 rounded-lg border border-border bg-surface px-3 py-2">
            <span className="min-w-0 flex-1">
              <span className="block text-sm text-text">
                <span className="mr-2 font-mono text-xs text-muted">{`#${c.case_id}`}</span>
                {c.title}
              </span>
              <span className="block text-xs text-muted">{c.update ? "Changes the test already in the repo" : "Writes a new test"}</span>
              {c.notes?.map((note) => (
                <span key={note} className="flex items-start gap-1.5 text-xs text-warning">
                  <IconWarning aria-hidden className="mt-0.5 size-3.5 shrink-0" />
                  {note}
                </span>
              ))}
            </span>
            <CopyPrompt key={c.prompt} caseId={c.case_id} prompt={c.prompt} />
          </li>
        ))}
      </ul>
    </section>
  );
}
