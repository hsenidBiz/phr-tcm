import type { SkillWorkspaceView } from "../../bindings";
import { cn } from "../../lib/cn";
import CommandLine from "./CommandLine";
import { commandLine, LOCAL_ONLY_SENTENCE, namesLine, sentence, stageLabel, type Step, type StageTone } from "./model";

type StageStep = Exclude<Step, "setup">;
const ROWS: { step: StageStep; label: string }[] = [
  { step: "analysis", label: "Test analysis" },
  { step: "design", label: "Test design" },
  { step: "upload", label: "Test cases" },
];

const TONE: Record<StageTone, string> = {
  success: "text-success",
  warning: "text-warning",
  accent: "text-accent",
  muted: "text-muted",
};

function Pill({ text, tone }: { text: string; tone: string }) {
  return (
    <span className={cn("inline-block rounded-full bg-surface-2 px-2 py-0.5 text-xs font-medium leading-none", tone)}>
      <span className="label-trim">{text}</span>
    </span>
  );
}

export default function StageTable({ status, pbiId, readOnly = false }: { status: SkillWorkspaceView; pbiId: number | null; readOnly?: boolean }) {
  const next = (cell: StageStep, label: string) => {
    const blocked = status.blocked.find((b) => b.step === cell);
    if (blocked) return <span className="text-sm text-muted">{sentence(blocked.reason)}</span>;
    if (cell === "upload" && pbiId === null) {
      return <span className="text-sm text-muted">Pick a PBI in the bar above to upload these.</span>;
    }
    const line = commandLine(cell, { feature: status.feature, pbiId });
    return line ? <CommandLine line={line} label={label} /> : null;
  };

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <p className="min-w-0 break-words text-sm text-muted">{namesLine(status.names)}</p>
        {status.local_only && <Pill text="Local only" tone="text-warning" />}
      </div>
      {status.requirement_only && (
        <p className="text-sm text-muted">Requirement only: this feature has no solution pages.</p>
      )}
      {status.note && <p className="text-sm text-warning">{status.note}</p>}
      <table aria-label="Stages" className="w-full text-left text-sm">
        <thead>
          <tr className="border-b border-border text-xs text-muted">
            <th scope="col" className="py-1.5 pr-3 font-medium">Stage</th>
            <th scope="col" className="py-1.5 pr-3 font-medium">State</th>
            {!readOnly && <th scope="col" className="py-1.5 font-medium">Next</th>}
          </tr>
        </thead>
        <tbody>
          {ROWS.map(({ step, label }) => {
            const stage = status[step];
            const pill = stageLabel(stage.state, step === "upload");
            const isNext = !readOnly && status.next === step;
            return (
              <tr
                key={step}
                aria-current={isNext ? "step" : undefined}
                className={cn("border-b border-border align-top", isNext && "bg-accent-soft")}
              >
                <th scope="row" className="py-2 pr-3 font-medium text-text">
                  {label}
                  {isNext && (
                    <span className="ml-2">
                      <Pill text="Up next" tone="text-accent" />
                    </span>
                  )}
                </th>
                <td className="py-2 pr-3">
                  <Pill text={pill.text} tone={TONE[pill.tone]} />
                  {stage.because && <p className="mt-1 text-xs text-muted">{sentence(stage.because)}</p>}
                </td>
                {!readOnly && <td className="py-2">{next(step, label)}</td>}
              </tr>
            );
          })}
        </tbody>
      </table>
      {!readOnly && status.next === null && (
        <p className="text-sm text-muted">{status.local_only ? `Nothing left to run here. ${LOCAL_ONLY_SENTENCE}` : "Every stage is done."}</p>
      )}
    </div>
  );
}
