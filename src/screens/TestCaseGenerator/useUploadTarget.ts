import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { commands, type UploadTarget } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { generatorKeys } from "./queries";

/** The PBI the feature's cases go to: the recorded one, or the PBI under the feature's work item. One read, in Rust. */
export function useUploadTarget(org: string, feature: string, enabled: boolean): UseQueryResult<UploadTarget, Error> {
  return useQuery({
    queryKey: generatorKeys.uploadTarget(org, feature),
    queryFn: () => unwrapStr(commands.skillUploadTarget(org, feature)),
    enabled: enabled && !!org && !!feature,
    staleTime: 0,
  });
}
