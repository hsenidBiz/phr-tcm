// The new repo's environment: the folders of its `profiles/`. There is no
// default. One that cannot be used is listed, disabled, with the reason.

import { useQuery } from "@tanstack/react-query";
import { commands, type EnvState } from "../../bindings";
import { Select } from "../../components/ui/select";
import { unwrapStr } from "../../lib/ipc";
import { Hint, StatusBadge } from "./parts";

/** The query key of the environments; the folder is part of it. */
export const ENVS_KEY = "pw-new-environments";

const WHY_NOT: Record<Exclude<EnvState, "Ready">, string> = {
  NoFile: "not set up here",
  TwoFiles: "two settings files",
  BadProfile: "profile cannot be read",
};

/** The environments of the new repo at `clone`; empty reads nothing. */
export function useNewEnvironments(clone: string) {
  return useQuery({
    queryKey: [ENVS_KEY, clone],
    queryFn: () => unwrapStr(commands.pwNewEnvironments(clone)),
    enabled: clone !== "",
    retry: false,
    staleTime: Infinity,
    refetchOnMount: "always",
  });
}

export default function NewEnvironment({
  envs,
  chosen,
  disabled,
  describedBy,
  onChoose,
}: {
  envs: ReturnType<typeof useNewEnvironments>;
  /** Empty until one is chosen. */
  chosen: string;
  disabled: boolean;
  /** The element that says why it is disabled. */
  describedBy?: string;
  onChoose: (env: string) => void;
}) {
  const all = envs.data ?? [];
  const now = all.find((e) => e.name === chosen);
  return (
    <div className="flex flex-wrap items-center gap-2">
      <span className="text-xs text-muted" aria-hidden>
        Environment
      </span>
      <Select
        aria-label="Environment"
        aria-describedby={describedBy}
        className="w-64"
        triggerClassName="py-1.5 text-xs"
        value={chosen}
        disabled={disabled || !envs.data}
        onChange={(e) => {
          if (e.target.value !== chosen) onChoose(e.target.value);
        }}
      >
        {!chosen && (
          <option value="" disabled>
            Choose an environment
          </option>
        )}
        {all.map((e) => (
          <option key={e.name} value={e.name} disabled={e.state !== "Ready"}>
            {e.state === "Ready" ? e.name : `${e.name} (${WHY_NOT[e.state]})`}
          </option>
        ))}
      </Select>
      {!chosen && <StatusBadge tone="warning">No environment chosen</StatusBadge>}
      {now?.shared && <StatusBadge tone="info">Shared with other people</StatusBadge>}
      {now?.version && <span className="text-xs text-muted">{`Version ${now.version}`}</span>}
      {envs.data && !all.some((e) => e.state === "Ready") && (
        <Hint>
          {all.length === 0
            ? "The repo has no environments."
            : "No environment of the repo is ready here. Each one says why in the list."}
        </Hint>
      )}
      {envs.isError && <p className="text-xs text-danger">{envs.error.message}</p>}
    </div>
  );
}
