import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { commands, type AnswerTarget, type SkillJourneys, type PendingAsk, type QuestionsRead, type SkillDesignCaseView, type SkillWorkspaceSummary, type SkillWorkspaceView } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { SKILL_NAME } from "./model";

/** In-memory React Query only (R6): the workspace is files on disk, read fresh each time. Keys carry the organization (R19). */
export const generatorKeys = {
  workspaces: (org: string) => ["skill-workspaces", org] as const,
  status: (org: string, feature: string) => ["skill-status", org, feature] as const,
  file: (org: string, feature: string, path: string) => ["skill-file", org, feature, path] as const,
  designCases: (org: string, feature: string, pbi: number | null) => ["skill-design-cases", org, feature, pbi] as const,
  journeys: (org: string, feature: string) => ["skill-journeys", org, feature] as const,
  picture: (org: string, feature: string, path: string) => ["skill-picture", org, feature, path] as const,
  questions: (org: string, key: string) => ["skill-questions", org, key] as const,
  ask: () => ["skill-ask"] as const,
  installed: () => ["skills-installed"] as const,
};

/** The first key part of every read of one workspace's files: what a change to the workspace makes stale. */
export const WORKSPACE_READS: ReadonlySet<string> = new Set(["skill-status", "skill-file", "skill-design-cases", "skill-picture", "skill-journeys"]);

export function useWorkspaces(org: string): UseQueryResult<SkillWorkspaceSummary[], Error> {
  return useQuery({
    queryKey: generatorKeys.workspaces(org),
    queryFn: () => unwrapStr(commands.skillWorkspaces(org)),
    enabled: !!org,
    staleTime: 0,
  });
}

export function useWorkspaceStatus(org: string, feature: string | null): UseQueryResult<SkillWorkspaceView, Error> {
  return useQuery({
    queryKey: generatorKeys.status(org, feature ?? ""),
    queryFn: () => unwrapStr(commands.skillWorkspaceStatus(org, feature as string, null)),
    enabled: !!org && !!feature,
    staleTime: 0,
  });
}

/** The one fetcher for a workspace file, for every place that reads one. */
export function workspaceFileQuery(org: string, feature: string, path: string) {
  return {
    queryKey: generatorKeys.file(org, feature, path),
    queryFn: () => unwrapStr(commands.skillWorkspaceFile(org, feature, path, null)),
    staleTime: 0,
  };
}

export function useWorkspaceFile(org: string, feature: string | null, path: string | null): UseQueryResult<string, Error> {
  return useQuery({
    ...workspaceFileQuery(org, feature ?? "", path ?? ""),
    enabled: !!org && !!feature && !!path,
  });
}

/** The journeys diagram's geometry, laid out in Rust from the workspace's journeys.json. */
export function useJourneys(org: string, feature: string | null, enabled: boolean): UseQueryResult<SkillJourneys, Error> {
  return useQuery({
    queryKey: generatorKeys.journeys(org, feature ?? ""),
    queryFn: () => unwrapStr(commands.skillJourneysLayout(org, feature as string, null)),
    enabled: enabled && !!org && !!feature,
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
  return useQuery({
    queryKey: generatorKeys.designCases(org, feature ?? "", pbi),
    queryFn: async () => {
      const rows = await unwrapStr(commands.skillDesignCases(org, feature as string, pbi, null));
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
 * The questions page, read from the wiki when the panel opens. One read per
 * opening: not in WORKSPACE_READS, and no refetch on window focus, so what
 * the person typed is never re-based under them.
 */
export function useQuestions(
  org: string,
  target: AnswerTarget,
  opts: { refetchOnMount?: boolean } = {},
): UseQueryResult<QuestionsRead, Error> {
  return useQuery({
    queryKey: generatorKeys.questions(org, answerTargetKey(target)),
    queryFn: () => unwrapStr(commands.skillQuestionsRead(org, target)),
    enabled: !!org,
    staleTime: 0,
    refetchOnWindowFocus: false,
    ...(opts.refetchOnMount === undefined ? {} : { refetchOnMount: opts.refetchOnMount }),
  });
}
