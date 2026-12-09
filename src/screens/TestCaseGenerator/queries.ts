import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { commands, type PendingAsk, type SkillWorkspaceSummary, type SkillWorkspaceView } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { SKILL_NAME } from "./model";

/** In-memory React Query only (R6): the workspace is files on disk, read fresh each time. Keys carry the organization (R19). */
export const generatorKeys = {
  workspaces: (org: string) => ["skill-workspaces", org] as const,
  status: (org: string, feature: string) => ["skill-status", org, feature] as const,
  file: (org: string, feature: string, path: string) => ["skill-file", org, feature, path] as const,
  ask: () => ["skill-ask"] as const,
  installed: () => ["skills-installed"] as const,
};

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
    queryFn: () => unwrapStr(commands.skillWorkspaceStatus(org, feature as string)),
    enabled: !!org && !!feature,
    staleTime: 0,
  });
}

export function useWorkspaceFile(org: string, feature: string | null, path: string | null): UseQueryResult<string, Error> {
  return useQuery({
    queryKey: generatorKeys.file(org, feature ?? "", path ?? ""),
    queryFn: () => unwrapStr(commands.skillWorkspaceFile(org, feature as string, path as string)),
    enabled: !!org && !!feature && !!path,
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
