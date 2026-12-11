import { useMutation } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "../lib/toast";
import {
  forgetRecentImport,
  loadRecentImports,
  recordRecentImport,
} from "../lib/recentImports";
import { commands, events, type PbiHit, type SharedQueue, type TestCase } from "../bindings";
import { CASES_DIR, isInsideCasesDir, loadWorkingDir } from "../lib/workingDir";
import PickPbiEmpty from "../components/PickPbiEmpty";
import GeneralComments from "../components/GeneralComments";
import QueueSection from "../components/QueueSection";
import { appIsInView, osNotify } from "../lib/assignedAlerts";
import SyncReport from "../components/SyncReport";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { Modal } from "../components/ui/modal";
import {
  fileName,
  loadWatches,
  saveWatches,
  syncFromFile,
  syncNotification,
  patchWatch,
  upsertWatch,
  withoutFileCases,
  type SyncChange,
  type WatchedFile,
} from "../lib/fileSync";
import { useQueue } from "../hooks/useQueue";
import {
  IconAttach,
  IconCancel,
  IconConfirm,
  IconImport,
  IconNext,
  IconRemove,
  IconStopWatching,
  IconWikiLink,
} from "../lib/actionIcons";
import { cn } from "../lib/cn";
import { unwrapStr } from "../lib/ipc";

/** Two spellings of the same file. Windows paths compare case-insensitively
 * and either separator reaches us (the picker, a recent-imports entry, a
 * path the copy command returned), so a plain `===` would miss a watch that
 * is genuinely on the same file. */
const samePath = (a: string, b: string) =>
  a.replace(/\//g, "\\").toLowerCase() === b.replace(/\//g, "\\").toLowerCase();

/** A picked spec path as it is stored: relative when it lives under the
 * JSON file's directory (so the pair travels together), else absolute. */
export function specEntryFor(jsonPath: string, picked: string): string {
  const norm = (p: string) => p.replace(/\\/g, "/");
  const dir = norm(jsonPath).replace(/\/[^/]*$/, "") + "/";
  const p = norm(picked);
  return p.toLowerCase().startsWith(dir.toLowerCase()) ? p.slice(dir.length) : picked;
}

/** How many spec chips a watched file shows before the rest fold behind
 * "+N more". */
const SPEC_CHIPS_SHOWN = 12;

const isWikiLink = (spec: string) => /^https?:\/\//i.test(spec);

/** A spec path split at its last separator: the folder it sits in (as
 * written, so a relative `../doc/Solution Design` stays that) and the file. */
function splitSpec(spec: string): { dir: string; name: string } {
  const at = Math.max(spec.lastIndexOf("/"), spec.lastIndexOf("\\"));
  return at < 0 ? { dir: "", name: spec } : { dir: spec.slice(0, at), name: spec.slice(at + 1) };
}

/** A wiki page's name from its link: the last part of the address, read as
 * words. The link itself stays the chip's tooltip, never its text. */
function wikiTitle(url: string): string {
  try {
    const u = new URL(url);
    const last = u.pathname.split("/").filter(Boolean).pop() ?? "";
    const words = decodeURIComponent(last).replace(/[-_]+/g, " ").trim();
    return words && !/^\d+$/.test(words) ? words : "Wiki page";
  } catch {
    return "Wiki page";
  }
}

const chipLabel = (spec: string) => (isWikiLink(spec) ? wikiTitle(spec) : splitSpec(spec).name);

/** Each spec's remove button name. A label that is alone is "Remove <label>";
 * two chips that share one (the same file name in two folders, two wiki links
 * that both fall back to "Wiki page") add where they differ, so a screen
 * reader never hears two identical buttons. */
function removeNames(specs: string[]): Map<string, string> {
  const byLabel = new Map<string, string[]>();
  for (const s of specs) byLabel.set(chipLabel(s), [...(byLabel.get(chipLabel(s)) ?? []), s]);
  const names = new Map<string, string>();
  for (const [label, same] of byLabel) {
    same.forEach((s, i) => {
      if (same.length === 1) names.set(s, `Remove ${label}`);
      else if (isWikiLink(s)) names.set(s, `Remove ${label} (link ${i + 1})`);
      else names.set(s, `Remove ${label} from ${splitSpec(s).dir || "this folder"}`);
    });
  }
  // A last guard: names that are still the same get a number.
  const seen = new Map<string, number>();
  for (const [s, name] of names) {
    const n = (seen.get(name) ?? 0) + 1;
    seen.set(name, n);
    if (n > 1) names.set(s, `${name} (${n})`);
  }
  return names;
}

/** The specs, grouped by the folder they sit in (wiki links together), in
 * the order each group first appears. */
function groupSpecs(specs: string[]): { key: string; dir: string; items: string[] }[] {
  const groups: { key: string; dir: string; items: string[] }[] = [];
  for (const spec of specs) {
    const wiki = isWikiLink(spec);
    const dir = wiki ? "" : splitSpec(spec).dir;
    const key = wiki ? "\u0000wiki" : `dir:${dir}`;
    const found = groups.find((g) => g.key === key);
    if (found) found.items.push(spec);
    else groups.push({ key, dir, items: [spec] });
  }
  return groups;
}

/** One watched file's line, and its `specs` list under it: spec documents
 * and wiki links shown beside its cases in the browser review page. Attach
 * spec picks one or more files off disk; Add wiki link pastes a URL; either
 * writes the list straight back to the file's own `specs` field. The specs
 * are chips under their folder, each with its own remove button. */
function WatchedFileRow({
  watch,
  onStop,
  onSaved,
}: {
  watch: WatchedFile;
  onStop: () => void;
  onSaved: (specs: string[], stamp: string) => void;
}) {
  const [linkOpen, setLinkOpen] = useState(false);
  const [link, setLink] = useState("");
  const [expanded, setExpanded] = useState(false);
  const specs = watch.specs ?? [];
  const save = useMutation({
    mutationFn: (next: string[]) => unwrapStr(commands.saveSpecs(watch.path, next)),
    onSuccess: (stamp, next) => onSaved(next, stamp),
    onError: (e) => toast.error(`Could not save the specs: ${e.message}`),
  });
  const attach = async () => {
    const picked = await open({
      multiple: true,
      // Only markdown can be a spec (the save refuses anything else).
      filters: [{ name: "Markdown documents", extensions: ["md", "markdown"] }],
    });
    const list = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (list.length === 0) return;
    const has = (p: string) => specs.some((s) => s.toLowerCase() === p.toLowerCase());
    const added = list.map((p) => specEntryFor(watch.path, p)).filter((p) => !has(p));
    if (added.length > 0) save.mutate([...specs, ...added]);
  };
  const addLink = () => {
    const url = link.trim();
    if (!url) return;
    setLink("");
    setLinkOpen(false);
    if (!specs.some((s) => s.toLowerCase() === url.toLowerCase())) save.mutate([...specs, url]);
  };
  const hidden = expanded ? 0 : Math.max(0, specs.length - SPEC_CHIPS_SHOWN);
  const groups = groupSpecs(hidden > 0 ? specs.slice(0, SPEC_CHIPS_SHOWN) : specs);
  const name = fileName(watch.path);
  const removeName = removeNames(specs);
  return (
    <>
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span className="id-mono min-w-0 flex-1 basis-40 truncate text-text" title={watch.path}>
          {name}
        </span>
        <span className="shrink-0 text-faint">
          {watch.snapshot.length} case{watch.snapshot.length === 1 ? "" : "s"}
        </span>
        <Button variant="ghost" size="sm" disabled={save.isPending} onClick={() => void attach()}>
          <IconAttach aria-hidden />
          Attach spec
        </Button>
        {linkOpen ? (
          <Input
            aria-label="Wiki page link"
            placeholder="Paste an Azure DevOps wiki page link"
            className="w-72 max-w-full py-1.5"
            value={link}
            onChange={(e) => setLink(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") addLink();
              if (e.key === "Escape") {
                setLinkOpen(false);
                setLink("");
              }
            }}
            autoFocus
          />
        ) : (
          <Button variant="ghost" size="sm" onClick={() => setLinkOpen(true)}>
            <IconWikiLink aria-hidden />
            Add wiki link
          </Button>
        )}
        <Button variant="ghost" size="sm" aria-label={`Stop watching ${name}`} onClick={onStop}>
          <IconStopWatching aria-hidden />
          Stop
        </Button>
      </div>
      {specs.length > 0 && (
        <div className="ml-4 space-y-1.5">
          {groups.map((g) => (
            <div key={g.key} className="space-y-0.5">
              {g.dir && (
                <div className="id-mono truncate text-muted" title={g.dir}>
                  {g.dir}
                </div>
              )}
              <ul className="flex flex-wrap gap-1">
                {g.items.map((s) => {
                  const label = chipLabel(s);
                  return (
                    <li
                      key={s}
                      title={s}
                      className="inline-flex max-w-full items-center gap-1 rounded border border-border/60 bg-surface py-0.5 pl-1.5 pr-0.5"
                    >
                      {isWikiLink(s) && <IconWikiLink aria-hidden className="size-3 shrink-0 text-muted" />}
                      <span className={cn("min-w-0 truncate text-text", !isWikiLink(s) && "id-mono")}>{label}</span>
                      <button
                        type="button"
                        aria-label={removeName.get(s) ?? `Remove ${label}`}
                        disabled={save.isPending}
                        className="flex size-4 shrink-0 items-center justify-center rounded text-faint hover:text-danger focus-visible:outline-2 focus-visible:outline-accent disabled:pointer-events-none disabled:opacity-50"
                        onClick={() => save.mutate(specs.filter((x) => x !== s))}
                      >
                        <IconCancel aria-hidden className="size-3" />
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
          {specs.length > SPEC_CHIPS_SHOWN && (
            <Button
              variant="ghost"
              size="sm"
              className="h-auto px-1.5 py-0.5"
              aria-expanded={expanded}
              onClick={() => setExpanded((e) => !e)}
            >
              {expanded ? "Show fewer" : `+${hidden} more`}
            </Button>
          )}
        </div>
      )}
    </>
  );
}

export default function ImportFile({
  org,
  project,
  pbi,
  onPickPbi,
}: {
  org: string;
  project: string;
  pbi: PbiHit | null;
  onPickPbi?: (pbi: PbiHit) => void;
}) {
  const { queue, setQueue } = useQueue(org, pbi?.id ?? null);
  const [warnings, setWarnings] = useState<string[]>([]);
  /** Recently imported JSON files, offered back when the queue is empty. */
  const [recents, setRecents] = useState(loadRecentImports);
  const [shareLink, setShareLink] = useState("");
  // A fetched draft whose PBI differs from the current selection: the
  // queue is stored PER PBI, so loading it here would hide the cases the
  // moment the user switches. Ask first.
  const [choice, setChoice] = useState<SharedQueue | null>(null);
  // Cases waiting for a specific PBI to become current. Switching PBI is
  // async (App owns it, useQueue re-keys on the new id), so the load is
  // deferred until `pbi` actually matches - writing immediately would put
  // them in the OLD PBI's queue, which is the bug this fixes.
  const [pendingFor, setPendingFor] = useState<{
    pbiId: number;
    data: SharedQueue;
    extraWarnings: string[];
  } | null>(null);

  // Every JSON file this queue was imported from, so an assistant editing
  // any of them flows straight through. Persisted per PBI, so leaving the
  // tab (or the app) doesn't stop the watches.
  const [watches, setWatchesState] = useState<WatchedFile[]>([]);
  // What each watched file has done to the queue since the user last
  // cleared it. Piles up on purpose: an assistant saving three times in a
  // row used to leave only the third save visible, and the earlier edits
  // could then only be found by diffing the file by hand. The X on the
  // panel is the only thing that clears one.
  const [reports, setReports] = useState<
    {
      path: string;
      file: string;
      /** The queue and the file's contents when this pile started - what
       * the accumulated changes are measured against. */
      baseQueue: TestCase[];
      baseSnapshot: TestCase[];
      changes: SyncChange[];
      warnings: number;
      intoEmpty: boolean;
    }[]
  >([]);
  // The watches the user asked to drop, pending the "and their cases?"
  // answer. A list rather than one file so Stop and Stop all go through
  // the same confirmation - the question is identical, only the count
  // differs, and two dialogs would be two things to keep in step.
  const [dropping, setDropping] = useState<WatchedFile[] | null>(null);

  // Keyed on the id, never the object: a new PbiHit identity on every
  // render would re-arm the effects below and could cancel an in-flight
  // re-parse forever.
  const pbiId = pbi?.id ?? null;
  const setWatches = useCallback(
    (next: WatchedFile[] | ((prev: WatchedFile[]) => WatchedFile[])) => {
      setWatchesState((prev) => {
        const list = typeof next === "function" ? next(prev) : next;
        if (pbiId != null) saveWatches(org, pbiId, list);
        return list;
      });
    },
    [org, pbiId],
  );

  // The scope on screen NOW, for callbacks that outlive the render that
  // created them (the shared-import write below).
  const scopeNow = useRef({ org, pbiId });
  scopeNow.current = { org, pbiId };

  // Scope switch -> that PBI's watches, and drop a report about the old one.
  useEffect(() => {
    setWatchesState(pbiId != null ? loadWatches(org, pbiId) : []);
    setReports([]);
    setDropping(null);
  }, [org, pbiId]);

  // The intake's output path, while THIS tab is open. App persists it to
  // storage for the case where the developer is elsewhere, and this tab
  // re-reads storage only on mount or a scope switch - so with the tab
  // already open during intake, the new path never reached the list above
  // and no watcher was armed: the assistant wrote the file and nothing
  // imported it. Folding it into state here arms the watcher at once (the
  // effect below keys on the set of paths). Idempotent with App's write.
  useEffect(() => {
    if (pbiId == null) return;
    let live = true;
    let unlisten: (() => void) | undefined;
    void events.intakeOutputPath
      .listen((e) => {
        const path = e.payload.path?.trim();
        if (!path) return;
        // A file queued for another PBI belongs to that PBI's tab.
        if (e.payload.pbi != null && e.payload.pbi !== pbiId) return;
        setWatches((prev) =>
          prev.some((w) => w.path === path) ? prev : upsertWatch(prev, { path, stamp: "", snapshot: [] }),
        );
      })
      .then((f) => {
        if (live) unlisten = f;
        else f();
      });
    return () => {
      live = false;
      void (async () => {
        try {
          await unlisten?.();
        } catch {
          /* already detached */
        }
      })();
    };
  }, [pbiId, setWatches]);

  // The reconcile reads the queue but must not re-run when it changes -
  // only a new file fingerprint should trigger it.
  const queueRef = useRef(queue);
  queueRef.current = queue;

  // Newest fingerprint per path, as reported by the OS watcher. Nothing
  // polls - untouched files cost nothing at all.
  const [detected, setDetected] = useState<Record<string, string>>({});
  // A stable key so the arming effect re-runs when the SET of watched
  // paths changes, but not when a fingerprint or snapshot does.
  const watchedPaths = JSON.stringify(watches.map((w) => w.path));

  useEffect(() => {
    const paths: string[] = JSON.parse(watchedPaths);
    if (paths.length === 0) return;
    let live = true;
    let unlisten: (() => void) | undefined;

    void (async () => {
      for (const path of paths) {
        const r = await commands.watchFile(path);
        if (!live) return;
        if (r.status === "error") {
          // A file that is gone (moved to History, deleted) is dropped quietly.
          const gone = !(await commands.fileStamp(path));
          if (!live) return;
          if (!gone) toast.error(`Could not watch ${fileName(path)}: ${r.error}`);
          setWatches((prev) => prev.filter((w) => w.path !== path));
          continue;
        }
        // The watcher only reports changes from now on, so check once for
        // an edit made while the app was closed or this tab was elsewhere.
        const current = await commands.fileStamp(path);
        if (live && current) setDetected((d) => ({ ...d, [path]: current }));
      }
    })();

    void events.watchedFileChanged
      .listen((e) => {
        setDetected((d) => ({ ...d, [e.payload.path]: e.payload.stamp }));
      })
      .then((f) => {
        if (live) unlisten = f;
        else f();
      });

    return () => {
      live = false;
      // Teardown must never throw or reject: this also runs when the app
      // is shutting down, where the IPC bridge may already be gone.
      // `unlisten` resolves asynchronously despite its void signature.
      void (async () => {
        try {
          await unlisten?.();
        } catch {
          /* already detached */
        }
      })();
      void commands.unwatchAllFiles().catch(() => {});
    };
    // Only the SET of paths re-arms the watchers; a new fingerprint must not.
  }, [watchedPaths, setWatches]);

  // One reconcile per file whose fingerprint moved. Serialized through a
  // ref-guard so two files saved at once can't interleave their queue
  // writes and lose one of them.
  //
  // A run that a re-render cancels bumps `syncTick` when it lets go of the
  // guard. Without it the cancelled file was never retried: the re-render
  // that cancelled it had already bailed on the guard, and nothing else
  // re-runs this. Arming two stale files did exactly that on every launch.
  const syncing = useRef(false);
  const [syncTick, setSyncTick] = useState(0);
  useEffect(() => {
    const stale = watches.find((w) => detected[w.path] && detected[w.path] !== w.stamp);
    if (!stale || syncing.current) return;

    syncing.current = true;
    let cancelled = false;
    const fresh = detected[stale.path];
    void (async () => {
      try {
        const r = await commands.parseImportFile(stale.path);
        if (cancelled) return;
        if (r.status === "error") {
          // Now invalid JSON. Adopt the fingerprint anyway, so this same
          // broken content isn't re-parsed and re-toasted on the next event.
          setWatches((prev) =>
            prev.map((w) => (w.path === stale.path ? { ...w, stamp: fresh } : w)),
          );
          toast.error(`${fileName(stale.path)} could not be read: ${r.error}`);
          return;
        }
        // The set-wide comment lives in the same file, so an edit can have
        // moved it as well. Read BEFORE the sync is computed: nothing may
        // await between reading the queue and writing it back.
        const comment = await commands.readGeneralComment(stale.path);
        if (cancelled) return;
        const specs = r.data.specs;
        // Captured BEFORE the sync lands: whether these cases flowed into
        // an empty queue decides whether the banner says "loaded" or
        // reports an edit.
        const wasEmpty = queueRef.current.length === 0;
        const synced = syncFromFile(queueRef.current, stale.snapshot, r.data.cases);
        setWatches((prev) =>
          patchWatch(prev, stale.path, {
            stamp: fresh,
            snapshot: synced.snapshot,
            comment,
            specs,
          }),
        );
        setWarnings(r.data.warnings);
        // Re-applied to the queue as it is when React runs the update, so a
        // row save or the post-submit id stamp landing in between is kept.
        if (synced.changes.length > 0) {
          setQueue((q) => syncFromFile(q, stale.snapshot, r.data.cases).queue);
        }
        // Report a save that produced only warnings too - a draft that
        // stopped being valid is exactly what someone needs to hear about.
        if (synced.changes.length > 0 || r.data.warnings.length > 0) {
          setReports((prev) => {
            const open = prev.find((x) => x.path === stale.path);
            // A pile that is already open keeps its baselines, so the panel
            // shows everything since the user last cleared it - not just
            // this save.
            const baseQueue = open?.baseQueue ?? queueRef.current;
            const baseSnapshot = open?.baseSnapshot ?? stale.snapshot;
            const entry = {
              path: stale.path,
              file: fileName(stale.path),
              baseQueue,
              baseSnapshot,
              // The whole point: measured from the baseline, not from the
              // previous save. syncFromFile's queue and snapshot outputs
              // are not used here - the queue above already synced.
              changes: syncFromFile(baseQueue, baseSnapshot, r.data.cases).changes,
              warnings: r.data.warnings.length,
              intoEmpty: baseQueue.length === 0,
            };
            // An edit that puts the file back the way it started leaves
            // nothing to report - the pile goes rather than showing zero.
            if (entry.changes.length === 0 && entry.warnings === 0) {
              return prev.filter((x) => x.path !== stale.path);
            }
            return open
              ? prev.map((x) => (x.path === stale.path ? entry : x))
              : [...prev, entry];
          });
          // The whole point of watching a file is that an assistant can
          // edit it while you are somewhere else. If the app is behind
          // another window the report panel is not feedback at all, so
          // the OS says it instead - and stays quiet when you are looking.
          if (!appIsInView()) {
            const n = syncNotification(fileName(stale.path), synced.changes, wasEmpty);
            void osNotify(n.title, n.body);
          }
        }
      } finally {
        syncing.current = false;
        if (cancelled) setSyncTick((n) => n + 1);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [detected, watches, setWatches, setQueue, syncTick]);

  // A general comment typed in the browser view. The file is already
  // written; this keeps the app's panel and its fingerprint in step.
  useEffect(() => {
    const un = events.draftGeneralCommentSaved.listen((e) => {
      setWatches((prev) =>
        patchWatch(prev, e.payload.path, { comment: e.payload.text, stamp: e.payload.stamp }),
      );
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [setWatches]);

  // A per-case comment typed there lands in the same file, so the watch's
  // fingerprint has to move too - the watcher stays quiet about the app's
  // own write, so nothing else would tell us.
  useEffect(() => {
    const un = events.draftCommentSaved.listen((e) => {
      if (!e.payload.path) return;
      setWatches((prev) => patchWatch(prev, e.payload.path, { stamp: e.payload.stamp }));
    });
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, [setWatches]);

  const dismissReport = useCallback(
    (path: string) => setReports((prev) => prev.filter((r) => r.path !== path)),
    [],
  );

  /** Stop following these files, optionally taking their cases with them.
   *
   * The cases of ALL the dropped files are considered together against the
   * ones that remain, so a case two dropped files share still goes, and a
   * case a surviving file also contains still stays. */
  const dropWatch = useCallback(
    (targets: WatchedFile[], alsoRemoveCases: boolean) => {
      const dropped = new Set(targets.map((t) => t.path));
      for (const t of targets) void commands.unwatchFile(t.path).catch(() => {});
      const others = watches.filter((w) => !dropped.has(w.path));
      setWatches(others);
      if (alsoRemoveCases) {
        const owned = targets.flatMap((t) => t.snapshot);
        setQueue((q) =>
          withoutFileCases(
            q,
            owned,
            others.map((w) => w.snapshot),
          ),
        );
      }
      setDropping(null);
    },
    [watches, setWatches, setQueue],
  );

  // Rows the last sync touched, so the queue itself shows where the change
  // landed rather than only naming it in the banner.
  const flash = useMemo(() => {
    if (reports.length === 0) return undefined;
    const m: Record<string, "added" | "changed"> = {};
    for (const r of reports) {
      for (const c of r.changes) {
        if (c.kind !== "removed") m[c.key] = c.kind;
      }
    }
    return m;
  }, [reports]);

  // The same rows' own changes, so a NEW row can show what the file did to
  // it. Newest report wins when two cover one row. Gone with the report.
  const fileChanges = useMemo(() => {
    if (reports.length === 0) return undefined;
    const m: Record<string, SyncChange> = {};
    for (const r of reports) {
      for (const c of r.changes) {
        if (c.kind === "changed") m[c.key] = c;
      }
    }
    return m;
  }, [reports]);

  useEffect(() => {
    if (!pendingFor || pbi?.id !== pendingFor.pbiId) return;
    const { pbiId: forPbi, data, extraWarnings } = pendingFor;
    setQueue((q) => [...q, ...data.cases]);
    setWarnings([...extraWarnings, ...data.warnings]);
    setPendingFor(null);
    // A share link has no file behind it, so the post-submit id write-back
    // had nowhere to land - the created ids lived only in Azure DevOps and
    // a re-import of the same drafts silently created every case again.
    // Materialize the share as a real local draft and follow it like any
    // imported file, so the whole stamping machinery just works.
    void commands.materializeSharedDraft(forPbi, data.cases).then((r) => {
      if (!r || (r.status === "ok" && !r.data)) return; // defensive: mocked/absent backend
      if (r.status === "error") {
        toast.warning(
          `Imported, but a local copy could not be saved: ${r.error}. ` +
            `Without that file the app can't remember the ids a submit creates, ` +
            `so after submitting, use View Test Cases → Export JSON to keep a copy with the ids.`,
          { duration: 15000 },
        );
        return;
      }
      const entry = { path: r.data.path, stamp: r.data.stamp, snapshot: data.cases };
      const now = scopeNow.current;
      if (now.org === org && now.pbiId === forPbi) {
        setWatches((prev) => upsertWatch(prev, entry));
      } else {
        // The user moved to another PBI while the copy was written. The
        // setter above would read THAT PBI's list and save it under this
        // one's key, so the watch goes straight into this PBI's stored
        // list instead - picked up when the user comes back.
        saveWatches(org, forPbi, upsertWatch(loadWatches(org, forPbi), entry));
      }
      toast.info(`Saved a local copy and watching it for changes: ${fileName(r.data.path)}`);
    });
    toast.success(
      `Imported ${data.cases.length} shared case${data.cases.length === 1 ? "" : "s"} for review.`,
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingFor, pbi?.id, setQueue]);

  // A pasted share link (see ado_share.rs): one-time use - a successful
  // import revokes it, so a second paste tells the user it's spent.
  const importShared = useMutation({
    mutationFn: async () => {
      const r = await commands.fetchSharedQueue(shareLink.trim());
      if (r.status === "error") throw new Error(r.error);
      return r.data;
    },
    onSuccess: (data) => {
      setShareLink("");
      if (pbi && data.pbi_id !== pbi.id) {
        setChoice(data); // ask which PBI's queue to load into
        return;
      }
      setPendingFor({ pbiId: data.pbi_id, data, extraWarnings: [] });
    },
    onError: (e) => toast.error(`Shared import failed: ${e.message}`),
  });

  const importFile = useMutation({
    // `givenPath` set: a Recent JSON Imports row - same importer, no file
    // dialog. Absent: the Import button's normal picker flow.
    mutationFn: async (givenPath: string | undefined) => {
      // JSON is the import format (the AI round-trip file exports produce).
      const picked =
        givenPath ??
        (await open({
          multiple: false,
          filters: [{ name: "Test cases (JSON)", extensions: ["json"] }],
        }));
      if (typeof picked !== "string") return null;
      // With a working repository set, the repo's .test-cases folder is
      // where files live: a pick from anywhere else is copied in, and the
      // COPY is what gets parsed, remembered and watched - so an assistant
      // editing "the file" edits the one the app is following.
      const root = loadWorkingDir();
      let path = picked;
      let copied = false;
      let displaced: string | null = null;
      if (root && !isInsideCasesDir(root, picked)) {
        const c = await commands.copyIntoCases(root, picked);
        if (c.status === "error") throw new Error(c.error);
        path = c.data.path;
        displaced = c.data.displaced;
        copied = path !== picked;
      }
      const r = await commands.parseImportFile(path);
      if (r.status === "error") throw new Error(r.error);
      return {
        path,
        picked,
        copied,
        displaced,
        stamp: await commands.fileStamp(path),
        data: r.data,
        // Whatever the file already says about the set as a whole - very
        // often written by whoever generated it.
        comment: await commands.readGeneralComment(path),
        specs: r.data.specs,
      };
    },
    onSuccess: (res) => {
      if (!res) return;
      const { path, picked, copied, displaced, stamp, data, comment, specs } = res;
      // The copy is the file from here on, so a watch left on the ORIGINAL
      // would keep feeding the queue from the download folder - two files
      // claiming the same cases, and the one the assistant edits is not the
      // one being followed. Only the entry goes; the cases stay, since the
      // copy carries exactly the same ones.
      if (copied) {
        const stale = watches.filter((w) => samePath(w.path, picked));
        if (stale.length > 0) dropWatch(stale, false);
      }
      setQueue((q) => [...q, ...data.cases]);
      setWarnings(data.warnings);
      setReports([]);
      setRecents(recordRecentImport(path));
      // From here on, edits to this file land in the queue by themselves.
      // Re-importing the same file replaces its entry rather than adding a
      // second watch on it.
      if (stamp)
        setWatches((prev) =>
          upsertWatch(prev, { path, stamp, snapshot: data.cases, comment, specs }),
        );
      toast.success(
        `Imported ${data.cases.length} case${data.cases.length === 1 ? "" : "s"}` +
          (data.warnings.length ? ` with ${data.warnings.length} warning(s)` : "") +
          (displaced
            ? ` - replaced the copy in ${CASES_DIR}; the previous one is in .history`
            : copied
              ? ` - copied into ${CASES_DIR}`
              : ""),
      );
    },
    // A recent whose file is gone (or unreadable) is not worth offering
    // again - the row disappears with the explanation, rather than failing
    // identically on every future click.
    onError: (e, givenPath) => {
      if (typeof givenPath === "string") {
        setRecents(forgetRecentImport(givenPath));
        toast.error(`Could not reopen ${fileName(givenPath)}: ${e.message}. Removed from recent imports.`);
        return;
      }
      toast.error(`Import failed: ${e.message}`);
    },
  });

  if (!org || !project || !pbi) {
    return (
      <PickPbiEmpty
        message="Pick an organization, project and PBI in the bar above, then import a JSON file of test cases."
        org={org}
        project={project}
        onPickPbi={onPickPbi}
      />
    );
  }

  return (
    <div className="space-y-4">
      <section
        data-tour="import-drop"
        aria-label="Import test cases"
        className="space-y-3 rounded-md border border-border bg-surface p-4"
      >
        <p className="text-sm text-muted">
          Import your test cases from a JSON file. Imported files are watched -
          edit the file and the changes flow into the queue automatically.
          Cases that carry an id update that exact work item; cases without
          one are created new.
        </p>
        <div className="flex gap-2">
          <Button disabled={importFile.isPending} onClick={() => importFile.mutate(undefined)}>
            <IconImport aria-hidden />
            {importFile.isPending ? "Importing" : "Import JSON"}
          </Button>
        </div>
        {watches.length > 0 && (
          <div className="space-y-1 rounded-md border border-border/60 bg-surface-2 px-2.5 py-1.5 text-xs">
            <div className="flex items-center gap-2">
              <span className="relative flex h-2 w-2 shrink-0" aria-hidden>
                <span className="absolute inline-flex h-full w-full rounded-full bg-accent opacity-60 motion-safe:animate-ping" />
                <span className="relative inline-flex h-2 w-2 rounded-full bg-accent" />
              </span>
              <span className="text-muted">
                {watches.length === 1
                  ? "Watching 1 file — edits are applied to the queue automatically."
                  : `Watching ${watches.length} files — edits are applied to the queue automatically.`}
              </span>
              {watches.length > 1 && (
                <Button
                  variant="ghost"
                  size="sm"
                  className="ml-auto"
                  aria-label="Stop watching every file"
                  onClick={() => setDropping(watches)}
                >
                  <IconStopWatching aria-hidden />
                  Stop all
                </Button>
              )}
            </div>
            {/* One row per file, each with its own specs beneath - a single
                file gets these too, so every watched file can carry specs. */}
            <ul className="space-y-0.5">
              {watches.map((w) => (
                <li key={w.path} className="space-y-1">
                  <WatchedFileRow
                    watch={w}
                    onStop={() => setDropping([w])}
                    onSaved={(specs, stamp) => {
                      setWatches((prev) => patchWatch(prev, w.path, { specs, stamp }));
                      // Same reasoning as onWatchPatched below: this write's
                      // own fingerprint must not be mistaken for an outside
                      // edit, or the very specs just saved get overwritten
                      // by a reconcile against the last-observed content.
                      setDetected((d) => ({ ...d, [w.path]: stamp }));
                    }}
                  />
                </li>
              ))}
            </ul>
          </div>
        )}
        {watches.length > 0 && (
          <GeneralComments
            watches={watches}
            onSaved={(path, text, stamp) =>
              setWatches((prev) => patchWatch(prev, path, { comment: text, stamp }))
            }
          />
        )}
        {reports.map((r) => (
          <SyncReport
            key={r.path}
            changes={r.changes}
            fileName={r.file}
            warnings={r.warnings}
            intoEmptyQueue={r.intoEmpty}
            onDismiss={() => dismissReport(r.path)}
          />
        ))}
        <div className="border-t border-border/60 pt-3">
          <div className="flex gap-2">
            <Input
              aria-label="Share link"
              placeholder="Paste a share link from a colleague"
              title="Links are one-time use - once imported, the link expires."
              className="flex-1 py-1.5"
              value={shareLink}
              onChange={(e) => setShareLink(e.target.value)}
            />
            <Button
              variant="outline"
              disabled={!shareLink.trim() || importShared.isPending}
              onClick={() => importShared.mutate()}
            >
              <IconImport aria-hidden />
              {importShared.isPending ? "Fetching" : "Import shared"}
            </Button>
          </div>
        </div>
        {warnings.length > 0 && (
          <ul className="max-h-32 space-y-0.5 overflow-y-auto text-xs text-warning">
            {warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        )}
      </section>

      <QueueSection
        org={org}
        project={project}
        pbiId={pbi.id}
        queue={queue}
        setQueue={setQueue}
        flash={flash}
        fileChanges={fileChanges}
        watches={watches}
        recentImports={recents}
        onOpenRecent={(path) => importFile.mutate(path)}
        onForgetRecent={(path) => setRecents(forgetRecentImport(path))}
        // Called both by Stop all and by a submit that emptied the queue.
        // Either way the import is finished, and everything that existed to
        // service it goes with it: the file watches (which would otherwise
        // let a later save refill a queue already dealt with), the change
        // report describing edits that have now been written, and the
        // per-file general comments, which were notes for that review.
        onQueueRestored={(dropped) =>
          setWatches((prev) => [...prev, ...dropped.filter((d) => !prev.some((w) => w.path === d.path))])
        }
        onQueueCleared={() => {
          if (watches.length > 0) dropWatch(watches, false);
          setReports([]);
        }}
        // A bulk change was written into a watched file: move the watch's
        // fingerprint and snapshot forward so the watcher stays silent
        // about our own write, and ownership keeps matching the new titles.
        onWatchPatched={(path, fields) => {
          setWatches((prev) => patchWatch(prev, path, fields));
          // `detected` has to move with it. It holds the fingerprint last
          // OBSERVED for this file, and the staleness test above is a
          // plain inequality - so a watch stamp moved AHEAD of it reads
          // exactly like an outside edit, and the app reports its own
          // write back to itself.
          //
          // Harmless while the queue matches the file, since the sync then
          // finds nothing to do - which is why bulk edits never showed it.
          // After a submit it was not harmless while uploads still emptied
          // the queue: the phantom edit loaded the whole file back in,
          // ringed every case as newly added, and put cases that had just
          // been created back one Create away from a duplicate.
          const moved = fields.stamp;
          if (moved) setDetected((d) => ({ ...d, [path]: moved }));
        }}
      />

      {dropping && (
        <Modal onClose={() => setDropping(null)} className="w-full max-w-md p-4">
          <h2 className="text-sm font-semibold text-text">
            {dropping.length === 1
              ? `Stop watching ${fileName(dropping[0].path)}?`
              : `Stop watching all ${dropping.length} files?`}
          </h2>
          <p className="mt-2 text-sm text-muted">
            {(() => {
              const n = dropping.reduce((sum, w) => sum + w.snapshot.length, 0);
              const files = dropping.length === 1 ? "this file" : "these files";
              return n === 1
                ? `Edits to ${files} will no longer flow into the queue. The 1 case it added is still queued - keep it, or remove it too?`
                : `Edits to ${files} will no longer flow into the queue. The ${n} cases ${dropping.length === 1 ? "it" : "they"} added are still queued - keep them, or remove them too?`;
            })()}
          </p>
          {dropping.length > 1 && (
            <ul className="mt-2 space-y-0.5 text-xs text-faint">
              {dropping.map((w) => (
                <li key={w.path} className="id-mono truncate" title={w.path}>
                  {fileName(w.path)}
                </li>
              ))}
            </ul>
          )}
          <p className="mt-2 text-xs text-faint">
            Cases you typed by hand, or that another watched file also contains, are
            never removed.
          </p>
          <div className="mt-4 flex flex-wrap justify-end gap-2">
            <Button variant="outline" size="sm" onClick={() => setDropping(null)}>
              <IconCancel aria-hidden />
              Cancel
            </Button>
            <Button variant="outline" size="sm" onClick={() => dropWatch(dropping, false)}>
              <IconConfirm aria-hidden />
              Keep the cases
            </Button>
            <Button variant="danger" size="sm" onClick={() => dropWatch(dropping, true)}>
              <IconRemove aria-hidden />
              Remove them too
            </Button>
          </div>
        </Modal>
      )}

      {choice && (
        <Modal onClose={() => setChoice(null)} className="w-full max-w-md p-4">
          <h2 className="text-sm font-semibold text-text">This draft is for a different PBI</h2>
          <p className="mt-2 text-sm text-muted">
            It was shared for{" "}
            <span className="text-text">
              #{choice.pbi_id}
              {choice.pbi_title ? ` ${choice.pbi_title}` : ""}
            </span>
            , but you have <span className="text-text">#{pbi.id} {pbi.title}</span> selected.
          </p>
          <p className="mt-2 text-xs text-faint">
            Queued cases are kept per PBI, so they will appear under whichever you choose.
          </p>
          <div className="mt-4 flex flex-wrap justify-end gap-2">
            <Button variant="outline" size="sm" onClick={() => setChoice(null)}>
              <IconCancel aria-hidden />
              Cancel
            </Button>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                setPendingFor({
                  pbiId: pbi.id,
                  data: choice,
                  extraWarnings: [
                    `This draft was shared for PBI #${choice.pbi_id}, but you loaded it under #${pbi.id} - check before creating.`,
                  ],
                });
                setChoice(null);
              }}
            >
              <IconConfirm aria-hidden />
              Stay on #{pbi.id}
            </Button>
            <Button
              size="sm"
              disabled={!onPickPbi}
              title={onPickPbi ? undefined : "Switching is unavailable here"}
              onClick={() => {
                setPendingFor({ pbiId: choice.pbi_id, data: choice, extraWarnings: [] });
                onPickPbi?.({
                  id: choice.pbi_id,
                  title: choice.pbi_title,
                  work_item_type: choice.pbi_work_item_type,
                  project: choice.project,
                });
                setChoice(null);
              }}
            >
              <IconNext aria-hidden />
              Switch to #{choice.pbi_id}
            </Button>
          </div>
        </Modal>
      )}
    </div>
  );
}
