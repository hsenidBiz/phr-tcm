import { useState } from "react";
import type { InstallOutcome, Profile } from "../../bindings";
import { loadSkillProfile, saveSkillProfile } from "../../lib/skillProfile";
import { toast } from "../../lib/toast";
import AddConfirm, { type AddItem } from "./AddConfirm";
import BrowseSection from "./BrowseSection";
import { rowsOf, type SkillRow } from "./browse";
import { summarize, type TerminalNote } from "./outcomes";
import { useFinderListing, useInstall, useInstallProfile, useRefreshFinder, useUninstall } from "./queries";
import RecommendedCard from "./RecommendedCard";
import RemoveConfirm from "./RemoveConfirm";
import SkillDetails from "./SkillDetails";
import StatusLine, { whyLocked } from "./StatusLine";

const FOOTER = "Skills work in Claude Code, VS Code and Claude Desktop's Code tab. Start a new session to use them.";

type Pending = { kind: "add"; items: AddItem[]; run: () => Promise<InstallOutcome[]> } | { kind: "remove"; plugin: string; marketplace: string };

const addItem = (r: SkillRow): AddItem => ({
  plugin: r.plugin,
  marketplace: r.marketplace,
  repo: r.repo,
  marketplaceKnown: r.marketplaceKnown,
  listed: r.source === "anthropic" ? { author: r.publisher } : undefined,
});

/** Skill Finder: browse the plugins TCM can add to Claude, with a role's recommended kits on top. */
export default function SkillFinder() {
  const listing = useFinderListing();
  const refresh = useRefreshFinder();
  const install = useInstall();
  const installProfile = useInstallProfile();
  const uninstall = useUninstall();
  const [role, setRole] = useState(loadSkillProfile);
  const [pending, setPending] = useState<Pending | null>(null);
  const [terminals, setTerminals] = useState<Record<string, TerminalNote>>({});
  const [openKey, setOpenKey] = useState<string | null>(null);

  if (listing.isError) return <p className="p-4 text-sm text-danger">{listing.error.message}</p>;
  if (!listing.data) return <p className="p-4 text-sm text-muted">Loading</p>;
  const l = listing.data;

  const busy = install.isPending || installProfile.isPending || uninstall.isPending || refresh.isPending;
  const locked = busy || whyLocked(l.claude, l.writes_refused).length > 0;
  const rows = rowsOf(l, role);
  const recommended = rows.filter((r) => r.recommended);
  const open = rows.find((r) => r.key === openKey);
  const notes = [l.text_note, l.official_note].filter((n): n is string => !!n);

  const choose = (p: Profile) => {
    setRole(p);
    saveSkillProfile(p);
  };

  const report = (outcomes: InstallOutcome[]) => {
    if (outcomes.length === 0) {
      toast.info("Nothing was added. Everything recommended is already there.");
      return;
    }
    const s = summarize(outcomes);
    if (s.success) toast.success(s.success);
    s.errors.forEach((e) => toast.error(e));
    setTerminals(Object.fromEntries(s.terminal.map((t) => [t.key, { message: t.message, command: t.command }])));
    // The first one that needs a terminal opens its details; any others are said.
    const [first, ...others] = s.terminal;
    if (first) setOpenKey(first.key);
    others.forEach((t) => toast.error(t.message));
  };

  const confirmAdd = () => {
    if (pending?.kind !== "add") return;
    const { run } = pending;
    setTerminals({});
    // The confirm closes before anything else opens, so the two never share focus.
    run().then(
      (outcomes) => {
        setPending(null);
        report(outcomes);
      },
      (e: Error) => {
        setPending(null);
        toast.error(e.message);
      },
    );
  };

  const confirmRemove = () => {
    if (pending?.kind !== "remove") return;
    setTerminals({});
    uninstall.mutate(
      { marketplace: pending.marketplace, plugin: pending.plugin },
      {
        onSuccess: (o) => (o.ok ? toast.success(o.message) : toast.error(o.message)),
        onError: (e) => toast.error(e.message),
        onSettled: () => setPending(null),
      },
    );
  };

  const askAdd = (r: SkillRow) =>
    setPending({
      kind: "add",
      items: [addItem(r)],
      run: async () => [await install.mutateAsync({ marketplace: r.marketplace, plugin: r.plugin })],
    });

  const askAddRecommended = () => {
    if (!role) return;
    setPending({
      kind: "add",
      items: recommended.filter((r) => r.available && !r.installed).map(addItem),
      run: () => installProfile.mutateAsync(role),
    });
  };

  const doRefresh = () => refresh.mutate(undefined, { onError: (e) => toast.error(e.message) });

  return (
    <div className="flex flex-col gap-5 p-4">
      <StatusLine
        claude={l.claude}
        writesRefused={l.writes_refused}
        refreshing={refresh.isPending}
        busy={busy}
        onRefresh={doRefresh}
      />
      <RecommendedCard
        profiles={l.profiles}
        role={role}
        onRole={choose}
        kits={recommended}
        pending={l.pending.filter((p) => role !== null && p.recommended_for.includes(role)).map((p) => p.label)}
        locked={locked}
        onAdd={askAdd}
        onAddAll={askAddRecommended}
      />
      <BrowseSection rows={rows} notes={notes} locked={locked} onOpen={(r) => setOpenKey(r.key)} onAdd={askAdd} />
      <p className="text-xs text-muted">{FOOTER}</p>

      {open && (
        <SkillDetails
          row={open}
          note={terminals[open.key]}
          locked={locked}
          onAdd={() => askAdd(open)}
          onRemove={() => setPending({ kind: "remove", plugin: open.plugin, marketplace: open.marketplace })}
          onClose={() => setOpenKey(null)}
        />
      )}
      {pending?.kind === "add" && <AddConfirm items={pending.items} busy={busy} onConfirm={confirmAdd} onClose={() => !busy && setPending(null)} />}
      {pending?.kind === "remove" && <RemoveConfirm plugin={pending.plugin} busy={busy} onConfirm={confirmRemove} onClose={() => !busy && setPending(null)} />}
    </div>
  );
}
