import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { PbiHit, SkillHistoryEntry } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Skeleton } from "../../components/ui/skeleton";
import { IconCancel, IconHistory, IconMoveToHistory, IconRefresh, IconSettings } from "../../lib/actionIcons";
import { setGeneratorFeature, useGeneratorFeature } from "../../lib/generatorFeature";
import AnswersPanel from "./AnswersPanel";
import AskPanels from "./AskPanels";
import PublishProgressBar from "./PublishProgressBar";
import ClearConfirm from "./ClearConfirm";
import { ClearedCopy, stampDate } from "./clearedCopy";
import FeaturePicker from "./FeaturePicker";
import HistoryView from "./HistoryView";
import { answerTargetKey, generatorKeys, useGeneratorInstalled, usePendingAsk, useWorkspaces, useWorkspaceStatus, WORKSPACE_READS } from "./queries";
import { wikiTarget, type AnswerPage } from "./questions";
import RetryLine from "./RetryLine";
import SkillFolderLine from "./SkillFolderLine";
import WorkspaceView from "./WorkspaceView";

export default function TestCaseGenerator({
  org,
  project,
  pbi,
  onPickPbi,
  onOpenImport,
  onOpenSettings,
}: {
  org: string;
  /** The bridge's project (R14). */
  project: string;
  pbi: PbiHit | null;
  /** Makes a PBI the app's current one (after a send to a PBI the bar does not hold). */
  onPickPbi?: (p: PbiHit) => void;
  onOpenImport: () => void;
  onOpenSettings: () => void;
}) {
  const installed = useGeneratorInstalled();
  const workspaces = useWorkspaces(org);
  const saved = useGeneratorFeature();
  const ask = usePendingAsk();
  const qc = useQueryClient();
  // The pick belongs to the organization it was made in (the screen is not remounted on a switch).
  const [picked, setPicked] = useState<{ org: string; page: AnswerPage } | null>(null);
  const page = picked && picked.org === org ? picked.page : null;
  const setPage = (p: AnswerPage | null) => setPicked(p ? { org, page: p } : null);

  // A cleared copy being read (a History row), and the History list: both belong to the organization they were opened in.
  const [opened, setOpened] = useState<{ org: string; entry: SkillHistoryEntry } | null>(null);
  const [historyOrg, setHistoryOrg] = useState<string | null>(null);
  const [clearing, setClearing] = useState(false);
  const copy = opened && opened.org === org && opened.entry.cleared !== null ? opened.entry : null;
  const showHistory = historyOrg === org;

  // Switching feature always leaves a picked page and a cleared copy, whichever control switched it.
  const showFeature = (f: string | null) => {
    setPage(null);
    setOpened(null);
    setGeneratorFeature(f);
  };

  const list = workspaces.data ?? [];
  const feature = saved && list.some((w) => w.feature === saved) ? saved : list.length === 1 ? list[0].feature : null;
  const liveStatus = useWorkspaceStatus(org, feature);
  const retry = (what: { error: Error; refetch: () => unknown }) => <RetryLine error={what.error} refetch={what.refetch} />;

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

  const asks = (
    <>
      <AskPanels feature={feature} ask={ask.data ?? null} onShowFeature={showFeature} />
      <PublishProgressBar feature={feature} />
    </>
  );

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

  // After a Clear: the row after the cleared one, else the one before, else the set-up search.
  const afterClear = () => {
    const at = list.findIndex((w) => w.feature === feature);
    const next = at < 0 ? null : (list[at + 1] ?? list[at - 1] ?? null);
    setClearing(false);
    // Drop the cleared row now, so nothing reads the folder that just moved while the list is read again.
    qc.setQueryData(generatorKeys.workspaces(org), list.filter((w) => w.feature !== feature));
    void qc.invalidateQueries({ queryKey: generatorKeys.workspaces(org) });
    void qc.invalidateQueries({ queryKey: ["skill-history"] });
    showFeature(next?.feature ?? null);
  };

  const refresh = () => {
    void qc.invalidateQueries({ queryKey: generatorKeys.workspaces(org) });
    if (feature) {
      void qc.invalidateQueries({
        predicate: (q) => WORKSPACE_READS.has(q.queryKey[0] as string) && q.queryKey[1] === org && q.queryKey[2] === feature,
      });
    }
  };

  if (copy && copy.cleared !== null) {
    return (
      <div className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="min-w-0">
            <h2 className="break-words text-base font-semibold text-text">{copy.title}</h2>
            <p className="text-sm text-muted">{`Cleared on ${stampDate(copy.cleared).toLocaleString()}. Read-only.`}</p>
          </div>
          <Button variant="outline" size="sm" onClick={() => setOpened(null)}>
            <IconCancel aria-hidden />
            Close
          </Button>
        </div>
        {asks}
        <ClearedCopy.Provider value={copy.cleared}>
          <WorkspaceView org={org} project={project} feature={copy.feature} pbi={pbi} onPickPbi={onPickPbi} hidden={false} onOpenImport={onOpenImport} />
        </ClearedCopy.Provider>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      {clearing && liveStatus.data && (
        <ClearConfirm org={org} entry={liveStatus.data} onCleared={afterClear} onCancel={() => setClearing(false)} />
      )}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <FeaturePicker key={`${org}|${project}`} org={org} project={project} workspaces={list} feature={feature} onFeature={showFeature} onAnswer={setPage} />
        <div className="flex flex-wrap items-center gap-2">
          {feature && (
            <Button variant="outline" size="sm" onClick={refresh}>
              <IconRefresh aria-hidden />
              Refresh
            </Button>
          )}
          {feature && !showHistory && !page && liveStatus.data && (
            <Button variant="outline" size="sm" onClick={() => setClearing(true)}>
              <IconMoveToHistory aria-hidden />
              Clear
            </Button>
          )}
          <Button variant="outline" size="sm" aria-pressed={showHistory} onClick={() => setHistoryOrg(showHistory ? null : org)}>
            <IconHistory aria-hidden />
            History
          </Button>
          <p className="text-sm text-muted">
            {pbi ? `PBI #${pbi.id} ${pbi.title}` : "No PBI picked. Pick one in the bar above to send cases to its queue."}
          </p>
        </div>
      </div>
      <SkillFolderLine onOpenSettings={onOpenSettings} />
      {asks}
      {showHistory && (
        <HistoryView
          org={org}
          onClose={() => setHistoryOrg(null)}
          onOpenLive={(e) => {
            setHistoryOrg(null);
            showFeature(e.feature);
          }}
          onOpenCleared={(e) => {
            setHistoryOrg(null);
            setPage(null);
            setOpened({ org, entry: e });
          }}
        />
      )}
      {workspaces.isLoading && <Skeleton className="h-24 w-full" />}
      {workspaces.error && retry(workspaces)}
      {workspaces.isSuccess && list.length === 0 && (
        <p className="text-sm text-muted">
          No workspace yet. Find the feature's wiki page above and paste the setup line into the assistant.
        </p>
      )}
      {page && questions(page, () => setPage(null))}
      <WorkspaceView org={org} project={project} feature={feature} pbi={pbi} onPickPbi={onPickPbi} hidden={page !== null || showHistory} onOpenImport={onOpenImport} />
    </div>
  );
}
