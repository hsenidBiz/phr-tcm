// A UAC chip on a branch or a case line.
import type { CSSProperties } from "react";
import { cn } from "../../../lib/cn";

export default function MindMapChip({ text, className, style }: { text: string; className?: string; style?: CSSProperties }) {
  return (
    <span
      data-uac-chip=""
      style={style}
      className={cn(
        "absolute whitespace-nowrap rounded-full bg-accent px-1.5 text-[10px] font-bold leading-4 text-on-accent",
        className,
      )}
    >
      <span className="label-trim">{text}</span>
    </span>
  );
}
