import { useState } from "react";
import type { BlockData, PageCase } from "../../../bindings";
import CaseText from "../../../components/CaseText";
import { Button } from "../../../components/ui/button";
import { IconHideSteps, IconShowSteps } from "../../../lib/actionIcons";

function CaseRow({ c }: { c: PageCase }) {
  const [open, setOpen] = useState(false);
  const Chevron = open ? IconHideSteps : IconShowSteps;
  return (
    <li className="rounded-md border border-border bg-surface p-2">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="ghost" aria-expanded={open} aria-label={`${open ? "Hide" : "Show"} steps of ${c.title}`} onClick={() => setOpen(!open)}>
          <Chevron aria-hidden />
        </Button>
        <span className="min-w-0 break-words text-sm font-medium">{c.title}</span>
        {c.priority !== null && (
          <span className="inline-block rounded-full bg-surface-2 px-2 py-0.5 text-xs font-medium leading-none text-muted">
            <span className="label-trim">{`P${c.priority}`}</span>
          </span>
        )}
        {c.tags.map((t, ti) => (
          <span key={ti} className="text-xs text-muted">{t}</span>
        ))}
      </div>
      {open && (
        <div className="space-y-2 pl-9 pt-2 text-sm">
          {c.preconditions && <CaseText kind="prereq" text={c.preconditions} />}
          <ol className="list-decimal space-y-1 pl-5">
            {c.steps.map((s, i) => (
              <li key={i}>
                <CaseText kind="step" text={s.action} />
                {s.expected && <CaseText kind="step" text={s.expected} className="text-muted" />}
              </li>
            ))}
          </ol>
        </div>
      )}
    </li>
  );
}

export default function CaseList({ data, label }: { data: Extract<BlockData, { block: "case_list" }>; label: string }) {
  return (
    <ul aria-label={label} className="space-y-1.5">
      {data.cases.map((c, i) => (
        <CaseRow key={i} c={c} />
      ))}
    </ul>
  );
}
