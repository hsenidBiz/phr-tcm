import { useMutation, useQuery, useQueryClient, type UseMutationResult, type UseQueryResult } from "@tanstack/react-query";
import { commands, type SkillPageSummary, type SkillPageView } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";

/** In-memory React Query only: a preview page is a small file in the app's own data, read fresh each time. */
export const skillPreviewKeys = {
  list: ["skill-previews"] as const,
  page: (id: string) => ["skill-previews", id] as const,
};

export function useSkillPreviewList(): UseQueryResult<SkillPageSummary[], Error> {
  return useQuery({
    queryKey: skillPreviewKeys.list,
    queryFn: () => unwrapStr(commands.listSkillPreviews()),
    staleTime: 0,
  });
}

export function useSkillPreview(id: string | null): UseQueryResult<SkillPageView, Error> {
  return useQuery({
    queryKey: skillPreviewKeys.page(id ?? ""),
    queryFn: () => unwrapStr(commands.readSkillPreview(id as string)),
    enabled: !!id,
    staleTime: 0,
  });
}

export function useRemoveSkillPreview(): UseMutationResult<void, Error, string> {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await unwrapStr(commands.removeSkillPreview(id));
    },
    // The list first, so the selection has moved off the removed page; then its read query is dropped, never refetched.
    onSuccess: async (_, id) => {
      await qc.invalidateQueries({ queryKey: skillPreviewKeys.list, exact: true });
      qc.removeQueries({ queryKey: skillPreviewKeys.page(id), exact: true });
    },
  });
}
