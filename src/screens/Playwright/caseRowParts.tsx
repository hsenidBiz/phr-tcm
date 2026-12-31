// What a case's row says, and what the list says above and between the rows:
// the case's own lines, the command that adds a missing repo user, the Module
// groups, and the folder hints with the take-every-suggestion button.

import type { PreviewCase } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconConfirm, IconCopy, IconWarning } from "../../lib/actionIcons";
import { copyText } from "../../lib/clipboard";
import type { CaseFolders } from "./caseFolders";
import { Hint } from "./parts";
import type { Placements } from "./usePlacements";

/** The number, title, where the repo has it, why it cannot go and what to know. */
export function CaseText({ c }: { c: PreviewCase }) {
  return (
    <>
      <span className="w-16 shrink-0 pt-0.5 font-mono text-xs text-muted">{`#${c.case_id}`}</span>
      <span className="min-w-0 flex-1">
        <span className={`block text-sm ${c.exportable ? "text-text" : "text-muted"}`}>{c.title}</span>
        {c.in_repo && c.repo_note && !c.excluded && (
          <span className="block text-xs text-muted">{`${c.repo_note}${c.from_app ? " (exported by this app)" : ""}`}</span>
        )}
        {c.excluded && c.repo_note && <span className="block text-xs text-muted">{c.repo_note}</span>}
        {!c.exportable && !c.needs_folder && c.reason && <span className="block text-xs text-muted">{c.reason}</span>}
        {/* Seen before anything is written; none of them stops a write. */}
        {c.warnings.map((w) => (
          <span key={w} className="flex items-start gap-1.5 text-xs text-warning">
            <IconWarning aria-hidden className="mt-0.5 size-3.5 shrink-0" />
            {w}
          </span>
        ))}
      </span>
    </>
  );
}

export function AddUserCommand({ c, indent }: { c: PreviewCase; indent: string }) {
  if (!c.add_user_command) return null;
  return (
    <div className={`${indent} flex items-center gap-2`}>
      <code className="min-w-0 flex-1 truncate rounded-md border border-border bg-bg px-2 py-1 font-mono text-xs text-text" title={c.add_user_command}>
        {c.add_user_command}
      </code>
      <Button
        size="sm"
        variant="ghost"
        aria-label={`Copy command for #${c.case_id}`}
        onClick={() => void copyText(c.add_user_command ?? "")}
      >
        <IconCopy aria-hidden />
        Copy
      </Button>
    </div>
  );
}

/** Grouped by each case's Module, in the order the cases come. */
export function byModule(cases: PreviewCase[], modules: [number, string][]): [string, PreviewCase[]][] {
  const moduleOf = new Map(modules);
  const groups: [string, PreviewCase[]][] = [];
  for (const c of cases) {
    const name = moduleOf.get(c.case_id)?.trim() || "No module";
    const group = groups.find(([g]) => g === name);
    if (group) group[1].push(c);
    else groups.push([name, [c]]);
  }
  return groups;
}

export function FolderHints({
  cases,
  placements,
  folders,
  busy,
}: {
  cases: PreviewCase[];
  placements: Placements;
  folders: CaseFolders;
  busy: boolean;
}) {
  const suggestions = cases.flatMap((c) => {
    const path = folders.suggestionFor(c);
    return path ? [[c.case_id, path] as const] : [];
  });
  return (
    <>
      <Hint>Each case goes to its area's folder. Own folder sends one case somewhere else.</Hint>
      {cases.some((c) => folders.groupOf(c)) && (
        <Hint>A case in an area with a group of folders goes to the one chosen for it.</Hint>
      )}
      {suggestions.length > 1 && (
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          title="Send each of these cases to the folder suggested for it"
          onClick={() => placements.setOwn((cur) => ({ ...cur, ...Object.fromEntries(suggestions) }))}
        >
          <IconConfirm aria-hidden />
          {`Use ${suggestions.length} suggested folders`}
        </Button>
      )}
    </>
  );
}
