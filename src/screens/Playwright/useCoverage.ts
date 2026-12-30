// What the Coverage view reads for the new repo.
//
// Two asks of `pw_new_coverage`: the record alone, which starts nothing and so
// always shows, and the chosen environment's answer, which lists the tests.
// The environment is asked again each time it is shown; Rust answers from the
// list it kept when nothing has changed. A refusal is an answer like any
// other: nothing asks again by itself, after a Stop included, and the last
// good answer stays under it.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { commands, type Coverage } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { asked } from "./asks";

/** The query key of the answers; folder, then environment, are part of it. */
export const COVERAGE_KEY = "pw-new-coverage";

export type Answer = { coverage?: Coverage; error?: string };

/** Whose the asks of one environment are (`asks`). */
export const coverageAsks = (clone: string, env: string) => JSON.stringify(["coverage", clone, env]);

const KEPT = { retry: false, staleTime: Infinity, gcTime: Infinity } as const;

export function useCoverage({ clone, env, shown }: { clone: string; env: string; shown: boolean }) {
  const qc = useQueryClient();
  /** One ask; a refusal keeps the last good answer of its key. */
  const ask = async (of: string, refresh: boolean): Promise<Answer> => {
    const command = (id: string | null) => unwrapStr(commands.pwNewCoverage(clone, of || null, refresh, id));
    try {
      return { coverage: await (of ? asked(coverageAsks(clone, of), command) : command(null)) };
    } catch (e) {
      const before = qc.getQueryData<Answer>([COVERAGE_KEY, clone, of])?.coverage;
      return { error: e instanceof Error ? e.message : String(e), coverage: before };
    }
  };
  const record = useQuery({ queryKey: [COVERAGE_KEY, clone, ""], queryFn: () => ask("", false), ...KEPT, refetchOnMount: "always" });
  const key = [COVERAGE_KEY, clone, env];
  const listed = useQuery({ queryKey: key, queryFn: () => ask(env, false), enabled: shown && env !== "", ...KEPT });

  // Shown again, or another environment shown: what was read may have changed.
  const was = useRef(shown);
  const { refetch: readRecord } = record;
  useEffect(() => {
    if (shown && !was.current) void readRecord();
    was.current = shown;
  }, [shown, readRecord]);
  useEffect(() => {
    if (!shown || !env) return;
    const of = [COVERAGE_KEY, clone, env];
    const before = qc.getQueryData<Answer>(of);
    if (before && !before.error) void qc.refetchQueries({ queryKey: of, exact: true }, { cancelRefetch: false });
  }, [shown, env, clone, qc]);

  // An environment refused for what the record said is asked again once the
  // record can be read. Its other answers are asked for when next shown.
  const failed = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (!record.data) return;
    const why = failed.current;
    failed.current = record.data.error;
    if (!why || record.data.error) return;
    void qc.invalidateQueries(
      {
        queryKey: [COVERAGE_KEY, clone],
        predicate: (q) => q.queryKey[2] !== "" && (q.state.data as Answer | undefined)?.error === why,
      },
      { cancelRefetch: false },
    );
  }, [record.data, clone, qc]);

  /** Refresh: the environment's lists are made again, since a plain ask would
   * give the same refusal. */
  const refresh = () => {
    void readRecord();
    if (env) void qc.fetchQuery({ queryKey: key, queryFn: () => ask(env, true), staleTime: 0 });
  };

  const answer = env ? listed.data : undefined;
  return {
    /** The environment's answer once it is in; until then, the record. */
    coverage: answer?.coverage ?? record.data?.coverage,
    /** Why the environment's answer, or else the record, could not be had. */
    error: answer?.error ?? record.data?.error,
    /** What is shown is the environment's answer from before its refusal. */
    stale: !!answer?.error && !!answer.coverage,
    /** The environment's tests are being listed, or are about to be. */
    checking: env !== "" && (listed.isFetching || (shown && listed.isPending)),
    reading: record.isFetching,
    refresh,
  };
}
