import { useMutation, useQuery, useQueryClient, type UseMutationResult, type UseQueryResult } from "@tanstack/react-query";
import { commands, type FinderListing, type InstallOutcome, type Profile } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";

/** In-memory React Query only: the listing is read from Claude Code each time, never kept on disk. */
export const skillFinderKeys = { list: ["skill-finder"] as const };

export function useFinderListing(): UseQueryResult<FinderListing, Error> {
  return useQuery({
    queryKey: skillFinderKeys.list,
    queryFn: () => unwrapStr(commands.skillFinderList(false)),
    retry: false,
  });
}

/** Refresh asks for a fresh read of the marketplaces, and puts the answer straight into the listing. */
export function useRefreshFinder(): UseMutationResult<FinderListing, Error, void> {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => unwrapStr(commands.skillFinderList(true)),
    onSuccess: (data) => qc.setQueryData(skillFinderKeys.list, data),
  });
}

function useSettledInvalidate() {
  const qc = useQueryClient();
  return () => qc.invalidateQueries({ queryKey: skillFinderKeys.list });
}

export function useInstall(): UseMutationResult<InstallOutcome, Error, { marketplace: string; plugin: string }> {
  const settled = useSettledInvalidate();
  return useMutation({
    mutationFn: (v) => unwrapStr(commands.skillFinderInstall(v.marketplace, v.plugin)),
    onSettled: settled,
  });
}

export function useInstallProfile(): UseMutationResult<InstallOutcome[], Error, Profile> {
  const settled = useSettledInvalidate();
  return useMutation({
    mutationFn: (profile) => unwrapStr(commands.skillFinderInstallProfile(profile)),
    onSettled: settled,
  });
}

export function useUninstall(): UseMutationResult<InstallOutcome, Error, { marketplace: string; plugin: string }> {
  const settled = useSettledInvalidate();
  return useMutation({
    mutationFn: (v) => unwrapStr(commands.skillFinderUninstall(v.marketplace, v.plugin)),
    onSettled: settled,
  });
}
