// The Runner's output panel: the lines of the run that is going, kept to the
// newest OUTPUT_CAP, and Stop.

import { useEffect, useRef, useState } from "react";
import { Button } from "../../components/ui/button";
import { IconStop } from "../../lib/actionIcons";
import { Card } from "./parts";

/** The most output lines the panel keeps; older ones fall off the top. */
export const OUTPUT_CAP = 5000;

/** Runs `f` at the next frame (a timer where there are no frames); the
 * answer cancels it. */
function nextFrame(f: () => void): () => void {
  if (typeof requestAnimationFrame === "function") {
    const id = requestAnimationFrame(f);
    return () => cancelAnimationFrame(id);
  }
  const id = setTimeout(f, 16);
  return () => clearTimeout(id);
}

/** `lines` with only the newest OUTPUT_CAP kept. */
const capped = (lines: string[]) => (lines.length > OUTPUT_CAP ? lines.slice(lines.length - OUTPUT_CAP) : lines);

/** The panel's lines: `addLine` as they stream, `clearOutput`, and
 * `setOutput` for what goes above a run's own. */
export function useRunOutput() {
  const [output, setOutput] = useState<string[]>([]);
  /** Lines come in bursts: they wait here and reach the panel once per
   * frame, so a busy run is one render a frame, not one a line. */
  const pending = useRef<string[]>([]);
  const cancelFlush = useRef<(() => void) | null>(null);
  const addLine = (line: string) => {
    pending.current = capped([...pending.current, line]);
    cancelFlush.current ??= nextFrame(() => {
      cancelFlush.current = null;
      const lines = pending.current;
      pending.current = [];
      setOutput((o) => capped([...o, ...lines]));
    });
  };
  /** Empties the panel, and drops any line still waiting for its frame. */
  const clearOutput = () => {
    cancelFlush.current?.();
    cancelFlush.current = null;
    pending.current = [];
    setOutput([]);
  };

  // Lines still waiting for their frame go with the screen.
  useEffect(
    () => () => {
      cancelFlush.current?.();
      cancelFlush.current = null;
    },
    [],
  );
  return { output, setOutput, addLine, clearOutput };
}

export default function OutputPanel({
  output,
  status,
  statusTone,
  active,
  onStop,
}: {
  output: string[];
  status: string;
  statusTone: string;
  /** A command of this Runner is going: Stop works. */
  active: boolean;
  onStop: () => void;
}) {
  /** The output panel, and whether it follows new lines (it does until the
   * person scrolls up from the bottom). */
  const logRef = useRef<HTMLPreElement>(null);
  const follow = useRef(true);
  useEffect(() => {
    const el = logRef.current;
    if (el && follow.current) el.scrollTop = el.scrollHeight;
  }, [output]);

  return (
    <Card
      title="Output"
      className="min-[1400px]:flex min-[1400px]:min-h-0 min-[1400px]:flex-1 min-[1400px]:flex-col"
      bodyClassName="min-[1400px]:flex min-[1400px]:min-h-0 min-[1400px]:flex-1 min-[1400px]:flex-col"
      actions={
        <>
          {/* Always there, so a screen reader hears it change. */}
          <span role="status" className={status ? `text-xs ${statusTone}` : "sr-only"}>
            {status}
          </span>
          <Button size="sm" variant="outline" disabled={!active} onClick={onStop}>
            <IconStop aria-hidden />
            Stop
          </Button>
        </>
      }
    >
      <pre
        ref={logRef}
        role="log"
        aria-label="Run output"
        onScroll={(e) => {
          const el = e.currentTarget;
          follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
        }}
        className="h-72 overflow-auto bg-bg p-3 font-mono text-xs leading-relaxed text-text min-[1400px]:h-auto min-[1400px]:min-h-40 min-[1400px]:flex-1"
      >
        {output.length > 0 ? (
          output.join("\n")
        ) : (
          <span className="text-faint">{active ? "Starting…" : "No run yet. Output appears here as a run goes."}</span>
        )}
      </pre>
    </Card>
  );
}
