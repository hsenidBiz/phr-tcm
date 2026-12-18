// Pipeline history for one pull request, as a timeline of runs.
//
// The PR row shows only the latest run; this is where you dig. Each run
// expands into its stages, jobs and steps - the level ADO pins a failure
// to - with a search box and a failures-only filter for the case this
// exists to serve: "it went red, where?".

import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertCircle,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  Rocket,
  ScrollText,
  X,
} from "lucide-react";
import { Collapse, useSettled } from "./ui/collapse";
import { useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { toast } from "../lib/toast";
import { commands, type BuildStage, type PrBuild } from "../bindings";
import { cn } from "../lib/cn";
import { copyText } from "../lib/clipboard";
import { unwrap } from "../lib/ipc";
import { matchesQuery } from "../lib/search";
import { SearchInput } from "./ui/search-input";
import { Modal } from "./ui/modal";
import { trimEndWhile, isSpace } from "../lib/trimRuns";

/** Tone for a pipeline/environment outcome. Anything still moving reads as
 * accent, so "in flight" is distinct from both pass and fail. */
export function tone(state: string, result?: string) {
  const s = result && result !== "" ? result : state;
  if (s === "succeeded") return "bg-success/15 text-success";
  if (s === "partiallySucceeded") return "bg-warning/15 text-warning";
  if (s === "failed" || s === "rejected") return "bg-danger/15 text-danger";
  if (s === "inProgress" || s === "queued" || s === "scheduled") return "bg-accent-soft text-accent";
  return "bg-surface-2 text-muted"; // notStarted, canceled, skipped, pending
}

const STATE_LABEL: Record<string, string> = {
  succeeded: "succeeded",
  partiallySucceeded: "partly succeeded",
  failed: "failed",
  rejected: "rejected",
  canceled: "canceled",
  inProgress: "in progress",
  notStarted: "not started",
  queued: "queued",
  scheduled: "scheduled",
  skipped: "skipped",
  abandoned: "abandoned",
  pending: "pending",
};
export const label = (s: string) => STATE_LABEL[s] ?? s;

const isFailure = (result: string) => result === "failed" || result === "rejected";
const isRunning = (state: string) => state === "inProgress";

export function duration(from: string, to: string) {
  if (!from) return "";
  const end = to ? new Date(to).getTime() : Date.now();
  const ms = end - new Date(from).getTime();
  if (!Number.isFinite(ms) || ms <= 0) return "";
  const mins = Math.floor(ms / 60000);
  const secs = Math.round((ms % 60000) / 1000);
  return mins > 0 ? `${mins}m ${secs}s` : `${secs}s`;
}

// Named openExternal, not `open`: RunNode has an `open` state that would
// shadow it and silently turn these calls into a boolean invocation.
const openExternal = (url: string) => {
  if (!url) return;
  openUrl(url).catch(() => toast.error("Could not open the browser."));
};

/** The furthest environment a set of runs actually reached. */
export function furthest(builds: PrBuild[]): string {
  const deployed = builds.flatMap((b) => b.deployments).filter((d) => d.status === "succeeded");
  if (deployed.length > 0) return `Reached ${deployed[deployed.length - 1].environment}`;
  if (builds.some((b) => isFailure(b.result))) return "Failed before deploying";
  if (builds.some((b) => b.status !== "completed")) return "Building";
  return "Not deployed yet";
}

/** Where a run went wrong, as "Stage › Job › Step". Empty when it didn't. */
export function failurePath(b: PrBuild): string {
  for (const st of b.stages) {
    for (const j of st.jobs) {
      const task = j.tasks.find((t) => isFailure(t.result));
      if (task) return `${st.name} › ${j.name} › ${task.name}`;
    }
    if (isFailure(st.result) && st.jobs.every((j) => !j.tasks.some((t) => isFailure(t.result)))) {
      const job = st.jobs.find((j) => isFailure(j.result));
      return job ? `${st.name} › ${job.name}` : st.name;
    }
  }
  return "";
}

/** What is running right now, as "Stage › Job › Step". */
function runningPath(b: PrBuild): string {
  for (const st of b.stages) {
    if (!isRunning(st.state) && st.state !== "pending") continue;
    for (const j of st.jobs) {
      const task = j.tasks.find((t) => isRunning(t.state));
      if (task) return `${st.name} › ${j.name} › ${task.name}`;
      if (isRunning(j.state)) return `${st.name} › ${j.name}`;
    }
    if (isRunning(st.state)) return st.name;
  }
  return "";
}

function Dot({ state, result }: { state: string; result: string }) {
  const s = result || state;
  return (
    <span
      className={cn(
        "inline-block h-2 w-2 shrink-0 rounded-full",
        s === "succeeded"
          ? "bg-success"
          : isFailure(s)
            ? "bg-danger"
            : s === "inProgress"
              ? "animate-pulse bg-accent"
              : "bg-border-strong",
      )}
    />
  );
}


/** Colour for one log line, ADO-style: its ##[..] markers first, then
 * outcome words. Success is checked before failure words so summary lines
 * like "Passed! - Failed: 0" read green. */
export function logLineTone(line: string): string {
  const l = line.toLowerCase();
  if (l.includes("##[error]")) return "text-danger";
  if (l.includes("##[warning]")) return "text-warning";
  if (l.includes("##[section]") || l.startsWith("starting:")) return "text-accent";
  if (/\bpassed\b|\bsucceeded\b|\bsuccess\b/.test(l)) return "text-success";
  if (/\berror\b|\bfailed\b|\bexception\b|\bfatal\b/.test(l)) return "text-danger";
  if (/\bwarning\b|\bwarn\b/.test(l)) return "text-warning";
  return "text-muted";
}

/** Splits a leading ISO timestamp off an ADO log line so it can render
 * dimmed, the way ADO's own pane does. */
function splitStamp(line: string): [string, string] {
  const m = /^\d{4}-\d{2}-\d{2}T[\d:.]+Z?/.exec(line);
  if (!m) return ["", line];
  // At most one space after the stamp is part of the separator. A line
  // break in the rest means the whole line is not one log line.
  const rest = line.slice(m[0].length);
  const text = rest.length > 0 && isSpace(rest[0]) ? rest.slice(1) : rest;
  if (/[\n\r\u2028\u2029]/.test(text)) return ["", line];
  return [m[0], text];
}

/** One step's output in its own wide dialog - the inline tree stays
 * readable and the log gets the room it actually needs. Polled while the
 * step is still running, so it fills in the way ADO's pane does. */
export function LogDialog({
  org,
  project,
  buildId,
  title,
  logId,
  live,
  onClose,
}: {
  org: string;
  project: string;
  buildId: number;
  title: string;
  logId: number;
  live: boolean;
  onClose: () => void;
}) {
  const log = useQuery({
    queryKey: ["build-log", org, project, buildId, logId],
    queryFn: () => unwrap(commands.buildLog(org, project, buildId, logId)),
    // A running step keeps producing output; a finished one never changes.
    refetchInterval: live ? 5000 : false,
    staleTime: live ? 0 : Infinity,
    retry: false,
  });

  const [copied, setCopied] = useState(false);
  const raw = log.data ?? "";
  const lines = trimEndWhile(raw, isSpace).split("\n");

  const copy = async () => {
    try {
      await copyText(raw);
      setCopied(true);
      // Long enough to register, short enough that the button is ready
      // again by the time anyone wants it.
      setTimeout(() => setCopied(false), 1500);
    } catch {
      toast.error("Could not copy the log.");
    }
  };

  return (
    // No max width: build logs have long lines, and the useful width is
    // however much the window has. Resizing the window resizes this.
    <Modal onClose={onClose} className="flex h-[88vh] w-[94vw] flex-col">
      <header className="flex items-center gap-2 border-b border-border px-4 py-3">
        <ScrollText size={14} className="shrink-0 text-muted" />
        <h3 className="min-w-0 flex-1 break-words text-sm font-semibold text-text">{title}</h3>
        {live && (
          <span className="shrink-0 rounded-full bg-accent-soft px-2 py-0.5 text-[11px] font-medium text-accent">
            <span className="label-trim">running</span>
          </span>
        )}
        <button
          aria-label="Close log"
          className="shrink-0 rounded p-1 text-muted hover:text-text"
          onClick={onClose}
        >
          <X size={15} />
        </button>
      </header>
      {/* The scroll area is nested inside a non-scrolling box so the copy
          button can be pinned to the corner instead of scrolling away. */}
      <div className="relative min-h-0 flex-1">
      <div className="id-mono h-full overflow-auto bg-bg p-3 pb-12 text-[12px] leading-relaxed">
        {log.isPending ? (
          <p className="text-faint">Loading log…</p>
        ) : log.isError ? (
          <p className="text-danger">{log.error.message}</p>
        ) : (
          <>
            {lines.map((line, i) => {
              const [stamp, rest] = splitStamp(line);
              return (
                <div key={i} className="flex gap-3">
                  <span className="w-10 shrink-0 select-none text-right text-faint">{i + 1}</span>
                  {stamp && <span className="shrink-0 select-none text-faint">{stamp}</span>}
                  <span className={cn("whitespace-pre-wrap break-all", logLineTone(rest))}>
                    {rest}
                  </span>
                </div>
              );
            })}
            {live && <p className="pt-1 text-accent">● still running…</p>}
          </>
        )}
        </div>
        <button
          aria-label="Copy log"
          title="Copy the whole log to the clipboard"
          disabled={!raw}
          className={cn(
            "absolute bottom-3 right-4 flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-xs shadow-lg backdrop-blur transition-colors disabled:opacity-40",
            copied
              ? "border-success/60 bg-surface/95 text-success"
              : "border-border bg-surface/95 text-muted hover:border-accent hover:text-accent",
          )}
          onClick={copy}
        >
          {copied ? <Check size={13} /> : <Copy size={13} />}
          <span className="label-trim">{copied ? "Copied" : "Copy log"}</span>
        </button>
      </div>
    </Modal>
  );
}

/** Stage -> job -> step tree for one run, filtered by the search box. */
export function StageTree({
  stages,
  query,
  failuresOnly,
  onShowLog,
}: {
  stages: BuildStage[];
  query: string;
  failuresOnly: boolean;
  onShowLog: (view: { title: string; logId: number; live: boolean }) => void;
}) {
  const hit = (name: string) => matchesQuery([name], query);

  const filtered = stages
    .map((st) => {
      const jobs = st.jobs
        .map((j) => {
          const tasks = j.tasks.filter(
            (t) =>
              (!failuresOnly || isFailure(t.result)) &&
              (hit(t.name) || hit(j.name) || hit(st.name)),
          );
          const jobMatches = (!failuresOnly || isFailure(j.result)) && hit(j.name);
          return tasks.length > 0 || jobMatches ? { ...j, tasks } : null;
        })
        .filter((j): j is BuildStage["jobs"][number] => j !== null);
      const stageMatches = (!failuresOnly || isFailure(st.result)) && hit(st.name);
      return jobs.length > 0 || stageMatches ? { ...st, jobs } : null;
    })
    .filter((st): st is BuildStage => st !== null);

  if (filtered.length === 0) {
    return (
      <p className="py-1 text-xs text-faint">
        {failuresOnly ? "No failures in this run." : "Nothing matches that search."}
      </p>
    );
  }

  return (
    <ul className="space-y-2">
      {filtered.map((st, si) => (
        <li key={`${st.name}-${si}`} className="space-y-1">
          <div className="flex items-center gap-2 text-xs">
            <Dot state={st.state} result={st.result} />
            <span className="font-medium text-text">{st.name}</span>
            <span className="text-faint">{label(st.result || st.state)}</span>
            {duration(st.started, st.finished) && (
              <span className="text-faint">· {duration(st.started, st.finished)}</span>
            )}
          </div>
          {st.jobs.map((j, ji) => (
            <div key={`${j.name}-${ji}`} className="ml-3 space-y-1 border-l border-border pl-3">
              <div className="flex items-center gap-2 text-xs">
                <Dot state={j.state} result={j.result} />
                <span className="text-text">{j.name}</span>
                <span className="text-faint">{label(j.result || j.state)}</span>
              </div>
              {j.tasks.length > 0 && (
                <ul className="ml-3 space-y-0.5 border-l border-border pl-3">
                  {j.tasks.map((t, ti) => {
                    const key = `${st.name}/${j.name}/${t.name}/${ti}`;
                    const hasLog = t.log_id > 0;
                    return (
                    <li key={key} className="space-y-0.5">
                      <div
                        className={cn(
                          "flex items-center gap-2 rounded px-1 py-0.5 text-xs",
                          hasLog && "cursor-pointer hover:bg-surface-2",
                        )}
                        role={hasLog ? "button" : undefined}
                        title={hasLog ? "Show this step's log" : undefined}
                        onClick={() =>
                          hasLog &&
                          onShowLog({
                            title: `${j.name} › ${t.name}`,
                            logId: t.log_id,
                            live: isRunning(t.state),
                          })
                        }
                      >
                        <Dot state={t.state} result={t.result} />
                        <span
                          className={cn(
                            "truncate",
                            isFailure(t.result) ? "font-medium text-danger" : "text-muted",
                          )}
                        >
                          {t.name}
                        </span>
                        {hasLog && (
                          <ScrollText size={11} className="shrink-0 text-faint" />
                        )}
                        {duration(t.started, t.finished) && (
                          <span className="ml-auto shrink-0 text-faint">
                            {duration(t.started, t.finished)}
                          </span>
                        )}
                      </div>

                      {/* The actual reason, without opening Azure DevOps. */}
                      {t.issues.map((msg, mi) => (
                        <p
                          key={mi}
                          className="ml-4 flex items-start gap-1 rounded bg-danger/10 px-1.5 py-1 text-[11px] text-danger"
                        >
                          <AlertCircle size={11} className="mt-0.5 shrink-0" />
                          <span className="break-words">{msg}</span>
                        </p>
                      ))}
                    </li>
                    );
                  })}
                </ul>
              )}
            </div>
          ))}
        </li>
      ))}
    </ul>
  );
}

function RunNode({
  b,
  defaultOpen,
  query,
  failuresOnly,
  onShowLog,
}: {
  b: PrBuild;
  defaultOpen: boolean;
  query: string;
  failuresOnly: boolean;
  onShowLog: (view: { buildId: number; title: string; logId: number; live: boolean }) => void;
}) {
  const [open, setOpen] = useState(defaultOpen);
  // The build that opens with the dialog does not unfold; a later toggle does.
  const settled = useSettled();
  const failed = failurePath(b);
  const running = runningPath(b);
  // A search should reveal what it matched, not hide it behind a collapse.
  const expanded = open || query.trim() !== "" || failuresOnly;

  return (
    <li className="relative pl-6">
      {/* Timeline rail + node. */}
      <span className="absolute left-0 top-2 flex h-4 w-4 items-center justify-center">
        <Dot state={b.status} result={b.result} />
      </span>
      <div className="space-y-2 rounded-md border border-border bg-bg p-3">
        <button
          className="flex w-full items-center gap-2 text-left"
          aria-expanded={expanded}
          onClick={() => setOpen((o) => !o)}
        >
          {expanded ? (
            <ChevronDown size={13} className="shrink-0 text-muted" />
          ) : (
            <ChevronRight size={13} className="shrink-0 text-muted" />
          )}
          <span
            className={cn(
              "shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium",
              tone(b.status, b.result),
            )}
          >
            <span className="label-trim">{label(b.result || b.status)}</span>
          </span>
          <span className="truncate font-medium text-text">{b.name}</span>
          <span className="id-mono shrink-0 text-xs text-faint">{b.number}</span>
          <span className="shrink-0 rounded bg-surface-2 px-1.5 py-0.5 text-[10px] text-muted">
            <span className="label-trim">{b.is_validation ? "PR validation" : "CI after merge"}</span>
          </span>
        </button>

        <p className="text-xs text-faint">
          {b.started ? new Date(b.started).toLocaleString() : "Not started"}
          {duration(b.started, b.finished) && ` · ${duration(b.started, b.finished)}`}
        </p>

        {/* Lead with the answer: where it broke, or what is running now. */}
        {failed && (
          <p className="flex items-start gap-1 rounded bg-danger/10 px-2 py-1 text-xs text-danger">
            <AlertCircle size={12} className="mt-0.5 shrink-0" />
            <span>Failed at {failed}</span>
          </p>
        )}
        {!failed && running && (
          <p className="rounded bg-accent-soft px-2 py-1 text-xs text-accent">Running {running}</p>
        )}

        <Collapse open={expanded} animateIn={settled}>
          <>
            {b.stages.length > 0 ? (
              <StageTree
                stages={b.stages}
                query={query}
                failuresOnly={failuresOnly}
                onShowLog={(v) => onShowLog({ ...v, buildId: b.id })}
              />
            ) : (
              <p className="text-xs text-faint">No stage detail available for this run.</p>
            )}

            {b.deployments.length > 0 && (
              <div className="space-y-1 border-t border-border/60 pt-2">
                <p className="flex items-center gap-1 text-[11px] font-semibold text-faint">
                  <Rocket size={11} /> Environments
                </p>
                <ul className="space-y-0.5">
                  {b.deployments.map((d, i) => (
                    <li key={i} className="flex items-center gap-2 text-xs">
                      <span
                        className={cn(
                          "rounded-full px-2 py-0.5 text-[11px] font-medium",
                          tone(d.status),
                        )}
                      >
                        <span className="label-trim">{d.environment}</span>
                      </span>
                      <span className="text-faint">{label(d.status)}</span>
                      {d.on && (
                        <span className="text-faint">· {new Date(d.on).toLocaleString()}</span>
                      )}
                      {d.web_url && (
                        <button
                          aria-label={`Open ${d.release} in Azure DevOps`}
                          title={`Open ${d.release} in Azure DevOps`}
                          className="ml-auto rounded p-0.5 text-muted hover:text-accent"
                          onClick={() => openExternal(d.web_url)}
                        >
                          <ExternalLink size={11} />
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              </div>
            )}

            {b.web_url && (
              <button
                className="inline-flex items-center gap-1.5 rounded-md border border-accent/40 bg-accent-soft px-2.5 py-1 text-xs font-medium text-accent transition-colors hover:border-accent"
                onClick={() => openExternal(b.web_url)}
              >
                <ExternalLink size={11} />
                <span className="label-trim">Open in Azure DevOps</span>
              </button>
            )}
          </>
        </Collapse>
      </div>
    </li>
  );
}

export default function PipelineDialog({
  prId,
  prTitle,
  repo,
  builds,
  org,
  project,
  onClose,
}: {
  prId: number;
  prTitle: string;
  repo: string;
  builds: PrBuild[];
  org: string;
  project: string;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [failuresOnly, setFailuresOnly] = useState(false);
  const [logView, setLogView] = useState<{
    buildId: number;
    title: string;
    logId: number;
    live: boolean;
  } | null>(null);

  // Open the run that needs attention: the newest failing or running one,
  // else the newest. Anything else starts collapsed so the timeline reads.
  const focusId = useMemo(() => {
    const notable = builds.find((b) => isFailure(b.result) || b.status !== "completed");
    return (notable ?? builds[0])?.id;
  }, [builds]);

  const anyFailures = builds.some((b) => failurePath(b) !== "");

  return (
    // While a log is open, Escape must close the log, not this dialog too.
    // `Modal` decides that itself: every open modal's listener fires, and
    // only the deepest (and, at equal depth, the latest) one acts - the
    // nested LogDialog below. The `if (!logView)` guard is belt and
    // braces; it also covers a backdrop click, which has no such rule.
    <Modal
      onClose={() => {
        if (!logView) onClose();
      }}
      className="flex max-h-[85vh] w-full max-w-2xl flex-col"
    >
      <header className="flex items-start gap-3 border-b border-border px-4 py-3">
        <div className="min-w-0 flex-1">
          <h2 className="break-words text-sm font-semibold text-text">
            <span className="id-mono text-faint">!{prId}</span> {prTitle}
          </h2>
          <p className="mt-0.5 text-xs text-muted">
            {repo} · {builds.length} run{builds.length === 1 ? "" : "s"} · {furthest(builds)}
          </p>
        </div>
        <button
          aria-label="Close pipeline history"
          className="rounded p-1 text-muted hover:text-text"
          onClick={onClose}
        >
          <X size={16} />
        </button>
      </header>

      {builds.length > 0 && (
        <div className="flex items-center gap-2 border-b border-border px-4 py-2">
          <SearchInput
            aria-label="Search stages and steps"
            placeholder="Search stages, jobs and steps…"
            className="min-w-0 flex-1"
            value={query}
            onChange={setQuery}
          />
          <button
            aria-pressed={failuresOnly}
            disabled={!anyFailures}
            title={anyFailures ? "Show only failed steps" : "Nothing failed in these runs"}
            className={cn(
              "rounded border px-2 py-1 text-xs transition-colors disabled:cursor-not-allowed disabled:opacity-40",
              failuresOnly
                ? "border-danger/40 bg-danger/15 text-danger"
                : "border-border text-muted hover:text-text",
            )}
            onClick={() => setFailuresOnly((f) => !f)}
          >
            <span className="label-trim">Failures only</span>
          </button>
        </div>
      )}

      <div className="min-h-0 flex-1 overflow-y-auto p-4">
        {builds.length === 0 ? (
          <p className="text-sm text-faint">No builds found for this pull request.</p>
        ) : (
          // The rail: a single line the run nodes sit on, newest first.
          <ol className="relative space-y-3 before:absolute before:bottom-2 before:left-2 before:top-2 before:w-px before:bg-border">
            {builds.map((b) => (
              <RunNode
                key={b.id}
                b={b}
                defaultOpen={b.id === focusId}
                query={query}
                failuresOnly={failuresOnly}
                onShowLog={setLogView}
              />
            ))}
          </ol>
        )}
      </div>

      {logView && (
        <LogDialog
          org={org}
          project={project}
          buildId={logView.buildId}
          title={logView.title}
          logId={logView.logId}
          live={logView.live}
          onClose={() => setLogView(null)}
        />
      )}
    </Modal>
  );
}
