// Adapted from affectUI (https://github.com/flohoeller/affectui), MIT, Copyright (c) 2026 Florian Höller (adfects).
//
// An assistant's recent tool calls: one line while closed, one row per call
// when opened. A row is the tool's name, whether it worked and how long it
// took - never its arguments or result, and there is no Retry.

import { useEffect, useId, useState } from "react";
import type { RecentCall } from "../../bindings";
import { IconCallDone, IconCallFailed, IconCallRunning, IconHideDetails, IconShowDetails } from "../../lib/actionIcons";
import { SpinHolder } from "./spin-holder";

/** A finished call's length: tenths of a second, then minutes. */
function took(ms: number): string {
  if (ms < 60_000) return `${(Math.floor(ms / 100) / 10).toFixed(1)}s`;
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}m ${String(seconds % 60).padStart(2, "0")}s`;
}

/** A running call's length so far, in whole seconds. */
function soFar(ms: number): string {
  return ms < 60_000 ? `${Math.floor(ms / 1000)}s` : took(ms);
}

/** The time now, read again each second while `ticking`. */
function useNow(ticking: boolean): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!ticking) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [ticking]);
  return now;
}

function Row({ call, now }: { call: RecentCall; now: number }) {
  const running = call.outcome === "running";
  const failed = call.outcome === "failed";
  const Icon = running ? IconCallRunning : failed ? IconCallFailed : IconCallDone;
  const time = running
    ? soFar(Math.max(0, now - (call.started_ms ?? now)))
    : call.duration_ms === null
      ? ""
      : took(call.duration_ms);
  return (
    <li className="flex items-center gap-1.5">
      <SpinHolder spinning={running} className="motion-reduce:animate-none">
        <Icon aria-hidden className={`size-3.5 ${failed ? "text-danger" : running ? "text-accent" : "text-success"}`} />
      </SpinHolder>
      <span className="min-w-0 truncate font-mono text-text">{call.tool}</span>
      <span className={failed ? "text-danger" : "text-muted"}>{running ? "Running" : failed ? "Failed" : "Done"}</span>
      <span className="ml-auto shrink-0 tabular-nums text-faint">{time}</span>
    </li>
  );
}

/** `calls` newest first; nothing is drawn for none. `owner` is whose they are,
 * for a screen reader that hears the button on its own. */
export default function ToolCalls({ owner, calls }: { owner: string; calls: RecentCall[] }) {
  // The ids of the calls on screen while open. The next assistant can take
  // the same label, so a list holding none of them starts closed again.
  const [shown, setShown] = useState<number[] | null>(null);
  if (shown !== null && (shown.length !== calls.length || calls.some((c, i) => c.id !== shown[i]))) {
    setShown(calls.some((c) => shown.includes(c.id)) ? calls.map((c) => c.id) : null);
  }
  const open = shown !== null;
  const listId = useId();
  const running = calls.find((c) => c.outcome === "running");
  const now = useNow(open && running !== undefined);
  if (calls.length === 0) return null;
  // Only the last few are kept, so the line counts what it lists.
  const summary = running
    ? `Using ${running.tool}`
    : calls.length === 1
      ? "Last tool call"
      : `Last ${calls.length} tool calls`;
  const Chevron = open ? IconHideDetails : IconShowDetails;

  return (
    <div className="text-xs">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        onClick={() => setShown(open ? null : calls.map((c) => c.id))}
        className="flex max-w-full items-center gap-1 rounded text-muted hover:text-text focus-visible:outline-2 focus-visible:outline-accent"
      >
        <Chevron aria-hidden className="size-3.5 shrink-0" />
        <span className="sr-only">{owner}: </span>
        <span className="truncate">{summary}</span>
      </button>
      {open && (
        <ul id={listId} aria-label="Recent tool calls" className="mt-1 space-y-1 pl-4">
          {calls.map((c) => (
            <Row key={c.id} call={c} now={now} />
          ))}
        </ul>
      )}
    </div>
  );
}
