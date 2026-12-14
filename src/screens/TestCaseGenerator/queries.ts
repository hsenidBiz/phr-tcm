import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { commands, type AnswerTarget, type SkillHistoryEntry, type SkillJourneys, type SkillMindmapView, type PendingAsk, type QuestionsRead, type SkillDesignCaseView, type SkillWorkspaceSummary, type SkillWorkspaceView } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { useClearedStamp } from "./clearedCopy";
import { SKILL_NAME } from "./model";

/** In-memory React Query only (R6): the workspace is files on disk, read fresh each time. Keys carry the organization (R19). */
export const generatorKeys = {
  workspaces: (org: string) => ["skill-workspaces", org] as const,
  status: (org: string, feature: string, cleared: string | null) => ["skill-status", org, feature, cleared] as const,
  file: (org: string, feature: string, path: string, cleared: string | null) => ["skill-file", org, feature, path, cleared] as const,
  designCases: (org: string, feature: string, pbi: number | null, cleared: string | null) => ["skill-design-cases", org, feature, pbi, cleared] as const,
  journeys: (org: string, feature: string, cleared: string | null) => ["skill-journeys", org, feature, cleared] as const,
  mindmap: (org: string, feature: string, cleared: string | null) => ["skill-mindmap", org, feature, cleared] as const,
  uploadTarget: (org: string, feature: string) => ["skill-upload-target", org, feature] as const,
  picture: (org: string, feature: string, path: string, cleared: string | null) => ["skill-picture", org, feature, path, cleared] as const,
  questions: (org: string, key: string) => ["skill-questions", org, key] as const,
  history: (org: string) => ["skill-history", org] as const,
  ask: () => ["skill-ask"] as const,
  installed: () => ["skills-installed"] as const,
};

/** The first key part of every read of one workspace's files: what a change to the workspace makes stale. */
export const WORKSPACE_READS: ReadonlySet<string> = new Set(["skill-status", "skill-file", "skill-design-cases", "skill-picture", "skill-journeys", "skill-mindmap", "skill-upload-target"]);

export function useWorkspaces(org: string): UseQueryResult<SkillWorkspaceSummary[], Error> {
  return useQuery({
    queryKey: generatorKeys.workspaces(org),
    queryFn: () => unwrapStr(commands.skillWorkspaces(org)),
    enabled: !!org,
    staleTime: 0,
  });
}

/** Every feature the organization has had: live ones and cleared copies, newest first. Files only, no network. */
export function useHistory(org: string): UseQueryResult<SkillHistoryEntry[], Error> {
  return useQuery({
    queryKey: generatorKeys.history(org),
    queryFn: () => unwrapStr(commands.skillHistory(org)),
    enabled: !!org,
    staleTime: 0,
  });
}

export function useWorkspaceStatus(org: string, feature: string | null): UseQueryResult<SkillWorkspaceView, Error> {
  const cleared = useClearedStamp();
  return useQuery({
    queryKey: generatorKeys.status(org, feature ?? "", cleared),
    queryFn: () => unwrapStr(commands.skillWorkspaceStatus(org, feature as string, cleared)),
    enabled: !!org && !!feature,
    staleTime: 0,
  });
}

/** The one fetcher for a workspace file, for every place that reads one. */
export function workspaceFileQuery(org: string, feature: string, path: string, cleared: string | null) {
  return {
    queryKey: generatorKeys.file(org, feature, path, cleared),
    queryFn: () => unwrapStr(commands.skillWorkspaceFile(org, feature, path, cleared)),
    staleTime: 0,
  };
}

export function useWorkspaceFile(org: string, feature: string | null, path: string | null): UseQueryResult<string, Error> {
  const cleared = useClearedStamp();
  return useQuery({
    ...workspaceFileQuery(org, feature ?? "", path ?? "", cleared),
    enabled: !!org && !!feature && !!path,
  });
}

/** The journeys diagram's geometry, laid out in Rust from the workspace's journeys.json. */
export function useJourneys(org: string, feature: string | null, enabled: boolean): UseQueryResult<SkillJourneys, Error> {
  const cleared = useClearedStamp();
  return useQuery({
    queryKey: generatorKeys.journeys(org, feature ?? "", cleared),
    queryFn: () => unwrapStr(commands.skillJourneysLayout(org, feature as string, cleared)),
    enabled: enabled && !!org && !!feature,
    staleTime: 0,
  });
}

/** The mind map drawn without its key, and the key's items, from Rust. */
export function useMindmapView(org: string, feature: string): UseQueryResult<SkillMindmapView, Error> {
  const cleared = useClearedStamp();
  return useQuery({
    queryKey: generatorKeys.mindmap(org, feature, cleared),
    queryFn: () => unwrapStr(commands.skillMindmapView(org, feature, cleared)),
    enabled: !!org && !!feature,
    staleTime: 0,
  });
}

export function usePendingAsk(): UseQueryResult<PendingAsk | null, Error> {
  return useQuery({
    queryKey: generatorKeys.ask(),
    queryFn: () => commands.skillAskPending(),
    staleTime: 0,
  });
}

export function useGeneratorInstalled(): UseQueryResult<boolean, Error> {
  return useQuery({
    queryKey: generatorKeys.installed(),
    queryFn: async () => {
      const rows = await unwrapStr(commands.skillsListInstalled());
      return rows.some((r) => r.name === SKILL_NAME && r.installed);
    },
    staleTime: 0,
  });
}

/** The design's cases with the full titles and tags the upload sends, computed in Rust (never rebuilt here). */
export function useDesignCases(
  org: string,
  feature: string | null,
  pbi: number | null,
  enabled: boolean,
): UseQueryResult<SkillDesignCaseView[], Error> {
  const cleared = useClearedStamp();
  return useQuery({
    queryKey: generatorKeys.designCases(org, feature ?? "", pbi, cleared),
    queryFn: async () => {
      const rows = await unwrapStr(commands.skillDesignCases(org, feature as string, pbi, cleared));
      return Array.isArray(rows) ? rows : [];
    },
    enabled: enabled && !!org && !!feature,
    staleTime: 0,
  });
}

/** One key per place the questions live: a workspace's feature, or a wiki page. */
export function answerTargetKey(t: AnswerTarget): string {
  return t.kind === "workspace" ? `workspace:${t.feature}` : `wiki:${t.project}|${t.wiki}|${t.path}`;
}

/**
 * The questions page, read from the wiki. The Analysis tab's count reads it
 * when the workspace opens and the panel reads it again when it mounts, so
 * opening Analysis is two reads of the same cached page. Not in
 * WORKSPACE_READS, and no refetch on window focus, so what the person typed
 * is never re-based under them.
 */
export function useQuestions(
  org: string,
  target: AnswerTarget,
  opts: { refetchOnMount?: boolean; enabled?: boolean } = {},
): UseQueryResult<QuestionsRead, Error> {
  const stamp = useClearedStamp();
  return useQuery({
    // A cleared copy gets its own (disabled) entry, so it never reads the live feature's cached page.
    queryKey: stamp === null ? generatorKeys.questions(org, answerTargetKey(target)) : [...generatorKeys.questions(org, answerTargetKey(target)), "cleared", stamp],
    queryFn: () => unwrapStr(commands.skillQuestionsRead(org, target)),
    // A cleared copy is history: no wiki read, and no live questions shown against it.
    enabled: !!org && stamp === null && opts.enabled !== false,
    staleTime: 0,
    refetchOnWindowFocus: false,
    ...(opts.refetchOnMount === undefined ? {} : { refetchOnMount: opts.refetchOnMount }),
  });
}
