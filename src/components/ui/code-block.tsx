// Adapted from affectUI (https://github.com/flohoeller/affectui), MIT, Copyright (c) 2026 Florian Höller (adfects).
//
// Numbered lines of plain text in a scrolling box. The numbers stay put
// while long lines scroll sideways, lines can wrap instead, and a line can
// be marked. Each line is memoised: a build log can run to tens of
// thousands of them, and a refresh must only draw the new ones.
//
// Wrapped lines off screen are not laid out, so a resize stays quick on a
// long log. The last 200 always are: the end of the box is then exactly
// where it says, and following a live log lands on it. Unwrapped lines are
// all laid out, since the sideways scroll is as wide as the longest.

import { memo, useMemo, type CSSProperties, type ReactNode, type Ref, type UIEventHandler } from "react";
import { cn } from "../../lib/cn";

export type CodeLine = {
  text: string;
  /** A timestamp or the like, dimmed, before the text. */
  stamp?: string;
  /** The text's colour class. */
  tone?: string;
  marked?: boolean;
};

const Line = memo(function Line({ n, text, stamp, tone, marked, wrap }: CodeLine & { n: number; wrap: boolean }) {
  return (
    <div
      className={cn(
        "code-line flex gap-3 pr-3",
        marked && "bg-danger/10",
        wrap &&
          "[&:nth-last-child(n+201)]:[content-visibility:auto] [&:nth-last-child(n+201)]:[contain-intrinsic-size:auto_20px]",
      )}
      data-marked={marked || undefined}
    >
      <span
        className={cn(
          "sticky left-0 w-[calc(var(--code-digits)*1ch+1.25rem)] shrink-0 select-none border-l-2 bg-bg pr-1 text-right tabular-nums text-faint",
          marked ? "border-danger" : "border-transparent",
        )}
      >
        {n}
      </span>
      {stamp && <span className="shrink-0 select-none text-faint">{stamp}</span>}
      <span className={cn(wrap ? "min-w-0 whitespace-pre-wrap break-all" : "whitespace-pre", tone)}>{text}</span>
    </div>
  );
});

export function CodeBlock({
  lines,
  wrap,
  footer,
  ref,
  onScroll,
}: {
  lines: CodeLine[];
  wrap: boolean;
  footer?: ReactNode;
  /** The box that scrolls. */
  ref?: Ref<HTMLDivElement>;
  onScroll?: UIEventHandler<HTMLDivElement>;
}) {
  const rows = useMemo(
    () =>
      lines.map((line, i) => (
        <Line
          key={i}
          n={i + 1}
          text={line.text}
          stamp={line.stamp}
          tone={line.tone}
          marked={line.marked}
          wrap={wrap}
        />
      )),
    [lines, wrap],
  );
  return (
    <div
      ref={ref}
      onScroll={onScroll}
      // Reachable by Tab, so the arrow keys can scroll it.
      tabIndex={0}
      role="region"
      aria-label="Log lines"
      className="id-mono h-full overflow-auto bg-bg py-2 text-[12px] leading-relaxed"
      style={{ "--code-digits": String(lines.length).length } as CSSProperties}
    >
      <div className={wrap ? undefined : "w-max min-w-full"}>
        {rows}
      </div>
      {footer}
    </div>
  );
}
