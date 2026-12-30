// What stopped runs of the new repo leave behind: the repo's clean-up does not
// run, so its command for each run is shown to copy until the person says
// Done. Rust writes the command.

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { commands } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconConfirm, IconCopy } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import { unwrapStr } from "../../lib/ipc";
import { startedAt } from "./Reports";

function StoppedRun({ runId, env, onDone }: { runId: string; env: string; onDone: () => void }) {
  const command = useQuery({
    queryKey: ["pw-cleanup", runId, env],
    queryFn: () => unwrapStr(commands.pwCleanupCommand(runId, env)),
    retry: false,
    staleTime: Infinity,
  });
  const [copied, setCopied] = useState(false);
  const [failed, setFailed] = useState(false);
  const started = startedAt(runId);
  const copy = async (text: string) => {
    setFailed(false);
    try {
      await copyText(text);
      setCopied(true);
    } catch {
      setFailed(true);
    }
  };
  return (
    <li className="space-y-1">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-mono text-xs text-muted">{started}</span>
        <code className="min-w-0 flex-1 basis-64 overflow-x-auto rounded-md bg-surface-2 p-1.5 font-mono text-xs text-text">
          {command.data}
        </code>
        <Button
          size="sm"
          variant="outline"
          disabled={!command.data}
          aria-label={`Copy the clean-up command, run of ${started}`}
          onClick={() => void copy(command.data ?? "")}
        >
          {copied ? <IconConfirm aria-hidden /> : <IconCopy aria-hidden />}
          {copied ? "Copied" : "Copy"}
        </Button>
        <Button size="sm" variant="ghost" aria-label={`Done with the run of ${started}`} onClick={onDone}>
          <IconConfirm aria-hidden />
          Done
        </Button>
      </div>
      {command.isError && <p className="text-xs text-danger">{command.error.message}</p>}
      {failed && <p className="text-xs text-danger">It could not be copied. Select the command and copy it.</p>}
    </li>
  );
}

export default function StoppedNote({ runs, env, onDone }: { runs: string[]; env: string; onDone: (runId: string) => void }) {
  return (
    <section role="status" aria-label="Stopped runs" className="space-y-1.5 rounded-lg border border-warning/40 bg-warning/10 p-2">
      <p className="text-sm text-text">
        {`A stopped run in ${env} does not reach the repo's clean-up, so records it made may be left, and records it changed may not be put back. A later run does not fix that.`}
      </p>
      <p className="text-xs text-muted">
        A stopped run also leaves no results, so Re-run failures uses the run before it. To remove what one left, run its command
        in the repo, then press Done.
      </p>
      {/* Several stops scroll here rather than push the Runner off screen. */}
      <ul className="max-h-32 space-y-1.5 overflow-y-auto">
        {runs.map((id) => (
          <StoppedRun key={id} runId={id} env={env} onDone={() => onDone(id)} />
        ))}
      </ul>
    </section>
  );
}
