// The tester's own test accounts. Entered here, kept in a plain file on
// this machine: the application under test is internal, and the point is
// that every tester runs the same scripts with their own logins. A script
// only ever names an account by its key.
//
// Under the accounts sit the logins the AI assistant PROPOSED for the
// active environment, in a searchable list: the person ticks the ones to
// add, and opens a password field only for a login they want to set one
// for. Left empty, a login uses the password the assistant read from the
// database with it, when it proposed one (in a test environment only; it
// stays in Rust - this screen only learns that there is one), and otherwise
// the environment's default password. A login with neither shows its field
// open, since it cannot be added without one. There is no event when the
// assistant writes a proposal, so the list is read again every time this
// dialog opens.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { toast } from "../../lib/toast";
import { cn } from "../../lib/cn";
import { commands, type Account, type AccountInput, type FillCounts, type FillDbChange, type ProposedAccount } from "../../bindings";
import { Badge } from "../../components/ui/badge";
import { Button } from "../../components/ui/button";
import { Checkbox } from "../../components/ui/checkbox";
import { Input } from "../../components/ui/input";
import { SearchInput } from "../../components/ui/search-input";
import { matchesQuery } from "../../lib/search";
import { Select } from "../../components/ui/select";
import { Modal } from "../../components/ui/modal";
import { MODAL_LARGE } from "./modalWidths";
import AddFromDatabaseDialog from "./AddFromDatabaseDialog";
import {
  IconAdd,
  IconCancel,
  IconClear,
  IconConfirm,
  IconFillFromDatabase,
  IconRemove,
  IconSignIn,
} from "../../lib/actionIcons";
import { runIsGoing, useBackgroundRun } from "../../lib/backgroundRun";
import { dbReadAccessOn } from "../../lib/mcpTools";
import { activeEnvironment, envKeys, useEnvironments } from "../../lib/environments";
import { unwrapStr } from "../../lib/ipc";
import { useCloseOnEnvironmentChange } from "../../hooks/useCloseOnEnvironmentChange";
import { useSetUpEnvironment } from "../../hooks/useSetUpEnvironment";
import { useHoldsUnsavedWork } from "../../hooks/useHoldsUnsavedWork";

/** The small word over each field, shown only while a row is stacked. */
const fieldLabel = "block text-xs font-medium text-muted lg:hidden";

const PROPOSALS_KEY = envKeys.proposals;

/** The accounts just added or replaced, put into the rows on screen: each
 * one's saved version takes the place of the row with its key, or joins
 * the end. Rows the person has been editing and left alone stay exactly as
 * they are. */
function mergeAdded(local: Account[], saved: Account[], keys: string[]): Account[] {
  const out = [...local];
  for (const key of keys) {
    const fresh = saved.find((a) => a.key === key);
    if (!fresh) continue;
    const at = out.findIndex((a) => a.key === key);
    if (at >= 0) out[at] = fresh;
    else out.push(fresh);
  }
  return out;
}

const sameAccount = (a: Account, b: Account) =>
  a.key === b.key && a.label === b.label && a.username === b.username && a.password === b.password;

/** The rows on screen after the saved list changed under the dialog (a
 * password reset by a sign-in check, a run): what the person has not touched
 * takes the saved version; what they edited stays theirs, except the
 * password of a row whose password they did not touch, which is the saved
 * one - so a save never writes an old password back. A row they removed stays
 * removed; a row they added stays. */
export function reseedRows(cur: Account[], baseline: Account[], fresh: Account[]): Account[] {
  const out: Account[] = [];
  for (const f of fresh) {
    const was = baseline.find((b) => b.key === f.key);
    const mine = cur.find((c) => c.key === f.key);
    if (was && !mine) continue;
    if (!mine || !was || sameAccount(mine, was)) out.push(f);
    else out.push(mine.password === was.password ? { ...mine, password: f.password } : mine);
  }
  for (const c of cur) {
    if (!fresh.some((f) => f.key === c.key) && !baseline.some((b) => b.key === c.key)) out.push(c);
  }
  return out;
}

/** What a Sync Database refresh did, in words: "3 passwords updated,
 * 1 unchanged, 1 with no row". Counts only - the app never sends a password
 * to this screen for it. */
export function fillSentence(c: FillCounts): string {
  // Of the updated passwords, the ones that had come from another database:
  // said right beside the count they belong to.
  const elsewhere = c.other_database > 0 ? ` - ${c.other_database} of them came from a different database than before` : "";
  const parts = [
    `${c.updated} ${c.updated === 1 ? "password" : "passwords"} updated${elsewhere}`,
    `${c.unchanged} unchanged`,
    `${c.no_row} with no row`,
  ];
  if (c.hash_only > 0) parts.push(`${c.hash_only} hash only`);
  return parts.join(", ");
}

/** A last check older than this is shown as stale and does not rank. */
const STALE_MS = 7 * 24 * 3600 * 1000;

type TabId = "accounts" | "check" | "proposed";

/** What Check sign-in says for one account while and after it is checked. */
type CheckLine = { text: string; failed: boolean; busy: boolean };

export default function AccountsDialog({
  onClose,
  org = "",
  project = "",
  initialTab,
}: {
  onClose: () => void;
  org?: string;
  project?: string;
  /** The tab the dialog opens on: Proposed, from Waiting for you. It falls
   * back to Accounts while nothing is proposed. */
  initialTab?: "proposed";
}) {
  const qc = useQueryClient();
  // Its rows and typed passwords are one environment's accounts.
  useCloseOnEnvironmentChange(onClose);
  const setUpIn = useSetUpEnvironment();
  const tabIds = useId();
  const tabRefs = useRef<Partial<Record<TabId, HTMLButtonElement | null>>>({});
  // The dialog opens on Accounts, unless asked for the Proposed tab.
  const [tab, setTab] = useState<TabId>(initialTab ?? "accounts");
  // What the accounts file looked like when the list was read: sent back
  // with the save, which is refused when something else changed the file
  // since. Asked before the list, so a change in between is never missed.
  const loadedVersion = useRef<string | null>(null);
  /** Reads the version, then the list, as one: the version is kept only
   * when the list was read too, so it always matches what was read. */
  const readAccounts = async () => {
    const version = await unwrapStr(commands.autoRunAccountsVersion());
    const saved = await unwrapStr(commands.autoRunListAccounts());
    loadedVersion.current = version;
    return saved;
  };
  const existing = useQuery({
    queryKey: ["autorun-accounts"],
    queryFn: readAccounts,
    retry: false,
    refetchOnWindowFocus: true,
  });
  // Read afresh on every open, and again whenever the assistant proposes
  // one while the dialog is open (useAutoRunDataSync).
  const proposed = useQuery({
    queryKey: PROPOSALS_KEY,
    queryFn: async () => (await unwrapStr(commands.envProposals())) ?? [],
    retry: false,
    staleTime: 0,
    refetchOnMount: "always",
  });
  const environment = activeEnvironment(useEnvironments().data);
  const hasDefaultPassword = environment?.has_default_password ?? false;
  // Passwords are looked up from the environment's database only on a test
  // environment: the fill buttons are not there on any other.
  const testEnvironment = environment?.test_environment ?? false;
  const [filling, setFilling] = useState(false);
  /** Add accounts from the database: open after a Sync Database on Accounts. */
  const [picking, setPicking] = useState(false);
  /** The environment's database is not the one the last Fill read: the Fill
   * waits for a yes. `go` is the Fill itself. */
  const [fillAsk, setFillAsk] = useState<{ change: FillDbChange; go: () => Promise<void> } | null>(null);

  // Check sign-in: the saved accounts ticked, the area to walk to, and the
  // words for each. One account at a time, in order - never two sign-ins at
  // once, which could trip the site.
  const projectReady = Boolean(org && project);
  const navView = useQuery({
    queryKey: ["autorun-nav", org, project],
    queryFn: async () => (await unwrapStr(commands.autoRunLoadNav(org, project))) ?? null,
    retry: false,
    enabled: projectReady,
  });
  const lastChecks = useQuery({
    queryKey: ["autorun-sign-in-checks"],
    queryFn: () => unwrapStr(commands.autoRunSignInChecks()),
    retry: false,
  });
  const taken = runIsGoing(useBackgroundRun());
  const [checkPicked, setCheckPicked] = useState<Set<string>>(new Set());
  const [checkArea, setCheckArea] = useState("");
  const [checkLines, setCheckLines] = useState<Record<string, CheckLine>>({});
  const [checking, setChecking] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  const cancelAsked = useRef(false);
  const [rows, setRows] = useState<Account[] | null>(null);
  const [show, setShow] = useState(false);
  /** Remove all asked and waiting on Keep / Remove all. */
  const [askRemoveAll, setAskRemoveAll] = useState(false);
  const [problem, setProblemText] = useState("");
  const problemRef = useRef("");
  const setProblem = (m: string) => {
    problemRef.current = m;
    setProblemText(m);
  };
  // The list as last read, to tell what the person changed from what the
  // saved list did.
  const [baseline, setBaseline] = useState<Account[] | null>(null);
  const baselineRef = useRef<Account[] | null>(null);
  useEffect(() => {
    const fresh = existing.data;
    if (!fresh) return;
    const was = baselineRef.current;
    baselineRef.current = fresh;
    setBaseline(fresh);
    setRows((cur) => (cur === null || was === null ? fresh : reseedRows(cur, was, fresh)));
  }, [existing.data]);

  // The proposals: which are ticked, the password typed for each, the
  // sentence the app answered a refused add with, and the keys that are
  // already accounts and wait on a Replace / Keep answer.
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [proposalProblem, setProposalProblem] = useState("");
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<{
    picks: AccountInput[];
    keys: string[];
    answers: Record<string, boolean>;
  } | null>(null);

  // A switch of environment would lose these: rows edited, added or removed,
  // and on the Proposed tab the ticks and typed passwords.
  const rowsChanged =
    rows !== null &&
    baseline !== null &&
    (rows.length !== baseline.length || rows.some((r) => !baseline.some((b) => sameAccount(b, r))));

  // What the search box holds, and the logins whose password field the
  // person opened with Set password.
  const [query, setQuery] = useState("");
  const [opened, setOpened] = useState<Set<string>>(new Set());
  // A field opened by Set password takes the focus once, after it renders.
  // Not autoFocus: that would also fire when a search brings a row with an
  // open field back, pulling the focus out of the search box mid-word.
  const [focusKey, setFocusKey] = useState<string | null>(null);
  const fields = useRef(new Map<string, HTMLInputElement>());
  useEffect(() => {
    if (focusKey === null) return;
    fields.current.get(focusKey)?.focus();
    setFocusKey(null);
  }, [focusKey]);

  const proposals: ProposedAccount[] = proposed.data ?? [];
  // Only a tick or a password for a login still proposed can be lost: the
  // list is read again while the dialog is open.
  useHoldsUnsavedWork(rowsChanged || proposals.some((p) => picked.has(p.key) || (typed[p.key] ?? "") !== ""));
  const shown = query.trim()
    ? proposals.filter((p) => matchesQuery([p.key, p.label, p.role, p.username], query))
    : proposals;
  const pickedCount = proposals.filter((p) => picked.has(p.key)).length;
  const shownPicked = shown.filter((p) => picked.has(p.key)).length;

  /** Ticks or clears `keys`, leaving every other pick as it is, so a pick
   * made under one search stays through the next. */
  const pick = (keys: string[], on: boolean) =>
    setPicked((cur) => {
      const next = new Set(cur);
      for (const k of keys) {
        if (on) next.add(k);
        else next.delete(k);
      }
      return next;
    });

  /** Where an empty field takes the password from: the database, the
   * environment's default, or nowhere (the login needs one typed). */
  const fallback = (p: ProposedAccount) =>
    p.has_password ? "database" : hasDefaultPassword ? "default" : "none";

  /** Drops the typed password and closes the field, so the login goes back
   * to its database or default password. */
  const unset = (key: string) => {
    setTyped((cur) => Object.fromEntries(Object.entries(cur).filter(([k]) => k !== key)));
    setOpened((cur) => {
      const next = new Set(cur);
      next.delete(key);
      return next;
    });
  };

  /** Reads what the app saved and puts `keys` into the rows. */
  const takeAdded = async (keys: string[]) => {
    const saved = await readAccounts();
    qc.setQueryData(["autorun-accounts"], saved);
    setRows((r) => mergeAdded(r ?? saved, saved, keys));
    await qc.invalidateQueries({ queryKey: PROPOSALS_KEY });
  };

  const addSelected = async () => {
    const picks: AccountInput[] = proposals
      .filter((p) => picked.has(p.key))
      .map((p) => ({ key: p.key, label: p.label, username: p.username, password: typed[p.key] ?? "" }));
    if (picks.length === 0) return;
    setProposalProblem("");
    setBusy(true);
    try {
      // Answers the keys that are already accounts and need a Replace
      // answer; the rest are written. A pick with no password and no
      // default refuses the WHOLE call, in a sentence naming the key.
      const confirm = await unwrapStr(commands.envAddProposals(picks, [], setUpIn()));
      const added = picks.map((p) => p.key).filter((k) => !confirm.includes(k));
      await takeAdded(added);
      // What went in is no longer a pick; a key waiting on its answer stays
      // ticked, with its typed password.
      setPicked((cur) => new Set([...cur].filter((k) => !added.includes(k))));
      setTyped((cur) => Object.fromEntries(Object.entries(cur).filter(([k]) => !added.includes(k))));
      if (confirm.length > 0) {
        // The Replace / Keep questions are on this tab: stay for them.
        setAsking({ picks: picks.filter((p) => confirm.includes(p.key)), keys: confirm, answers: {} });
      } else if (added.length > 0) {
        setTab("accounts");
      }
    } catch (e) {
      // Nothing was written: the ticks and the typed passwords stay for
      // the person to finish.
      setProposalProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  /** One Replace / Keep answer. When the last key is answered, the
   * confirmed ones are sent with `replace` naming exactly them. */
  const answer = async (key: string, replace: boolean) => {
    if (!asking) return;
    const answers = { ...asking.answers, [key]: replace };
    if (!asking.keys.every((k) => k in answers)) {
      setAsking({ ...asking, answers });
      return;
    }
    const yes = asking.keys.filter((k) => answers[k]);
    const kept = asking.keys.filter((k) => !answers[k]);
    setAsking(null);
    setPicked((cur) => new Set([...cur].filter((k) => !kept.includes(k))));
    setTyped((cur) => Object.fromEntries(Object.entries(cur).filter(([k]) => !kept.includes(k))));
    if (yes.length === 0) return;
    setProposalProblem("");
    setBusy(true);
    try {
      await unwrapStr(
        commands.envAddProposals(
          asking.picks.filter((p) => yes.includes(p.key)),
          yes,
          setUpIn(),
        ),
      );
      await takeAdded(yes);
      setPicked((cur) => new Set([...cur].filter((k) => !yes.includes(k))));
      setTyped((cur) => Object.fromEntries(Object.entries(cur).filter(([k]) => !yes.includes(k))));
      setTab("accounts");
    } catch (e) {
      setProposalProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  /** Sync Database: runs the lookup in the app and says what
   * it did. The failure sentence (which points at Edit environments) is shown
   * as it comes. The lists are read again by the screen's own queries, so no
   * password crosses here as part of it. */
  const fill = async (
    run: () => Promise<FillCounts>,
    reload: () => Promise<unknown>,
    onProblem: (m: string) => void,
  ): Promise<boolean> => {
    onProblem("");
    setFilling(true);
    try {
      const counts = await run();
      toast.success(fillSentence(counts));
      await reload();
      return true;
    } catch (e) {
      const m = e instanceof Error ? e.message : String(e);
      onProblem(m);
      toast.error(m);
      return false;
    } finally {
      setFilling(false);
    }
  };

  /** The first Fill after the environment's database changed asks first: the
   * passwords would come from a database the last Fill did not read. A
   * question that cannot be asked is not a reason to refuse the Fill. */
  const askThenFill = async (go: () => Promise<void>) => {
    let change: FillDbChange | null = null;
    try {
      change = await unwrapStr(commands.envFillDbChange());
    } catch {
      change = null;
    }
    if (change) setFillAsk({ change, go });
    else await go();
  };

  const fillProposals = () =>
    askThenFill(async () => {
      await fill(
        () => unwrapStr(commands.envFillProposalPasswords(dbReadAccessOn(), setUpIn())),
        () => qc.invalidateQueries({ queryKey: PROPOSALS_KEY }),
        setProposalProblem,
      );
    });

  /** Sync Database on Accounts: refreshes every saved account's password (this
   * tab has no selection, so none picked means all), then opens the picker for
   * adding accounts from the database. A refusal opens no picker. With no
   * saved account there is nothing to refresh, so the refresh is skipped. */
  const syncAccounts = () =>
    askThenFill(async () => {
      if (savedAccounts.length === 0) {
        // Nothing saved to refresh: no refresh, no error. The picker needs a
        // test environment and reading on, so ask for its list first; a
        // refusal is shown and opens no picker.
        setProblem("");
        setFilling(true);
        try {
          await unwrapStr(commands.envListDbLogins("", dbReadAccessOn()));
          setPicking(true);
        } catch (e) {
          setProblem(e instanceof Error ? e.message : String(e));
        } finally {
          setFilling(false);
        }
        return;
      }
      const ran = await fill(
        () => unwrapStr(commands.envFillAccountPasswords([], dbReadAccessOn(), setUpIn())),
        () => qc.invalidateQueries({ queryKey: ["autorun-accounts"] }),
        setProblem,
      );
      if (ran) setPicking(true);
    });

  const dismiss = async () => {
    setProposalProblem("");
    setBusy(true);
    try {
      await unwrapStr(commands.envDismissProposals(setUpIn()));
      setPicked(new Set());
      setTyped({});
      setOpened(new Set());
      setAsking(null);
      await qc.invalidateQueries({ queryKey: PROPOSALS_KEY });
    } catch (e) {
      setProposalProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const savedAccounts = existing.data ?? [];
  const areaNames = Array.from(new Set((navView.data?.modules ?? []).map((m) => m.area)));
  const checkCount = savedAccounts.filter((a) => checkPicked.has(a.key)).length;

  /** Ends the check going: it stops after the account it is on. */
  const cancelCheck = async () => {
    cancelAsked.current = true;
    setCancelled(true);
    await commands.autoRunCancelCheckSignIn().catch(() => {});
  };

  /** Checks the ticked accounts in order, each in a browser of its own. */
  const checkSignIn = async () => {
    const keys = savedAccounts.filter((a) => checkPicked.has(a.key)).map((a) => a.key);
    if (keys.length === 0) return;
    setChecking(true);
    setCancelled(false);
    cancelAsked.current = false;
    setCheckLines({});
    for (const key of keys) {
      if (cancelAsked.current) break;
      setCheckLines((cur) => ({ ...cur, [key]: { text: "Checking...", failed: false, busy: true } }));
      let line: CheckLine;
      let refused = false;
      try {
        const done = await unwrapStr(
          commands.autoRunCheckSignIn(org, project, key, checkArea || null, dbReadAccessOn(), setUpIn()),
        );
        line = {
          text: done.summary,
          failed: !done.check.signed_in || done.check.area?.kind === "stopped",
          busy: false,
        };
      } catch (e) {
        line = { text: e instanceof Error ? e.message : String(e), failed: true, busy: false };
        refused = true;
      }
      setCheckLines((cur) => ({ ...cur, [key]: line }));
      // The first refusal is the answer for all that follow: they would
      // only say it again.
      if (refused) break;
    }
    setChecking(false);
    await qc.invalidateQueries({ queryKey: ["autorun-sign-in-checks"] });
    // A check can reset an expired password: read the list again so a save
    // does not write the old one back.
    await qc.invalidateQueries({ queryKey: ["autorun-accounts"] });
  };

  const save = useMutation({
    mutationFn: async () => {
      const sent = rows ?? [];
      const done = await unwrapStr(commands.autoRunSaveAccounts(sent, loadedVersion.current, setUpIn()));
      return { ...done, sent };
    },
    onSuccess: async ({ dropped, made, sent }) => {
      const sessions = dropped.length > 0 ? ` Saved sessions dropped for: ${dropped.join(", ")}.` : "";
      if (made.length > 0) {
        // A key was made from a login: stay, so the person sees it. The list
        // is read again for its passwords and version; if that fails the
        // rows take the made keys and the version is unknown until a reload.
        let accounts: Account[];
        try {
          accounts = await readAccounts();
        } catch {
          loadedVersion.current = null;
          accounts = sent.map((a, i) => {
            const key = made.find((m) => m.index === i)?.key;
            return key === undefined ? a : { ...a, key };
          });
        }
        baselineRef.current = accounts;
        setBaseline(accounts);
        setRows(accounts);
        qc.setQueryData(["autorun-accounts"], accounts);
        toast.success(`Accounts saved. Keys made from the login: ${made.map((m) => m.key).join(", ")}.${sessions}`);
        return;
      }
      qc.invalidateQueries({ queryKey: ["autorun-accounts"] });
      toast.success(`Accounts saved.${sessions}`);
      onClose();
    },
    onError: (e) => setProblem(e instanceof Error ? e.message : String(e)),
  });

  const edit = (i: number, patch: Partial<Account>) =>
    setRows((r) => (r ?? []).map((a, j) => (j === i ? { ...a, ...patch } : a)));
  // Used only for the Remove button, where naming the account by its own
  // key ("Remove admin") reads better than "Remove account 1". The four
  // row fields below are named by POSITION instead - see the comment
  // there for why.
  const who = (a: Account, i: number) => a.key.trim() || `account ${i + 1}`;
  const blocked = existing.isLoading || existing.isError || rows === null;
  // Nothing to save until the person has changed something.
  const changed =
    rows !== null &&
    baseline !== null &&
    (rows.length !== baseline.length || rows.some((r, i) => !sameAccount(r, baseline[i])));

  const tabs: { id: TabId; label: string; count?: number }[] = [
    { id: "accounts", label: "Accounts" },
    { id: "check", label: "Check sign-in" },
    ...(proposals.length > 0 ? [{ id: "proposed" as const, label: "Proposed", count: proposals.length }] : []),
  ];
  // The Proposed tab goes with its last proposal: fall back to Accounts.
  const view: TabId = tab === "proposed" && proposals.length === 0 ? "accounts" : tab;
  // Stored too, so a proposal that arrives later does not pull the view
  // back; focus goes to the Accounts tab when it was in the vanished panel.
  useEffect(() => {
    if (tab !== "proposed" || proposed.data === undefined || proposals.length > 0) return;
    setTab("accounts");
    const at = document.activeElement;
    if (!at || at === document.body) tabRefs.current.accounts?.focus();
  }, [tab, proposed.data, proposals.length]);
  const onTabKey = (e: KeyboardEvent<HTMLButtonElement>, i: number) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const last = tabs.length - 1;
    const next =
      e.key === "ArrowRight" ? (i === last ? 0 : i + 1)
      : e.key === "ArrowLeft" ? (i === 0 ? last : i - 1)
      : e.key === "Home" ? 0
      : e.key === "End" ? last
      : null;
    if (next === null) return;
    e.preventDefault();
    const id = tabs[next].id;
    setTab(id);
    tabRefs.current[id]?.focus();
  };

  return (
    <Modal onClose={onClose} className={`${MODAL_LARGE} flex flex-col gap-3 p-5`}>
      {picking && (
        <AddFromDatabaseDialog
          onClose={() => setPicking(false)}
          onAdded={async () => {
            qc.setQueryData(["autorun-accounts"], await readAccounts());
          }}
        />
      )}
      {fillAsk && (
        <Modal onClose={() => setFillAsk(null)} label="Sync from the new database?" className="w-full max-w-md space-y-4 p-5">
          <h2 className="text-sm font-semibold text-text">Sync from the new database?</h2>
          <p className="text-xs text-muted">
            This environment now uses {fillAsk.change.to} instead of {fillAsk.change.from}. Sync from the new
            database?
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" size="sm" onClick={() => setFillAsk(null)}>
              <IconCancel aria-hidden />
              Cancel
            </Button>
            <Button
              size="sm"
              onClick={() => {
                const go = fillAsk.go;
                setFillAsk(null);
                void go();
              }}
            >
              <IconConfirm aria-hidden />
              Sync
            </Button>
          </div>
        </Modal>
      )}
      <div>
        <h2 className="text-sm font-semibold text-text">Accounts</h2>
        <p className="mt-1 text-xs text-muted">
          Your own test accounts, kept on this machine. A script names an account by its key, so the same
          script works for every tester with their own login.
        </p>
      </div>
      {existing.isError && <p className="text-xs text-danger">{existing.error.message}</p>}
      {/* The tab pattern of the Auto Test screen: only the chosen tab is in
          the Tab order, and the arrow keys move along. */}
      <div role="tablist" aria-label="Accounts sections" className="flex shrink-0 gap-1 border-b border-border">
        {tabs.map(({ id, label, count }, i) => {
          const isOn = view === id;
          return (
            <button
              key={id}
              ref={(el) => {
                tabRefs.current[id] = el;
              }}
              id={`${tabIds}-${id}-tab`}
              type="button"
              role="tab"
              aria-selected={isOn}
              aria-controls={isOn ? `${tabIds}-${id}-panel` : undefined}
              tabIndex={isOn ? 0 : -1}
              className={cn(
                "-mb-px border-b-2 px-3 py-1.5 text-sm font-medium transition-colors",
                isOn ? "border-accent text-text" : "border-transparent text-muted hover:text-accent",
              )}
              onClick={() => setTab(id)}
              onKeyDown={(e) => onTabKey(e, i)}
            >
              <span className="label-trim">
                {label}
                {count != null && (
                  <>
                    {" "}
                    <span className="text-xs text-faint">{count}</span>
                  </>
                )}
              </span>
            </button>
          );
        })}
      </div>
      <div
        role="tabpanel"
        id={`${tabIds}-${view}-panel`}
        aria-labelledby={`${tabIds}-${view}-tab`}
        className="min-h-0 flex-1 space-y-2 overflow-auto"
      >
        {view === "accounts" && rows?.length === 0 && <p className="text-xs text-muted">No accounts yet.</p>}
        {/* Column names for the one-line layout. Hidden from assistive
            tech: every field already carries its own name. */}
        {view === "accounts" && (rows?.length ?? 0) > 0 && (
          <div
            aria-hidden
            className="hidden grid-cols-[1fr_1.6fr_1fr_1fr_2.5rem] gap-2 text-xs font-medium text-muted lg:grid"
          >
            <span>Key</span>
            <span>Name</span>
            <span>Username</span>
            <span>Password</span>
            <span />
          </div>
        )}
        {view === "accounts" && (rows ?? []).map((a, i) => {
          // Row fields are named by POSITION ("Key for account 1"), not by
          // the account's own key: naming them after the key would change
          // the field's accessible name out from under a screen reader
          // user mid-edit, right as the key is being typed.
          const pos = `account ${i + 1}`;
          return (
            // One column on a narrow window, two on a medium one, the full
            // row of four plus Remove only where there is room for it -
            // four fixed columns squashed every field to a sliver.
            <div
              key={i}
              className="grid grid-cols-1 items-center gap-2 border-b border-border/60 pb-2 last:border-b-0 sm:grid-cols-2 lg:grid-cols-[1fr_1.6fr_1fr_1fr_2.5rem] lg:border-b-0 lg:pb-0"
            >
              {/* A visible word over each field while the row is stacked
                  (below lg), where a placeholder alone vanishes the moment
                  the field has a value. On one line the header row above
                  names the columns instead. The aria-label still wins as
                  the accessible name, and it starts with the same word. */}
              <label className="space-y-1">
                <span className={fieldLabel}>Key</span>
                <Input aria-label={`Key for ${pos}`} placeholder="From the login" value={a.key}
                  onChange={(e) => edit(i, { key: e.target.value })} />
              </label>
              <label className="space-y-1">
                <span className={fieldLabel}>Name</span>
                <Input aria-label={`Name for ${pos}`} placeholder="HR Admin" value={a.label}
                  onChange={(e) => edit(i, { label: e.target.value })} />
              </label>
              <label className="space-y-1">
                <span className={fieldLabel}>Username</span>
                <Input aria-label={`Username for ${pos}`} placeholder="Username" value={a.username}
                  onChange={(e) => edit(i, { username: e.target.value })} />
              </label>
              <label className="space-y-1">
                <span className={fieldLabel}>Password</span>
                <Input aria-label={`Password for ${pos}`} placeholder="Password" value={a.password}
                  type={show ? "text" : "password"} onChange={(e) => edit(i, { password: e.target.value })} />
              </label>
              <Button size="sm" variant="ghost" aria-label={`Remove ${who(a, i)}`}
                className="justify-self-end sm:col-span-2 lg:col-span-1"
                onClick={() => setRows((r) => (r ?? []).filter((_, j) => j !== i))}>
                <IconRemove aria-hidden />
              </Button>
            </div>
          );
        })}
        {view === "check" && (
          <section aria-label="Check sign-in" className="space-y-2">
            {changed && (
              <p className="text-xs text-warning">
                Save your changes on the Accounts tab first - Check sign-in uses the saved accounts.
              </p>
            )}
            <p className="text-xs text-muted">Signs each ticked account in, one after another, and reports where each one got to.</p>
            {savedAccounts.length === 0 && <p className="text-xs text-muted">No saved accounts to check yet.</p>}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label className="flex items-center gap-2 text-xs text-muted">
                Walk to
                <Select
                  aria-label="Walk to"
                  className="w-64"
                  triggerClassName="py-1.5 text-xs"
                  value={checkArea}
                  disabled={!projectReady || checking}
                  onChange={(e) => setCheckArea(e.target.value)}
                >
                  <option value="">Sign-in only</option>
                  {areaNames.map((name) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
                </Select>
              </label>
              <div className="flex items-center gap-3 text-xs text-muted">
                <label className="flex items-center gap-2">
                  <Checkbox
                    checked={savedAccounts.length > 0 && checkCount === savedAccounts.length}
                    indeterminate={checkCount > 0}
                    disabled={checking || savedAccounts.length === 0}
                    ariaLabel="Select all accounts to check"
                    onCheckedChange={(on) =>
                      setCheckPicked(on ? new Set(savedAccounts.map((a) => a.key)) : new Set())
                    }
                  />
                  Select all
                </label>
                <span>
                  {checkCount} of {savedAccounts.length} ticked
                </span>
              </div>
            </div>
            <ul className="divide-y divide-border rounded-md border border-border" role="status" aria-live="polite">
              {savedAccounts.map((a) => {
                const line = checkLines[a.key];
                const mark = lastChecks.data?.[a.key];
                const name = a.label.trim() || a.key;
                const markStale = mark ? Date.now() - (mark.checked_ms ?? 0) > STALE_MS : false;
                // A stale result no longer ranks, so it is never green.
                const markOk = mark && !markStale
                  ? mark.area ? mark.reached : mark.signed_in === true
                  : false;
                return (
                  <li key={a.key} className="grid grid-cols-[auto_minmax(0,1fr)_auto_minmax(0,2fr)] items-center gap-3 px-3 py-2 text-xs">
                    <Checkbox
                      checked={checkPicked.has(a.key)}
                      onCheckedChange={(on) =>
                        setCheckPicked((cur) => {
                          const next = new Set(cur);
                          if (on) next.add(a.key);
                          else next.delete(a.key);
                          return next;
                        })
                      }
                      ariaLabel={`Check ${a.key}`}
                      disabled={checking}
                    />
                    <span className="truncate text-text" title={name}>{name}</span>
                    <span className="id-mono max-w-[10rem] truncate text-[11px] text-muted" title={a.key}>{a.key}</span>
                    {line ? (
                      <span
                        className={cn("truncate text-right", line.failed ? "text-danger" : line.busy ? "text-muted" : "text-success")}
                        title={line.text}
                      >
                        {line.text}
                      </span>
                    ) : mark ? (
                      <span
                        className={cn("truncate text-right", markOk ? "text-success" : "text-muted")}
                        title={`${mark.outcome} · ${new Date(mark.checked_ms ?? 0).toLocaleString()}${markStale ? " (stale)" : ""}`}
                      >
                        {mark.outcome} · {new Date(mark.checked_ms ?? 0).toLocaleDateString()}
                        {markStale ? " (stale)" : ""}
                      </span>
                    ) : (
                      <span className="text-right text-muted">Not checked yet</span>
                    )}
                  </li>
                );
              })}
            </ul>
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                variant="outline"
                disabled={checkCount === 0 || checking || taken || !projectReady}
                title={
                  taken
                    ? "A run or a discovery is using the Auto Test browser"
                    : !projectReady
                      ? "Pick a project first"
                      : undefined
                }
                onClick={checkSignIn}
              >
                <IconSignIn aria-hidden />
                {checking ? "Checking" : `Check sign-in (${checkCount})`}
              </Button>
              {checking && (
                <Button size="sm" variant="ghost" disabled={cancelled} onClick={cancelCheck}>
                  <IconCancel aria-hidden />
                  Cancel check
                </Button>
              )}
            </div>
          </section>
        )}
        {view === "proposed" && (
          <section className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-xs font-semibold text-text">Proposed by the assistant ({proposals.length})</h3>
              <SearchInput
                aria-label="Search proposed logins"
                placeholder="Search logins"
                value={query}
                onChange={setQuery}
                className="w-48"
              />
            </div>
            <p className="text-xs text-muted">Each login uses its password from the database unless you set one.</p>
            <div className="flex items-center justify-between gap-2 text-xs text-muted">
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={shown.length > 0 && shownPicked === shown.length}
                  indeterminate={shownPicked > 0}
                  disabled={shown.length === 0}
                  ariaLabel="Select all shown"
                  onCheckedChange={(on) => pick(shown.map((p) => p.key), on)}
                />
                Select all shown
              </label>
              <span>{pickedCount} selected</span>
            </div>
            <div className="max-h-[50vh] overflow-y-auto rounded-md border border-border">
              {shown.length === 0 ? (
                <p className="p-3 text-xs text-muted">No logins match "{query.trim()}".</p>
              ) : (
                <ul className="divide-y divide-border">
                  {shown.map((p) => {
                    const from = fallback(p);
                    const value = typed[p.key] ?? "";
                    // A login with nothing to fall back on keeps its field
                    // open: it cannot be added without a password.
                    const fieldOpen = from === "none" || opened.has(p.key) || value !== "";
                    const details = [p.label, p.role, p.username].filter((d): d is string => !!d);
                    return (
                      <li key={p.key} className="space-y-1.5 px-2 py-1.5">
                        <div className="flex items-center gap-2">
                          <Checkbox
                            checked={picked.has(p.key)}
                            ariaLabel={`Add ${p.key}`}
                            onCheckedChange={(on) => pick([p.key], on)}
                          />
                          {/* The login in a column of its own, so the names line up
                              down the list instead of starting wherever each
                              login ends. */}
                          <div className="flex min-w-0 flex-1 items-baseline gap-3 text-xs">
                            <span className="id-mono w-32 shrink-0 truncate font-medium text-text" title={p.key}>
                              {p.key}
                            </span>
                            <span className="min-w-0 truncate">
                              {details.map((d, i) => (
                                <span key={i} className={i === 0 ? "text-text" : "text-muted"}>
                                  {i === 0 ? "" : " - "}
                                  {d}
                                </span>
                              ))}
                            </span>
                          </div>
                          {value !== "" ? (
                            <Badge className="shrink-0 bg-accent/15 text-accent">Password set</Badge>
                          ) : from === "database" ? (
                            <Badge className="shrink-0 bg-success/15 text-success">From database</Badge>
                          ) : from === "default" ? (
                            <Badge className="shrink-0">Default password</Badge>
                          ) : (
                            <Badge className="shrink-0 bg-warning/15 text-warning">Needs a password</Badge>
                          )}
                          {!fieldOpen && (
                            <Button
                              size="sm"
                              variant="ghost"
                              aria-label={`Set password for ${p.key}`}
                              className="shrink-0 px-2 py-1"
                              onClick={() => {
                                setOpened((cur) => new Set(cur).add(p.key));
                                setFocusKey(p.key);
                              }}
                            >
                              Set password
                            </Button>
                          )}
                        </div>
                        {p.no_password && (
                          <p className="pl-6 text-xs text-muted">No password from the assistant: {p.no_password}</p>
                        )}
                        {p.marks.length > 0 && (
                          <p className="pl-6 text-xs text-warning">Checked against the site: {p.marks.join(", ")}</p>
                        )}
                        {fieldOpen && (
                          <div className="flex items-center gap-2 pl-6">
                            <Input
                              aria-label={`Password for proposed ${p.key}`}
                              placeholder="Password"
                              value={value}
                              type={show ? "text" : "password"}
                              ref={(el) => {
                                if (el) fields.current.set(p.key, el);
                                else fields.current.delete(p.key);
                              }}
                              onChange={(e) => setTyped((cur) => ({ ...cur, [p.key]: e.target.value }))}
                              className="h-8 min-w-0 flex-1 py-1 text-xs"
                            />
                            {from !== "none" && (
                              <Button
                                size="sm"
                                variant="ghost"
                                aria-label={`${from === "database" ? "Use database password" : "Use default password"} for ${p.key}`}
                                className="shrink-0 px-2 py-1"
                                onClick={() => unset(p.key)}
                              >
                                {from === "database" ? "Use database password" : "Use default password"}
                              </Button>
                            )}
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}
            </div>
            {asking && (
              <div className="space-y-1 rounded-md border border-border bg-surface-2 p-2">
                {asking.keys.map((key) => (
                  <div key={key} className="flex flex-wrap items-center gap-2 text-xs">
                    <p className="text-text">Replace {key}?</p>
                    {key in asking.answers ? (
                      <span className="text-faint">{asking.answers[key] ? "will be replaced" : "kept as it is"}</span>
                    ) : (
                      <>
                        <Button size="sm" variant="outline" aria-label={`Replace ${key}`} onClick={() => answer(key, true)}>
                          <IconConfirm aria-hidden />
                          Replace
                        </Button>
                        <Button size="sm" variant="ghost" aria-label={`Keep ${key}`} onClick={() => answer(key, false)}>
                          <IconCancel aria-hidden />
                          Keep
                        </Button>
                      </>
                    )}
                  </div>
                ))}
              </div>
            )}
            {proposalProblem && <p className="text-xs text-danger">{proposalProblem}</p>}
            <div className="flex items-center gap-2">
              <Button
                size="sm"
                variant="outline"
                disabled={busy || pickedCount === 0 || asking !== null || rows === null}
                onClick={addSelected}
              >
                <IconAdd aria-hidden />
                Add selected ({pickedCount})
              </Button>
              {testEnvironment && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={busy || filling}
                  title="Reads each proposed login's password from the environment's database again"
                  onClick={fillProposals}
                >
                  <IconFillFromDatabase aria-hidden />
                  {filling ? "Syncing" : "Sync Database"}
                </Button>
              )}
              <Button size="sm" variant="ghost" disabled={busy} onClick={dismiss}>
                <IconClear aria-hidden />
                Dismiss
              </Button>
            </div>
          </section>
        )}
      </div>
      <div className="flex items-center gap-3">
        {view === "accounts" && (
          <Button size="sm" variant="outline" disabled={blocked}
            onClick={() => setRows((r) => [...(r ?? []), { key: "", label: "", username: "", password: "" }])}>
            <IconAdd aria-hidden />
            Add account
          </Button>
        )}
        {view === "accounts" && (rows?.length ?? 0) > 0 && !askRemoveAll && (
          <Button size="sm" variant="ghost" disabled={blocked}
            onClick={() => setAskRemoveAll(true)}>
            <IconRemove aria-hidden />
            Remove all
          </Button>
        )}
        {view === "accounts" && askRemoveAll && (
          <div role="group" aria-label="Remove all accounts" className="flex items-center gap-2 text-xs">
            <p className="text-text">{rows?.length === 1 ? "Remove the 1 account?" : `Remove all ${rows?.length ?? 0} accounts?`} They are removed when you save.</p>
            <Button size="sm" variant="ghost" onClick={() => setAskRemoveAll(false)}>
              <IconCancel aria-hidden />
              Keep
            </Button>
            <Button size="sm" variant="outline"
              onClick={() => { setRows([]); setAskRemoveAll(false); }}>
              <IconRemove aria-hidden />
              Remove all
            </Button>
          </div>
        )}
        {view === "accounts" && testEnvironment && (
          <Button
            size="sm"
            variant="outline"
            disabled={blocked || changed || filling}
            title={
              changed
                ? "Save your changes first - this fills the saved accounts"
                : "Refreshes every saved account's password from the environment's database, then lets you add accounts from it"
            }
            onClick={syncAccounts}
          >
            <IconFillFromDatabase aria-hidden />
            {filling ? "Syncing" : "Sync Database"}
          </Button>
        )}
        {/* Only where a password field is: Accounts, and the proposed logins. */}
        {view !== "check" && (
          <label className="flex items-center gap-2 text-xs text-muted">
            <Checkbox checked={show} onCheckedChange={setShow} ariaLabel="Show passwords" />
            Show passwords
          </label>
        )}
      </div>
      {problem && <p className="text-xs text-danger">{problem}</p>}
      <div className="flex justify-end gap-2 border-t border-border pt-3">
        <Button size="sm" variant="ghost" onClick={onClose}>
          <IconCancel aria-hidden />
          Cancel
        </Button>
        <Button size="sm" disabled={blocked || !changed || save.isPending} onClick={() => { setProblem(""); save.mutate(); }}>
          <IconConfirm aria-hidden />
          {save.isPending ? "Saving" : "Save accounts"}
        </Button>
      </div>
    </Modal>
  );
}
