// One step's log. Read every few seconds while the step is running, so it
// fills in the way Azure DevOps's own pane does.

import { useQuery } from "@tanstack/react-query";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { commands } from "../../bindings";
import { IconConfirm, IconCopy, IconStepLog } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import { cn } from "../../lib/cn";
import { unwrap } from "../../lib/ipc";
import { toast } from "../../lib/toast";
import { isSpace, trimEndWhile } from "../../lib/trimRuns";
import { CodeBlock, type CodeLine } from "../ui/code-block";
import { logLineTone, splitStamp } from "./status";
import { readTerminalLine } from "./terminalCodes";

export const WRAP_KEY = "tcm-v2-log-wrap";

/** How close to the end still counts as reading the end, in pixels. */
const END_SLACK = 8;

function toLine(line: string): CodeLine {
  const [stamp, printed] = splitStamp(line);
  const { text, tone } = readTerminalLine(printed);
  return { stamp, text, tone: logLineTone(text, tone), marked: text.toLowerCase().includes("##[error]") };
}

const readWrap = () => localStorage.getItem(WRAP_KEY) !== "off";

/** Memoised: typing in the tree's search must not walk the log again. */
export const LogPane = memo(function LogPane({
  org,
  project,
  buildId,
  title,
  logId,
  live,
  finished,
}: {
  org: string;
  project: string;
  buildId: number;
  title: string;
  logId: number;
  live: boolean;
  /** The step has ended, so its log will not change again. */
  finished: boolean;
}) {
  const log = useQuery({
    queryKey: ["build-log", org, project, buildId, logId],
    // `final`: asked for after the step had ended, so it is the whole log.
    queryFn: async () => ({ final: finished, text: await unwrap(commands.buildLog(org, project, buildId, logId)) }),
    // A last read that failed is tried again; the pane still shows half a log.
    refetchInterval: ({ state }) =>
      live ? 5000 : state.status === "error" && state.data?.final === false ? 15_000 : false,
    staleTime: (query) => (query.state.data?.final ? Infinity : 0),
    retry: false,
  });
  // A finished step never shows a copy read while it was running, except the
  // one already on screen when it finished, until the whole log arrives.
  const watched = useRef(!finished);
  if (!finished) watched.current = true;
  const usable = log.data && (!finished || log.data.final || watched.current);

  const [wrap, setWrap] = useState(readWrap);
  const [copied, setCopied] = useState(false);
  const raw = usable ? log.data!.text : "";
  const lines = useMemo(() => trimEndWhile(raw, isSpace).split("\n").map(toLine), [raw]);

  const box = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  const wasLive = useRef(live);
  // A live log follows its end, but only while the reader is at the end.
  useLayoutEffect(() => {
    const el = box.current;
    if (el && wasLive.current && atEnd.current) el.scrollTop = el.scrollHeight;
  }, [lines]);

  if (live) wasLive.current = true;

  // The step finished while open: the polling stops, so read the rest once.
  const { refetch } = log;
  const partial = finished && log.data?.final === false;
  const { dataUpdatedAt } = log;
  useEffect(() => {
    // Joins a read already going; a live one that lands then is asked again.
    if (partial) void refetch({ cancelRefetch: false });
  }, [partial, dataUpdatedAt, refetch]);

  const toggleWrap = () => {
    setWrap(!wrap);
    try {
      localStorage.setItem(WRAP_KEY, wrap ? "off" : "on");
    } catch {
      // session-only
    }
  };

  const copy = async () => {
    try {
      await copyText(raw.split("\n").map((line) => readTerminalLine(line).text).join("\n"));
      setCopied(true);
      // Long enough to register, short enough that the button is ready
      // again by the time anyone wants it.
      setTimeout(() => setCopied(false), 1500);
    } catch {
      toast.error("Could not copy the log.");
    }
  };

  const CopyIcon = copied ? IconConfirm : IconCopy;
  const button =
    "flex shrink-0 items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs transition-colors disabled:opacity-40 motion-reduce:transition-none";

  return (
    <section aria-label="Step log" className="flex min-h-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-2 border-b border-border px-3 py-2">
        <IconStepLog aria-hidden="true" className="h-3.5 w-3.5 shrink-0 text-muted" />
        <h3 className="min-w-0 flex-1 break-words text-sm font-semibold text-text">{title}</h3>
        {live && (
          <span className="shrink-0 rounded-full bg-accent-soft px-2 py-0.5 text-[11px] font-medium text-accent">
            <span className="label-trim">running</span>
          </span>
        )}
        <button
          aria-pressed={wrap}
          className={cn(
            button,
            wrap ? "border-accent/40 bg-accent-soft text-accent" : "border-border text-muted hover:text-text",
          )}
          onClick={toggleWrap}
        >
          <span className="label-trim">Wrap lines</span>
        </button>
        <button
          aria-label="Copy log"
          title="Copy the whole log to the clipboard"
          disabled={!raw}
          className={cn(
            button,
            copied ? "border-success/60 text-success" : "border-border text-muted hover:border-accent hover:text-accent",
          )}
          onClick={copy}
        >
          <CopyIcon aria-hidden="true" className="h-3.5 w-3.5" />
          <span className="label-trim">{copied ? "Copied" : "Copy log"}</span>
        </button>
      </header>
      <div className="min-h-0 flex-1">
        {log.isError && !usable ? (
          <p className="id-mono p-3 text-xs text-danger">{log.error.message}</p>
        ) : !usable ? (
          <p className="id-mono p-3 text-xs text-faint">Loading log…</p>
        ) : (
          <CodeBlock
            ref={box}
            lines={lines}
            wrap={wrap}
            onScroll={(e) => {
              const el = e.currentTarget;
              atEnd.current = el.scrollHeight - el.scrollTop - el.clientHeight < END_SLACK;
            }}
            footer={
              <>
                {log.isError && <p className="px-3 pt-1 text-warning">The log could not be refreshed.</p>}
                {live && <p className="px-3 pt-1 text-accent">● still running…</p>}
              </>
            }
          />
        )}
      </div>
    </section>
  );
});
