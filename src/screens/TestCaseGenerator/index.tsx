import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import type { PbiHit } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Skeleton } from "../../components/ui/skeleton";
import { IconCancel, IconRefresh, IconSettings } from "../../lib/actionIcons";
import { cn } from "../../lib/cn";
import { setGeneratorFeature, useGeneratorFeature } from "../../lib/generatorFeature";
import AnalysisPanel from "./AnalysisPanel";
import AnswersPanel from "./AnswersPanel";
import AskPanels from "./AskPanels";
import DesignPanel from "./DesignPanel";
import DocumentsPanel from "./DocumentsPanel";
import FeaturePicker from "./FeaturePicker";
import type { Badge, Seek } from "./journeys/journeyModel";
import { answerTargetKey, generatorKeys, useGeneratorInstalled, usePendingAsk, useWorkspaces, useWorkspaceStatus, WORKSPACE_READS } from "./queries";
import { wikiTarget, type AnswerPage } from "./questions";
import SendToQueue from "./SendToQueue";
import SkillFolderLine from "./SkillFolderLine";
import StageTable from "./StageTable";

type Tab = "documents" | "analysis" | "design" | "queue";
const TABS: { id: Tab; label: string }[] = [
  { id: "documents", label: "Documents" },
  { id: "analysis", label: "Analysis" },
  { id: "design", label: "Design" },
  { id: "queue", label: "Send to queue" },
];

export default function TestCaseGenerator({
  org,
  project,
  pbi,
  onOpenImport,
  onOpenSettings,
}: {
  org: string;
  /** The bridge's project (R14). */
  project: string;
  pbi: PbiHit | null;
  onOpenImport: () => void;
  onOpenSettings: () => void;
}) {
  const installed = useGeneratorInstalled();
  const workspaces = useWorkspaces(org);
  const saved = useGeneratorFeature();
  const ask = usePendingAsk();
  const qc = useQueryClient();
  const [tab, setTab] = useState<Tab>("documents");
  // A journeys badge sends the person to the document line or the question it names; n counts presses.
  // The seek belongs to the org and feature it was made in.
  const [made, setMade] = useState<{ seek: Seek | null; org: string; feature: string | null } | null>(null);
  const presses = useRef(0);
  // The pick belongs to the organization it was made in (the screen is not remounted on a switch).
  const [picked, setPicked] = useState<{ org: string; page: AnswerPage } | null>(null);
  const page = picked && picked.org === org ? picked.page : null;
  const setPage = (p: AnswerPage | null) => setPicked(p ? { org, page: p } : null);

  // Switching feature always leaves a picked page, whichever control switched it.
  const showFeature = (f: string | null) => {
    setMade(null);
    setPage(null);
    setGeneratorFeature(f);
  };

  const list = workspaces.data ?? [];
  const feature = saved && list.some((w) => w.feature === saved) ? saved : list.length === 1 ? list[0].feature : null;
  const status = useWorkspaceStatus(org, feature);
  // A switch of org or feature ends the seek for good: adjust state while rendering, so nothing replays on the way back.
  const scope = `${org}|${feature ?? ""}`;
  const [scopeSeen, setScopeSeen] = useState(scope);
  if (scopeSeen !== scope) {
    setScopeSeen(scope);
    setMade(null);
  }
  const seek = made && made.org === org && made.feature === feature ? made.seek : null;
  const setSeek = (sk: Seek | null) => setMade({ seek: sk, org, feature });
  const onBadge = useCallback(
    (b: Badge) => {
      const n = ++presses.current;
      if (b.kind === "uac") {
        setTab("documents");
        setMade({ seek: { kind: "uac", label: b.label, n }, org, feature });
      } else {
        setTab("analysis");
        setMade({ seek: b.num !== null ? { kind: "question", q: b.num, n } : null, org, feature });
      }
    },
    [org, feature],
  );

  const retry = (what: { error: Error; refetch: () => unknown }) => (
    <div className="flex flex-wrap items-center gap-2 text-sm text-danger">
      <span>{what.error.message}</span>
      <Button variant="outline" size="sm" onClick={() => void what.refetch()}>
        <IconRefresh aria-hidden />
        Try again
      </Button>
    </div>
  );

  const questions = (p: AnswerPage, onClose: (() => void) | null) => {
    const target = wikiTarget(p);
    return (
      <section key={org} aria-label={`Questions for ${p.title}`} className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-base font-semibold text-text">{`Questions for ${p.title}`}</h2>
          {onClose && (
            <Button variant="outline" size="sm" onClick={onClose}>
              <IconCancel aria-hidden />
              Close
            </Button>
          )}
        </div>
        <AnswersPanel key={`${org}|${answerTargetKey(target)}`} org={org} target={target} />
      </section>
    );
  };

  const asks = <AskPanels feature={feature} ask={ask.data ?? null} onShowFeature={showFeature} />;

  if (installed.isLoading) {
    return (
      <div className="space-y-4">
        {asks}
        <Skeleton className="h-40 w-full" />
      </div>
    );
  }
  if (installed.error) {
    return (
      <div className="space-y-4">
        {asks}
        {retry(installed)}
      </div>
    );
  }
  if (!installed.data) {
    return (
      <div className="space-y-4">
        {asks}
        <FeaturePicker key={`${org}|${project}`} org={org} project={project} workspaces={[]} feature={null} onFeature={showFeature} canSetUp={false} onAnswer={setPage} />
        <div className="flex flex-wrap items-center gap-2">
          <p className="text-sm text-muted">The test case generation skill is not installed.</p>
          <Button variant="outline" size="sm" onClick={onOpenSettings}>
            <IconSettings aria-hidden />
            Open Settings
          </Button>
        </div>
        {page && questions(page, null)}
      </div>
    );
  }

  const refresh = () => {
    void qc.invalidateQueries({ queryKey: generatorKeys.workspaces(org) });
    if (feature) {
      void qc.invalidateQueries({
        predicate: (q) => WORKSPACE_READS.has(q.queryKey[0] as string) && q.queryKey[1] === org && q.queryKey[2] === feature,
      });
    }
  };

  const view = status.data;
  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <FeaturePicker key={`${org}|${project}`} org={org} project={project} workspaces={list} feature={feature} onFeature={showFeature} onAnswer={setPage} />
        <div className="flex flex-wrap items-center gap-2">
          {feature && (
            <Button variant="outline" size="sm" onClick={refresh}>
              <IconRefresh aria-hidden />
              Refresh
            </Button>
          )}
          <p className="text-sm text-muted">
            {pbi ? `PBI #${pbi.id} ${pbi.title}` : "No PBI picked. Pick one in the bar above to send cases to its queue."}
          </p>
        </div>
      </div>
      <SkillFolderLine onOpenSettings={onOpenSettings} />
      {asks}
      {workspaces.isLoading && <Skeleton className="h-24 w-full" />}
      {workspaces.error && retry(workspaces)}
      {workspaces.isSuccess && list.length === 0 && (
        <p className="text-sm text-muted">
          No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant.
        </p>
      )}
      {!page && feature && status.isLoading && <Skeleton className="h-24 w-full" />}
      {!page && feature && status.error && retry(status)}
      {page && questions(page, () => setPage(null))}
      {!page && feature && view && (
        <>
          <StageTable status={view} pbiId={pbi?.id ?? null} />
          <div role="tablist" aria-label="Workspace" className="flex gap-1 border-b border-border">
            {TABS.map(({ id, label }) => (
              <button
                key={id}
                role="tab"
                aria-selected={tab === id}
                className={cn(
                  "-mb-px border-b-2 px-3 py-1.5 text-sm font-medium transition-colors",
                  tab === id ? "border-accent text-text" : "border-transparent text-muted hover:text-accent",
                )}
                onClick={() => {
                  setTab(id);
                  setSeek(null);
                }}
              >
                <span className="label-trim">{label}</span>
              </button>
            ))}
          </div>
          {tab === "documents" && <DocumentsPanel key={feature} org={org} feature={feature} inputs={view.inputs} seek={seek?.kind === "uac" ? seek : null} />}
          {tab === "analysis" && (
            <div className="space-y-5">
              <AnswersPanel
                key={`${org}|${answerTargetKey({ kind: "workspace", feature })}`}
                org={org}
                target={{ kind: "workspace", feature }}
                focus={seek?.kind === "question" ? seek : null}
              />
              <AnalysisPanel key={feature} org={org} feature={feature} files={view.files} onBadge={onBadge} />
            </div>
          )}
          {tab === "design" && <DesignPanel key={feature} org={org} feature={feature} files={view.files} pbiId={pbi?.id ?? null} moduleSaved={!!view.names.module?.trim()} />}
          {tab === "queue" && (
            <SendToQueue key={feature} org={org} project={project} status={view} pbi={pbi} onOpenImport={onOpenImport} />
          )}
        </>
      )}
    </div>
  );
}
