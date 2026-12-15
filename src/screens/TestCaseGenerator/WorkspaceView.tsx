import { useCallback, useRef, useState } from "react";
import type { PbiHit } from "../../bindings";
import type { AnswerDraft } from "./QuestionCard";
import { Skeleton } from "../../components/ui/skeleton";
import { cn } from "../../lib/cn";
import AnalysisPanel from "./AnalysisPanel";
import AnswersPanel from "./AnswersPanel";
import DesignPanel from "./DesignPanel";
import DocumentsPanel from "./DocumentsPanel";
import type { Badge, Seek } from "./journeys/journeyModel";
import { useClearedStamp } from "./clearedCopy";
import { useOpenQuestionCount } from "./useOpenQuestionCount";
import { answerTargetKey, useWorkspaceStatus } from "./queries";
import RetryLine from "./RetryLine";
import SendToQueue from "./SendToQueue";
import StageTable from "./StageTable";
import UacBackButton from "./UacBackButton";
import { useUacBack } from "./useUacBack";

type Tab = "documents" | "analysis" | "design" | "queue";
const ALL_TABS: { id: Tab; label: string }[] = [
  { id: "documents", label: "Documents" },
  { id: "analysis", label: "Analysis" },
  { id: "design", label: "Design" },
  { id: "queue", label: "Send to queue" },
];
const READ_ONLY_TABS = ALL_TABS.filter((t) => t.id !== "queue");

/**
 * One feature's workspace: the stage table and its tabs. It reads its own status, so a
 * ClearedCopy provider above it makes every read come from that copy.
 * `hidden` keeps the state (tab, seek) while something else is on screen in its place.
 */
export default function WorkspaceView({
  org,
  project,
  feature,
  pbi,
  onPickPbi,
  hidden,
  onOpenImport,
}: {
  org: string;
  project: string;
  feature: string | null;
  pbi: PbiHit | null;
  onPickPbi?: (p: PbiHit) => void;
  hidden: boolean;
  onOpenImport: () => void;
}) {
  const status = useWorkspaceStatus(org, feature);
  // Inside a cleared copy nothing here changes anything: no setup line, no questions, no queue.
  const stamp = useClearedStamp();
  const readOnly = stamp !== null;
  const [tab, setTab] = useState<Tab>("documents");
  const waiting = useOpenQuestionCount(org, feature, !readOnly && !hidden);
  const answersRef = useRef<HTMLDivElement>(null);
  // A journeys badge sends the person to the document line or the question it names; n counts presses.
  // The seek belongs to the org and feature it was made in.
  const [made, setMade] = useState<{ seek: Seek | null; org: string; feature: string | null } | null>(null);
  const presses = useRef(0);
  // A switch of org or feature ends the seek for good: adjust state while rendering, so nothing replays on the way back.
  // The answers being typed live here too: a UAC link switches tabs, which unmounts the answers panel.
  const [drafts, setDrafts] = useState<Record<number, AnswerDraft>>({});
  // The mind map's folded nodes: kept across tab switches, new for another feature.
  const [mapFolded, setMapFolded] = useState<ReadonlySet<string>>(new Set());
  const scope = `${org}|${feature ?? ""}|${stamp ?? ""}`;
  const [scopeSeen, setScopeSeen] = useState(scope);
  if (scopeSeen !== scope) {
    setScopeSeen(scope);
    setMade(null);
    setDrafts({});
    setMapFolded(new Set());
  }
  const seek = made && made.org === org && made.feature === feature ? made.seek : null;
  const setSeek = (sk: Seek | null) => setMade({ seek: sk, org, feature });
  // After a UAC jump, Documents offers Back; the Analysis tab stays mounted (hidden) so it comes back as it was.
  const back = useUacBack({ scope, hidden, shown: tab === "documents" && !hidden && !!feature && !status.isLoading && !status.error && !!status.data, showAnalysis: () => { setTab("analysis"); setSeek(null); } });
  const onBadge = useCallback(
    (b: Badge) => {
      const n = ++presses.current;
      if (b.kind === "uac") {
        back.jump();
        setTab("documents");
        setMade({ seek: { kind: "uac", label: b.label, n }, org, feature });
      } else {
        setTab("analysis");
        setMade({ seek: b.num !== null ? { kind: "question", q: b.num, n } : null, org, feature });
      }
    },
    [org, feature, back.jump],
  );

  // Something else is on screen: drop a pending seek so it cannot replay when this comes back.
  if (hidden && made !== null) setMade(null);
  if (hidden || !feature) return null;
  if (status.isLoading) return <Skeleton className="h-24 w-full" />;
  if (status.error) return <RetryLine error={status.error} refetch={status.refetch} />;
  const view = status.data;
  if (!view) return null;
  return (
    <>
      <StageTable status={view} pbiId={pbi?.id ?? null} readOnly={readOnly} />
      <div role="tablist" aria-label="Workspace" className="flex gap-1 border-b border-border">
        {(readOnly ? READ_ONLY_TABS : ALL_TABS).map(({ id, label }) => (
          <button
            key={id}
            role="tab"
            aria-selected={tab === id}
            aria-label={id === "analysis" && waiting > 0 ? `${label}, ${waiting} ${waiting === 1 ? "question" : "questions"} waiting` : undefined}
            className={cn(
              "-mb-px inline-flex items-center border-b-2 px-3 py-1.5 text-sm font-medium transition-colors",
              tab === id ? "border-accent text-text" : "border-transparent text-muted hover:text-accent",
            )}
            onClick={() => {
              setTab(id);
              setSeek(null);
              back.clear();
            }}
          >
            <span className="label-trim">{label}</span>
            {id === "analysis" && waiting > 0 && (
              <span aria-hidden className="ml-1.5 rounded-full bg-surface-2 px-1.5 text-xs text-muted">
                {waiting}
              </span>
            )}
          </button>
        ))}
      </div>
      {tab === "documents" && (
        <>
          {back.origin && <UacBackButton label={back.origin.label} onBack={back.goBack} />}
          <DocumentsPanel key={feature} org={org} feature={feature} inputs={view.inputs} seek={seek?.kind === "uac" ? seek : null} />
        </>
      )}
      {(tab === "analysis" || back.origin !== null) && (
        <div key={back.kept} hidden={tab !== "analysis"} className="space-y-5" onClickCapture={back.capture} onKeyDownCapture={back.capture}>
          {!readOnly && waiting > 0 && (
            <button
              type="button"
              className="text-left text-sm text-accent underline-offset-2 hover:underline"
              onClick={() => answersRef.current?.scrollIntoView({ block: "start" })}
            >
              {waiting === 1 ? "1 question is waiting on an answer" : `${waiting} questions are waiting on an answer`}
            </button>
          )}
          <AnalysisPanel key={feature} org={org} feature={feature} files={view.files} onBadge={onBadge} />
          {!readOnly && (
            <div ref={answersRef}>
              <AnswersPanel
                key={`${org}|${answerTargetKey({ kind: "workspace", feature })}`}
                org={org}
                target={{ kind: "workspace", feature }}
                focus={seek?.kind === "question" ? seek : null}
                drafts={drafts}
                setDrafts={setDrafts}
                onUac={(label) => onBadge({ kind: "uac", label, text: label })}
              />
            </div>
          )}
        </div>
      )}
      {tab === "design" && <DesignPanel key={feature} org={org} feature={feature} files={view.files} pbiId={pbi?.id ?? null} moduleSaved={!!view.names.module?.trim()} folds={{ folded: mapFolded, setFolded: setMapFolded }} />}
      {tab === "queue" && !readOnly && (
        <SendToQueue key={feature} org={org} project={project} status={view} pbi={pbi} onPickPbi={onPickPbi} onOpenImport={onOpenImport} />
      )}
    </>
  );
}
