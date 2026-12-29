// The right-hand side for a picked run, stage or job, and the errors Azure
// DevOps attached to a picked step.

import { openUrl } from "@tauri-apps/plugin-opener";
import type { PrBuild } from "../../bindings";
import { cn } from "../../lib/cn";
import { IconDeployments, IconOpenInBrowser, IconStepIssue } from "../../lib/actionIcons";
import { toast } from "../../lib/toast";
import type { Picked } from "./pipelineTree";
import { duration, failurePath, label, runningPath, tone } from "./status";

const openExternal = (url: string) => {
  if (!url) return;
  openUrl(url).catch(() => toast.error("Could not open the browser."));
};

function Pill({ state, result }: { state: string; result: string }) {
  return (
    <span className={cn("shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium", tone(state, result))}>
      <span className="label-trim">{label(result || state)}</span>
    </span>
  );
}

const times = (started: string, finished: string) =>
  [started ? new Date(started).toLocaleString() : "Not started", duration(started, finished)]
    .filter(Boolean)
    .join(" · ");

function Environments({ build }: { build: PrBuild }) {
  if (build.deployments.length === 0) return null;
  return (
    <div className="space-y-1 border-t border-border/60 pt-2">
      <p className="flex items-center gap-1 text-[11px] font-semibold text-faint">
        <IconDeployments aria-hidden="true" className="h-3 w-3" /> Environments
      </p>
      <ul className="space-y-0.5">
        {build.deployments.map((d, i) => (
          <li key={i} className="flex items-center gap-2 text-xs">
            <span className={cn("rounded-full px-2 py-0.5 text-[11px] font-medium", tone(d.status))}>
              <span className="label-trim">{d.environment}</span>
            </span>
            <span className="text-faint">{label(d.status)}</span>
            {d.on && <span className="text-faint">· {new Date(d.on).toLocaleString()}</span>}
            {d.web_url && (
              <button
                aria-label={`Open ${d.release} in Azure DevOps`}
                title={`Open ${d.release} in Azure DevOps`}
                className="ml-auto rounded p-0.5 text-muted hover:text-accent"
                onClick={() => openExternal(d.web_url)}
              >
                <IconOpenInBrowser aria-hidden="true" className="h-3 w-3" />
              </button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function RunDetail({ picked }: { picked: Picked }) {
  const { build: b, stage, job } = picked;
  const part = job ?? stage;
  const failed = failurePath(b);
  const running = runningPath(b);
  return (
    <section aria-label="Run details" className="h-full space-y-3 overflow-y-auto p-4">
      <div className="flex flex-wrap items-center gap-2">
        {part ? (
          <Pill state={part.state} result={part.result} />
        ) : (
          <Pill state={b.status} result={b.result} />
        )}
        <h3 className="min-w-0 break-words text-sm font-medium text-text">{part ? part.name : b.name}</h3>
        {!part && <span className="id-mono text-xs text-faint">{b.number}</span>}
      </div>
      {part && <p className="text-xs text-faint">{times(part.started, part.finished)}</p>}

      <div className="flex flex-wrap items-center gap-2 text-xs text-faint">
        {part && (
          <span>
            Run {b.name} <span className="id-mono">{b.number}</span>
          </span>
        )}
        <span className="rounded bg-surface-2 px-1.5 py-0.5 text-[10px] text-muted">
          <span className="label-trim">{b.is_validation ? "PR validation" : "CI after merge"}</span>
        </span>
        {!part && <span>{times(b.started, b.finished)}</span>}
      </div>

      {/* Lead with the answer: where it broke, or what is running now. */}
      {failed && (
        <p className="flex items-start gap-1 rounded bg-danger/10 px-2 py-1 text-xs text-danger">
          <IconStepIssue aria-hidden="true" className="mt-0.5 h-3 w-3 shrink-0" />
          <span>Failed at {failed}</span>
        </p>
      )}
      {!failed && running && (
        <p className="rounded bg-accent-soft px-2 py-1 text-xs text-accent">Running {running}</p>
      )}
      {b.stages.length === 0 && <p className="text-xs text-faint">No stage detail available for this run.</p>}

      <Environments build={b} />

      {b.web_url && (
        <button
          className="inline-flex items-center gap-1.5 rounded-md border border-accent/40 bg-accent-soft px-2.5 py-1 text-xs font-medium text-accent transition-colors hover:border-accent motion-reduce:transition-none"
          onClick={() => openExternal(b.web_url)}
        >
          <IconOpenInBrowser aria-hidden="true" className="h-3 w-3" />
          <span className="label-trim">Open in Azure DevOps</span>
        </button>
      )}
    </section>
  );
}

/** The actual reason, without opening Azure DevOps. */
export function StepIssues({ issues }: { issues: string[] }) {
  if (issues.length === 0) return null;
  return (
    <ul aria-label="Step issues" className="max-h-40 shrink-0 space-y-1 overflow-y-auto border-b border-border p-2">
      {issues.map((msg, i) => (
        <li key={i} className="flex items-start gap-1 rounded bg-danger/10 px-1.5 py-1 text-[11px] text-danger">
          <IconStepIssue aria-hidden="true" className="mt-0.5 h-3 w-3 shrink-0" />
          <span className="break-words">{msg}</span>
        </li>
      ))}
    </ul>
  );
}
