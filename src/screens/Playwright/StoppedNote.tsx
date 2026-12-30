// What a stopped run of the new repo leaves behind: the repo's clean-up does
// not run, so its command for that run is shown to copy. Rust writes the
// command.

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { commands } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconConfirm, IconCopy } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import { unwrapStr } from "../../lib/ipc";

/** The last stopped run per folder and environment, while the app is open:
 * leaving the environment or the tab must not lose its command. */
const stopped = new Map<string, string>();
const at = (clone: string, env: string) => JSON.stringify([clone, env]);
export const stoppedRun = (clone: string, env: string) => stopped.get(at(clone, env)) ?? null;
export function keepStoppedRun(clone: string, env: string, runId: string | null) {
  if (runId) stopped.set(at(clone, env), runId);
  else stopped.delete(at(clone, env));
}
/** Test hook: forget every stopped run, as a restart would. */
export const forgetStoppedRuns = () => stopped.clear();

export default function StoppedNote({ runId, env }: { runId: string; env: string }) {
  const command = useQuery({
    queryKey: ["pw-cleanup", runId, env],
    queryFn: () => unwrapStr(commands.pwCleanupCommand(runId, env)),
    retry: false,
    staleTime: Infinity,
  });
  const [copied, setCopied] = useState(false);
  const [failed, setFailed] = useState(false);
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
    <section aria-label="Stopped run" className="space-y-1.5 rounded-lg border border-warning/40 bg-warning/10 p-2">
      <p className="text-sm text-text">
        {`The stopped run in ${env} did not reach the repo's clean-up, so records it made may be left, and records it changed may not be put back. A later run does not fix that.`}
      </p>
      <p className="text-xs text-muted">A stopped run also leaves no results, so Re-run failures uses the run before it.</p>
      {command.isError && <p className="text-xs text-danger">{command.error.message}</p>}
      {command.data && (
        <>
          <p className="text-xs text-muted">To remove what it left, run this in the repo:</p>
          <div className="flex flex-wrap items-center gap-2">
            <code className="min-w-0 flex-1 overflow-x-auto rounded-md bg-surface-2 p-2 font-mono text-xs text-text">{command.data}</code>
            <Button size="sm" variant="outline" aria-label="Copy the clean-up command" onClick={() => void copy(command.data)}>
              {copied ? <IconConfirm aria-hidden /> : <IconCopy aria-hidden />}
              {copied ? "Copied" : "Copy"}
            </Button>
          </div>
        </>
      )}
      {failed && <p className="text-xs text-danger">It could not be copied. Select the command and copy it.</p>}
    </section>
  );
}
