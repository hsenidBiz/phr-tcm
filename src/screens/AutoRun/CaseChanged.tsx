// "Case changed": a scripted case whose test case was edited after the script
// was written. Rust compares and answers what differs; this asks it, and
// shows the badge, the list of changes and the run badge.
//
// A missing or failed answer shows nothing: no claim without a read. The case
// text is untrusted and only ever drawn as text.

import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect, useId, useMemo, useState, type ReactNode } from "react";
import { commands, type CaseChange, type CaseChanges, type CaseNow_Deserialize, type Step, type StepChange, type WrittenStep } from "../../bindings";
import SharedStepLabel from "../../components/SharedStepLabel";
import { Button } from "../../components/ui/button";
import { IconStillFits } from "../../lib/actionIcons";
import { useSetUpEnvironment } from "../../hooks/useSetUpEnvironment";
import { activeEnvIdSnapshot } from "../../lib/activeEnv";
import { unwrapStr } from "../../lib/ipc";
import { toast } from "../../lib/toast";

const HEADING = "The test case changed after this script was written";
const CHANGES_KEY = "autorun-case-changes";

/** A loaded case as the commands take it. The prerequisites are null when the
 * project has no field for them: never compared, never stored. */
export function caseNow(
  c: { id: number; steps: Step[]; preconditions?: string | null },
  preconditionsRef: string | null,
): CaseNow_Deserialize {
  return { id: c.id, steps: c.steps, preconditions: preconditionsRef ? (c.preconditions ?? "") : null };
}

/** What differs, by case id, for the listed cases that have a script. Empty
 * until the answer is in: the first one can take a while on older scripts,
 * and the list never waits for it. `compared` says whether the answer is in
 * for this case as it is loaded now: only then may a save send it as what the
 * script was written for, or a change the person never saw would be lost.
 * `unread` are the cases the answer could not compare, `failed` that there is
 * no answer to be had. */
export function useCaseChanges({
  org,
  project,
  scope,
  cases,
  casesUpdatedAt,
  preconditionsRef,
  ready,
}: {
  org: string;
  project: string;
  scope: string | null;
  /** The listed cases that have a script. */
  cases: { id: number; steps: Step[]; preconditions?: string | null }[];
  casesUpdatedAt: number;
  preconditionsRef: string | null;
  /** Preferences loaded, every script read, and the cases not being read
   * again (nor their last reading failed). */
  ready: boolean;
}): {
  changes: ReadonlyMap<number, CaseChange>;
  compared: (caseId: number) => boolean;
  unread: readonly number[];
  /** The answer is one pass of several. */
  more: boolean;
  failed: boolean;
} {
  // The environment is not in the key: a switch resets every "autorun-" query
  // (lib/environments), which drops the old answer and the cases it came from.
  const changes = useQuery({
    queryKey: [CHANGES_KEY, org, project, scope, casesUpdatedAt, preconditionsRef, cases.map((c) => c.id)],
    queryFn: () =>
      unwrapStr(
        commands.autoRunCaseChanges(
          org,
          project,
          cases.map((c) => caseNow(c, preconditionsRef)),
          preconditionsRef,
          activeEnvIdSnapshot(),
        ),
      ),
    enabled: ready && cases.length > 0,
    retry: false,
    // A reread keeps the badges up, but only those of this project and
    // scope (a reset query holds no data).
    placeholderData: (_, previous) =>
      previous && [org, project, scope].every((part, i) => previous.queryKey[i + 1] === part)
        ? previous.state.data
        : undefined,
  });
  // Older scripts are read a few seconds at a time: ask again while there are
  // more. Each answer is asked about once, and a failed ask ends it.
  const settled = changes.isSuccess && !changes.isFetching && !changes.isPlaceholderData;
  const more = ready && settled && changes.data?.more === true;
  const { refetch, dataUpdatedAt } = changes;
  useEffect(() => {
    if (more) void refetch();
  }, [more, dataUpdatedAt, refetch]);
  // Only for cases that still have a script: a kept answer can name one whose
  // script has just been cleared.
  const scripted = cases.map((c) => c.id).join();
  const found = useMemo(() => {
    const ids = new Set(scripted.split(",").map(Number));
    return new Map((changes.data?.changes ?? []).filter((c) => ids.has(c.case_id)).map((c) => [c.case_id, c]));
  }, [changes.data, scripted]);
  const answered = ready && settled ? changes.data : undefined;
  return {
    changes: found,
    compared: (id) => !!answered && !answered.unread.includes(id),
    unread: answered?.unread ?? [],
    more: answered?.more === true,
    failed: changes.isError,
  };
}

/** Takes one case's mark down at once, then asks again. */
export async function forgetCaseChange(qc: QueryClient, caseId: number): Promise<void> {
  await qc.cancelQueries({ queryKey: [CHANGES_KEY] });
  qc.setQueriesData<CaseChanges>({ queryKey: [CHANGES_KEY] }, (old) =>
    old && { ...old, changes: old.changes.filter((c) => c.case_id !== caseId) },
  );
  void qc.invalidateQueries({ queryKey: [CHANGES_KEY] });
}

/** The badge, on a case row and, with `ran`, on a case of a run. */
export function CaseChangedBadge({ ran = false }: { ran?: boolean }) {
  const describedBy = useId();
  const detail = ran ? "The test case had changed after the script was written when this ran" : HEADING;
  return (
    <>
      <span
        title={detail}
        aria-describedby={describedBy}
        className="shrink-0 rounded-md border border-warning/50 px-2 py-0.5 text-xs font-medium text-warning"
      >
        <span className="label-trim">Case changed</span>
      </span>
      <span id={describedBy} className="sr-only">
        {detail}
      </span>
    </>
  );
}

type Row = { label: string; value: ReactNode };

function words(text: string): string {
  return text || "(nothing)";
}

/** One side of a step, when the change is not one half of it. */
function whole(label: string, step: WrittenStep, org: string): Row[] {
  if (step.shared != null) return [{ label, value: <SharedStepLabel id={step.shared} org={org} /> }];
  return [
    { label: `${label} action`, value: words(step.action) },
    ...(step.expected ? [{ label: `${label} expected`, value: step.expected }] : []),
  ];
}

type Entry = { title: string; rows: Row[] };

/** The lines of one changed step. With the old words, only the half that
 * differs; without them, the step as it reads now. */
function entries(s: StepChange, org: string): Entry[] {
  const { was, now } = s;
  switch (s.kind) {
    case "Moved":
      return [{ title: `Step ${s.step} moved from ${s.was_step}`, rows: [] }];
    case "Added":
      return [{ title: `Step ${s.step} added`, rows: now ? whole("now", now, org) : [] }];
    case "Removed":
      return [{ title: `Step ${s.step} removed`, rows: was ? whole("was", was, org) : [] }];
    case "Changed": {
      if (was && now && was.shared == null && now.shared == null) {
        const halves = (["action", "expected"] as const).filter((half) => was[half] !== now[half]);
        if (halves.length > 0)
          return halves.map((half) => ({
            title: `Step ${s.step} ${half}`,
            rows: [
              { label: "was", value: words(was[half]) },
              { label: "now", value: words(now[half]) },
            ],
          }));
      }
      return [
        {
          title: `Step ${s.step} changed`,
          rows: [...(was ? whole("was", was, org) : []), ...(now ? whole("now", now, org) : [])],
        },
      ];
    }
  }
}

function Rows({ rows }: { rows: Row[] }) {
  if (rows.length === 0) return null;
  return (
    <dl className="ml-3 grid grid-cols-[max-content_minmax(0,1fr)] gap-x-3 gap-y-0.5">
      {rows.map((r) => (
        <div key={r.label} className="contents">
          <dt className="text-muted">{r.label}</dt>
          <dd className="break-words text-text">{r.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** What differs, listed. Drawn only where a person has opened the case, so
 * the old words are read then: the list shows at once and they are put in
 * when they arrive. `accept` adds Script still fits. */
export function CaseChangeList({
  org,
  project,
  testCase,
  preconditionsRef,
  change,
  accept = false,
}: {
  org: string;
  project: string;
  testCase: CaseNow_Deserialize;
  preconditionsRef: string | null;
  change: CaseChange;
  accept?: boolean;
}) {
  const queryClient = useQueryClient();
  // The environment the list was drawn for: Rust refuses another one.
  const setUpIn = useSetUpEnvironment();
  const [busy, setBusy] = useState(false);
  const old = useQuery({
    queryKey: ["autorun-case-old-words", org, project, testCase.id, preconditionsRef, change],
    queryFn: () => unwrapStr(commands.autoRunCaseOldWords(org, project, testCase, preconditionsRef, setUpIn())),
    retry: false,
  });
  const shown = old.data ?? change;

  const stillFits = async () => {
    setBusy(true);
    try {
      await unwrapStr(commands.autoRunCaseStillFits(org, project, testCase, setUpIn()));
      await forgetCaseChange(queryClient, testCase.id);
    } catch (e) {
      toast.error(`Could not keep the script as it is: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const list = [
    ...shown.steps.flatMap((s) => entries(s, org)),
    ...(shown.preconditions
      ? [
          {
            title: "Prerequisites changed",
            rows: [
              ...(shown.preconditions.was != null ? [{ label: "was", value: words(shown.preconditions.was) }] : []),
              { label: "now", value: words(shown.preconditions.now) },
            ],
          },
        ]
      : []),
  ];

  return (
    <div role="group" aria-label={`Changes to the test case of #${testCase.id}`} className="space-y-1.5 text-xs">
      <p className="font-medium text-warning">{HEADING}</p>
      <ul className="space-y-2">
        {list.map((e) => (
          <li key={e.title} className="min-w-0">
            <p className="text-text">{e.title}</p>
            <Rows rows={e.rows} />
          </li>
        ))}
      </ul>
      {accept && (
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          aria-label={`Script still fits for #${testCase.id}`}
          onClick={() => void stillFits()}
        >
          <IconStillFits aria-hidden />
          Script still fits
        </Button>
      )}
    </div>
  );
}
