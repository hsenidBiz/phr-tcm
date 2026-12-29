// What a pipeline run's states mean: colours, words, lengths, where it went
// wrong and how far it got.

import type { PrBuild } from "../../bindings";
import { isSpace } from "../../lib/trimRuns";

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

export const isFailure = (result: string) => result === "failed" || result === "rejected";
export const isRunning = (state: string) => state === "inProgress";

export function duration(from: string, to: string) {
  if (!from) return "";
  const end = to ? new Date(to).getTime() : Date.now();
  const ms = end - new Date(from).getTime();
  if (!Number.isFinite(ms) || ms <= 0) return "";
  const mins = Math.floor(ms / 60000);
  const secs = Math.round((ms % 60000) / 1000);
  return mins > 0 ? `${mins}m ${secs}s` : `${secs}s`;
}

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
export function runningPath(b: PrBuild): string {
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

/** Colour for one log line, ADO-style: its ##[..] markers first, then the
 * colour the script `printed` it in, then outcome words. Success is checked before failure words so summary lines
 * like "Passed! - Failed: 0" read green. */
export function logLineTone(line: string, printed = ""): string {
  const l = line.toLowerCase();
  if (l.includes("##[error]")) return "text-danger";
  if (l.includes("##[warning]")) return "text-warning";
  if (l.includes("##[section]") || l.startsWith("starting:")) return "text-accent";
  if (printed) return printed;
  if (/\bpassed\b|\bsucceeded\b|\bsuccess\b/.test(l)) return "text-success";
  if (/\berror\b|\bfailed\b|\bexception\b|\bfatal\b/.test(l)) return "text-danger";
  if (/\bwarning\b|\bwarn\b/.test(l)) return "text-warning";
  return "text-muted";
}

/** Splits a leading ISO timestamp off an ADO log line so it can render
 * dimmed, the way ADO's own pane does. */
export function splitStamp(line: string): [string, string] {
  const m = /^\d{4}-\d{2}-\d{2}T[\d:.]+Z?/.exec(line);
  if (!m) return ["", line];
  // At most one space after the stamp is part of the separator. A line
  // break in the rest means the whole line is not one log line.
  const rest = line.slice(m[0].length);
  const text = rest.length > 0 && isSpace(rest[0]) ? rest.slice(1) : rest;
  if (/[\n\r\u2028\u2029]/.test(text)) return ["", line];
  return [m[0], text];
}

/** The new runs, with the stages known before for a run whose stages were not
 * read this time: a failed read comes back as none, and must not empty the
 * window someone is reading. */
export function keepStages(before: PrBuild[] | undefined, now: PrBuild[]): PrBuild[] {
  const known = new Map(before?.map((b) => [b.id, b.stages]));
  return now.map((b) => (b.stages.length === 0 && known.get(b.id)?.length ? { ...b, stages: known.get(b.id)! } : b));
}

/** True while a run is going, or has ended with stages kept from when it was. */
export function stillMoving(b: PrBuild): boolean {
  return b.status !== "completed" || b.stages.some((s) => s.state === "inProgress");
}

/** True when every run is over and its stages were read, so nothing changes. */
export function settled(builds: PrBuild[]): boolean {
  return builds.length > 0 && builds.every((b) => b.status === "completed" && (b.stages.length > 0 || b.result === "canceled"));
}
