// One test case of the Coverage view: its number (which opens it in Azure
// DevOps), title, what the record says, where it is in the environment, and
// its tests, each with its own answer.

import { openUrl } from "@tauri-apps/plugin-opener";
import { memo } from "react";
import { toast } from "../../lib/toast";
import type { CoverageCase } from "../../bindings";
import { IconOpenInBrowser } from "../../lib/actionIcons";
import { blockedReason, caseMarks, caseWhy, STATUS_LABEL, testMark } from "../../lib/pwCoverage";
import { StatusBadge } from "./parts";

export type Where = { org: string; project: string };

function CoverageCaseRow({ c, org, project, unrecorded }: { c: CoverageCase; unrecorded: boolean } & Where) {
  const open = () =>
    void openUrl(`https://dev.azure.com/${encodeURIComponent(org)}/${encodeURIComponent(project)}/_workitems/edit/${c.id}`).catch(() =>
      toast.error("Could not open the browser."),
    );
  const why = blockedReason(c);
  return (
    <li className="space-y-1 px-3 py-2" data-case={c.id}>
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <button
          type="button"
          className="inline-flex items-center gap-1 rounded font-mono text-xs text-accent underline focus-visible:outline-2 focus-visible:outline-accent"
          aria-label={`Open test case ${c.id} in Azure DevOps`}
          onClick={open}
        >
          {`#${c.id}`}
          <IconOpenInBrowser aria-hidden className="size-3" />
        </button>
        <span className="min-w-0 flex-1 basis-48 break-words text-sm text-text">{c.title}</span>
        {/* A case the record does not have has no recorded status. */}
        {!unrecorded && <StatusBadge tone={c.status === "Automated" ? "success" : c.status === "ChangedSince" ? "warning" : "muted"}>{STATUS_LABEL[c.status]}</StatusBadge>}
        {caseMarks(c).map((m) => (
          <StatusBadge key={m.label} tone={m.tone}>
            {m.label}
          </StatusBadge>
        ))}
      </div>
      {caseWhy(c).map((line) => (
        <p key={line} className="text-xs text-warning">
          {line}
        </p>
      ))}
      {why && <p className="break-words text-xs text-muted">{`Blocked: ${why}`}</p>}
      {c.tests.length > 0 && (
        <ul className="space-y-1 border-l border-border pl-3" aria-label={`Tests of case ${c.id}`}>
          {c.tests.map((t) => {
            const mark = testMark(c, t);
            return (
              <li key={JSON.stringify([t.file, t.title])} className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
                <span className="min-w-0 break-words text-text">{t.title}</span>
                <span className="min-w-0 break-all font-mono text-faint">{t.file}</span>
                {mark && <StatusBadge tone={mark.tone}>{mark.label}</StatusBadge>}
                {mark?.why && <span className="w-full text-muted">{mark.why}</span>}
              </li>
            );
          })}
        </ul>
      )}
    </li>
  );
}

export default memo(CoverageCaseRow);
