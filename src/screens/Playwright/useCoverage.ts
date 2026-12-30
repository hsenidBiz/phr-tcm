// What the Coverage view reads for the new repo.
//
// Two asks of `pw_new_coverage`: the record alone, which starts nothing and so
// always shows, and the chosen environment's answer, which lists the tests.
// A listing is a repo command, so each is asked once per folder, environment
// and state of the specs (`pw_repo_specs_status`, looked at each time the view
// is shown), then only on Refresh or the header's Refresh. A refusal is an
// answer like any other: nothing asks again by itself, after a Stop included.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { commands, type Coverage } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";

/** The query key of the answers; folder, then environment, are part of it. */
export const COVERAGE_KEY = "pw-new-coverage";
export const SPECS_PRINT_KEY = "pw-new-specs-print";

export type Answer = { coverage?: Coverage; error?: string };

const ask = (clone: string, env: string | null, refresh: boolean): Promise<Answer> =>
  unwrapStr(commands.pwNewCoverage(clone, env, refresh)).then(
    (coverage) => ({ coverage }),
    (e: unknown) => ({ error: e instanceof Error ? e.message : String(e) }),
  );

const KEPT = { retry: false, staleTime: Infinity, gcTime: Infinity } as const;

export function useCoverage({ clone, env, shown }: { clone: string; env: string; shown: boolean }) {
  const qc = useQueryClient();
  const record = useQuery({ queryKey: [COVERAGE_KEY, clone, ""], queryFn: () => ask(clone, null, false), ...KEPT, refetchOnMount: "always" });
  const specs = useQuery({
    queryKey: [SPECS_PRINT_KEY, clone],
    queryFn: () => unwrapStr(commands.pwRepoSpecsStatus(clone)).then((s) => s.fingerprint),
    ...KEPT,
    refetchOnMount: "always",
  });
  const key = [COVERAGE_KEY, clone, env, specs.data ?? ""];
  const listed = useQuery({
    queryKey: key,
    queryFn: () => ask(clone, env, false),
    enabled: shown && env !== "" && !specs.isPending,
    ...KEPT,
  });

  // Shown again: the record and the specs may have changed meanwhile.
  const was = useRef(shown);
  const { refetch: readRecord } = record;
  const { refetch: readSpecs } = specs;
  useEffect(() => {
    if (shown && !was.current) {
      void readRecord();
      void readSpecs();
    }
    was.current = shown;
  }, [shown, readRecord, readSpecs]);

  // The environment's answers hold the record as it was. When it changes they
  // are asked for again, from the lists Rust kept. A refusal is left alone.
  const recorded = record.data?.coverage;
  const seen = useRef(recorded);
  useEffect(() => {
    const before = seen.current;
    seen.current = recorded;
    if (!before || !recorded || before === recorded) return;
    void qc.invalidateQueries(
      { queryKey: [COVERAGE_KEY, clone], predicate: (q) => q.queryKey[2] !== "" && !!(q.state.data as Answer | undefined)?.coverage },
      { cancelRefetch: false },
    );
  }, [recorded, clone, qc]);

  /** Refresh and Try again: the environment's lists are made again, since a
   * plain ask would give the same refusal. */
  const refresh = () => {
    void readRecord();
    if (env) void qc.fetchQuery({ queryKey: key, queryFn: () => ask(clone, env, true), staleTime: 0 });
  };

  const answer = env ? listed.data : undefined;
  return {
    /** The environment's answer once it is in; until then, the record. */
    coverage: answer?.coverage ?? record.data?.coverage,
    /** Why the environment's answer, or else the record, could not be had. */
    error: answer?.error ?? (answer?.coverage ? undefined : record.data?.error),
    /** The environment's tests are being listed, or are about to be. */
    checking: env !== "" && (listed.isFetching || (shown && listed.isPending)),
    reading: record.isFetching,
    refresh,
  };
}
