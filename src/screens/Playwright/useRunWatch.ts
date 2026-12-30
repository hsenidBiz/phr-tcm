// Which repo command is this Runner's: the run it started, one that was
// already going when it opened, and their output and end.

import { useEffect, useRef, useState } from "react";
import { commands, events, type PwReport, type RepoKind, type RepoRun } from "../../bindings";
import { unwrapStr } from "../../lib/ipc";
import { addStartedRun, wasStopped } from "../../lib/stoppedRuns";
import { isOwn } from "./asks";

/** The most ends of other runs kept, for a run whose start comes back late. */
export const ENDED_CAP = 20;
/** After a listing or dry count ends, how often and how many times to look
 * for the run it prepared. */
const ADOPT_RETRY_MS = 250;
const ADOPT_TRIES = 8;

export const OTHER_REPO = "A run in the other repo is going.";

/** A listing or dry count being waited out. "yes": the current repo's, or an
 * ask of this Runner's in the new repo: shown and counted as this Runner's.
 * "elsewhere": anyone else's in the new repo. "no": the other repo's. */
type Waiting = { run: number; mine: "yes" | "elsewhere" | "no" };
/** A run that is not this Runner's: the actions wait for it. */
type Foreign = { run: number; why: string; kind: RepoKind; repoRun: RepoRun | null };

export function useRunWatch({
  clone,
  stopped,
  kind,
  env,
  asksKey,
  busy,
  addLine,
  fetchReports,
  onEnd,
  onOtherEnd,
}: {
  clone: string;
  /** The runs kept for clean-up here (`lib/stoppedRuns`). */
  stopped: string[];
  kind: RepoKind;
  /** The new repo's environment; empty for the current repo. */
  env: string;
  /** Whose the new repo's asks of this Runner are (`asks`). */
  asksKey: string;
  /** A list, preview or start of this Runner is in flight. */
  busy: boolean;
  addLine: (line: string) => void;
  fetchReports: () => Promise<PwReport[]>;
  /** This Runner's run ended; `repoRun` names it in the new repo. */
  onEnd: (code: number | null, reportsBefore: Set<string>, repoRun: RepoRun | null) => void;
  /** A run that was not this Runner's ended: the slot is free again. */
  onOtherEnd: (code: number | null, repoRun: RepoRun | null) => void;
}) {
  /** The run started, until its end. */
  const [running, setRunning] = useState<number | null>(null);
  /** A listing or dry count going when this screen opened: not this screen's
   * to adopt, but it is busy until that ends. */
  const [waiting, setWaiting] = useState<Waiting | null>(null);
  const [foreign, setForeign] = useState<Foreign | null>(null);
  // What the event listeners read: the latest values, not the first render's.
  // `ended` holds the end of a run whose start has not come back yet: a run
  // that fails at once can end before `pw_run` answers.
  const live = useRef({
    busy,
    running,
    waiting,
    foreign,
    repoRun: null as RepoRun | null,
    reportsBefore: new Set<string>(),
    ended: new Map<number, number | null>(),
  });
  live.current.busy = busy;
  live.current.running = running;
  live.current.waiting = waiting;
  live.current.foreign = foreign;

  /** Keep only ends newer than `run` (and at most ENDED_CAP of them). */
  const prune = (run: number) => {
    const ended = live.current.ended;
    for (const id of [...ended.keys()]) if (id <= run) ended.delete(id);
    while (ended.size > ENDED_CAP) ended.delete(ended.keys().next().value as number);
  };

  /** This run is this screen's now. */
  const adoptRun = (run: number, repoRun: RepoRun | null) => {
    prune(run);
    live.current.repoRun = repoRun;
    live.current.running = run;
    setRunning(run);
  };

  /**
   * Take on the repo command going now, if it is a test run. A listing or dry
   * count (brief) is waited out instead, and looked at again when it ends:
   * the run it was preparing starts right after. `tries` re-asks a moment
   * later while nothing is going yet.
   */
  const adopt = useRef(async (_tries: number) => {});
  adopt.current = async (tries) => {
    try {
      const now = await unwrapStr(commands.pwRepoRunning());
      const l = live.current;
      if (l.busy || l.running !== null) return;
      if (!now) {
        if (tries > 0) setTimeout(() => void adopt.current(tries - 1), ADOPT_RETRY_MS);
        return;
      }
      if (!now.label.startsWith("npx playwright") || l.ended.has(now.run)) return;
      if (now.brief) {
        const mine = now.kind !== kind ? "no" : kind === "New" && !isOwn(asksKey, now.ask) ? "elsewhere" : "yes";
        const w: Waiting = { run: now.run, mine };
        l.waiting = w;
        setWaiting(w);
        return;
      }
      const theirs =
        now.kind !== kind
          ? OTHER_REPO
          : kind === "New" && now.repo_run?.env !== env
            ? now.repo_run
              ? `A run in ${now.repo_run.env} is going. Choose that environment to watch or stop it.`
              : "A run in another environment is going."
            : null;
      if (theirs) {
        l.foreign = { run: now.run, why: theirs, kind: now.kind, repoRun: now.repo_run };
        setForeign(l.foreign);
        return;
      }
      // Kept here too: a window that was reloaded never saw its start answer.
      if (now.repo_run) addStartedRun(clone, now.repo_run.env, now.repo_run.run_id);
      l.reportsBefore = new Set((await fetchReports()).map((r) => r.run_id));
      if (l.busy || l.running !== null || l.ended.has(now.run)) return;
      adoptRun(now.run, now.repo_run);
    } catch {
      // Nothing to adopt.
    }
  };

  /** The run ended. */
  const finish = useRef((_code: number | null) => {});
  finish.current = (code) => {
    setRunning(null);
    live.current.running = null;
    onEnd(code, live.current.reportsBefore, live.current.repoRun);
  };

  const append = useRef(addLine);
  append.current = addLine;
  const otherEnd = useRef(onOtherEnd);
  otherEnd.current = onOtherEnd;

  useEffect(() => {
    const lines = events.pwOutput.listen((e) => {
      const { busy, running, waiting } = live.current;
      // The new repo: a line says whose ask it is for. A run adopted after a
      // reload is followed by its id.
      // The current repo: once the run's id is known, only its lines. Before
      // that (the listing and the dry count, whose ids are not exposed) only
      // while this screen is itself starting something.
      const ours =
        kind === "New"
          ? e.payload.run === running || isOwn(asksKey, e.payload.ask)
          : running !== null
            ? e.payload.run === running
            : (waiting?.mine === "yes" && e.payload.run === waiting.run) || busy;
      if (ours) append.current(e.payload.line);
    });
    let gone = false;
    const done = events.pwDone.listen((e) => {
      const { run, code } = e.payload;
      if (run === live.current.running) finish.current(code);
      else if (run === live.current.waiting?.run) {
        // The listing or dry count ended: the run it prepared, if any, is
        // about to start. Look again, for a moment.
        live.current.waiting = null;
        setWaiting(null);
        if (!gone) void adopt.current(ADOPT_TRIES);
      } else if (run === live.current.foreign?.run) {
        const theirs = live.current.foreign.repoRun;
        live.current.foreign = null;
        setForeign(null);
        otherEnd.current(code, theirs);
        if (!gone) void adopt.current(0);
      } else {
        live.current.ended.set(run, code);
        prune(live.current.running ?? 0);
      }
    });
    // A run started before this screen was (the tab was left and come back
    // to) is still this Runner's: Stop works, the actions wait, and its
    // output and end arrive here.
    void adopt.current(0);
    return () => {
      gone = true;
      for (const un of [lines, done]) un.then((f) => f()).catch(() => {});
    };
    // Mount only: `live` and `finish` carry the current values.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // A run kept for clean-up may be the one going. It is shown only once what
  // is running has been asked since it appeared: at first, and again for a
  // run another screen started.
  const [looked, setLooked] = useState<ReadonlySet<string>>(() => new Set());
  useEffect(() => {
    const unseen = stopped.filter((id) => !looked.has(id));
    if (unseen.length === 0) return;
    void adopt.current(0).then(() => setLooked((seen) => new Set([...seen, ...unseen])));
  }, [stopped, looked]);
  const goingId = running !== null ? live.current.repoRun?.run_id : foreign?.repoRun?.run_id;
  /** The kept runs that are not going, or are being stopped. */
  const over = stopped.filter((id) => looked.has(id) && (id !== goingId || wasStopped(id)));

  /** The run `pw_run` answered with: this Runner's, or already over. */
  const started = (run: number, repoRun: RepoRun | null) => {
    live.current.repoRun = repoRun;
    const ended = live.current.ended;
    if (ended.has(run)) {
      const code = ended.get(run) ?? null;
      prune(run);
      finish.current(code);
    } else adoptRun(run, repoRun);
  };

  /** What was listed before a run, so its end opens only its own report. */
  const setReportsBefore = (ids: Set<string>) => {
    live.current.reportsBefore = ids;
  };

  /** The new repo's name for the run that is `running`. */
  const repoRun = () => live.current.repoRun;

  return { running, waiting, foreign, over, repoRun, started, setReportsBefore };
}
