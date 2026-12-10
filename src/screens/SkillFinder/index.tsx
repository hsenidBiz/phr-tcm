import { useState } from "react";
import type { ClaudeState, InstallOutcome } from "../../bindings";
import { Button } from "../../components/ui/button";
import { IconDownload, IconRefresh } from "../../lib/actionIcons";
import { loadSkillProfile, saveSkillProfile } from "../../lib/skillProfile";
import { toast } from "../../lib/toast";
import AddConfirm, { type AddItem } from "./AddConfirm";
import KitCard from "./KitCard";
import { summarize } from "./outcomes";
import ProfilePicker from "./ProfilePicker";
import { useFinderListing, useInstall, useInstallProfile, useRefreshFinder, useUninstall } from "./queries";
import RemoveConfirm from "./RemoveConfirm";

const FOOTER = "Skills install into Claude Code for your user. Start a new Claude Code session, or run /reload-plugins in an open one, to use them.";
const CLAUDE_MISSING = "Claude Code isn't installed on this computer.";
const UNREADABLE = "Claude Code didn't answer, so TCM can't tell which skills are added. Settings → Logs has the details.";
const TOO_OLD = "Update Claude Code to add skills from here.";
// The webview owns this line; the Rust side only reports the version it found.
const tooOldDetail = (version: string) => `You have ${version}; 2.1.287 or later is needed.`;

type Terminal = { message: string; command: string };
type Pending = { kind: "add"; items: AddItem[]; run: () => Promise<InstallOutcome[]> } | { kind: "remove"; plugin: string; marketplace: string };

/** The lines that say why Add is off, or none when it is on. */
function whyLocked(claude: ClaudeState, writesRefused: string | null): string[] {
  switch (claude.kind) {
    case "Missing":
      return [CLAUDE_MISSING];
    case "TooOld":
      return [TOO_OLD, tooOldDetail(claude.version)];
    case "Unreadable":
      return [UNREADABLE];
    case "Ready":
      return writesRefused ? [writesRefused] : [];
  }
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-sm font-semibold text-text">{title}</h2>
      {children}
    </section>
  );
}

/** Skill Finder: add phr-foundry's kits (and a few picks) to Claude Code, by profile. */
export default function SkillFinder() {
  const listing = useFinderListing();
  const refresh = useRefreshFinder();
  const install = useInstall();
  const installProfile = useInstallProfile();
  const uninstall = useUninstall();
  const [profile, setProfile] = useState(loadSkillProfile);
  const [pending, setPending] = useState<Pending | null>(null);
  const [terminals, setTerminals] = useState<Record<string, Terminal>>({});

  if (listing.isError) return <p className="p-4 text-sm text-danger">{listing.error.message}</p>;
  if (!listing.data) return <p className="p-4 text-sm text-muted">Loading</p>;
  const l = listing.data;

  const busy = install.isPending || installProfile.isPending || uninstall.isPending || refresh.isPending;
  const lines = whyLocked(l.claude, l.writes_refused);
  const canChange = lines.length === 0;
  const recommendedFor = (list: { recommended_for: string[] }) => profile !== null && list.recommended_for.includes(profile);
  const toAdd = l.kits.filter((k) => recommendedFor(k) && k.on_foundry && !k.installed);
  const pendingKits = l.pending.filter((p) => profile === null || recommendedFor(p));

  const choose = (p: NonNullable<typeof profile>) => {
    setProfile(p);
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
    setTerminals(Object.fromEntries(s.terminal.map((t) => [t.plugin, { message: t.message, command: t.command }])));
  };

  const confirmAdd = () => {
    if (pending?.kind !== "add") return;
    const { run } = pending;
    setTerminals({});
    run()
      .then(report)
      .catch((e: Error) => toast.error(e.message))
      .finally(() => setPending(null));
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

  const askAdd = (plugin: string, marketplace: string, repo: string, marketplaceKnown: boolean) =>
    setPending({
      kind: "add",
      items: [{ plugin, marketplace, repo, marketplaceKnown }],
      run: async () => [await install.mutateAsync({ marketplace, plugin })],
    });

  const askAddRecommended = () => {
    if (!profile) return;
    setPending({
      kind: "add",
      items: toAdd.map((k) => ({ plugin: k.kit, marketplace: k.marketplace, repo: k.repo, marketplaceKnown: k.marketplace_known })),
      run: () => installProfile.mutateAsync(profile),
    });
  };

  const doRefresh = () => refresh.mutate(undefined, { onError: (e) => toast.error(e.message) });

  return (
    <div className="flex flex-col gap-6 p-4">
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <ProfilePicker profiles={l.profiles} value={profile} onChange={choose} />
          <Button size="sm" variant="ghost" className="ml-auto" disabled={busy} onClick={doRefresh}>
            <IconRefresh aria-hidden />
            {refresh.isPending ? "Refreshing" : "Refresh"}
          </Button>
        </div>
        {lines.map((line) => (
          <p key={line} className="text-xs text-muted">
            {line}
          </p>
        ))}
        {profile === null ? (
          <p className="text-sm text-muted">Pick your profile to see what's recommended.</p>
        ) : toAdd.length > 0 ? (
          <div>
            <Button disabled={!canChange || busy} onClick={askAddRecommended}>
              <IconDownload aria-hidden />
              {`Add recommended skills (${toAdd.length})`}
            </Button>
          </div>
        ) : (
          <p className="text-sm text-success">All recommended skills are added</p>
        )}
      </div>

      <Section title="phr-foundry">
        {l.text_note && <p className="text-xs text-muted">{l.text_note}</p>}
        {l.kits.map((k) => (
          <KitCard
            key={k.kit}
            title={k.kit}
            source={k.repo}
            description={k.description}
            skills={k.skills}
            recommended={recommendedFor(k)}
            state={!k.on_foundry ? "absent" : k.installed ? "added" : "add"}
            enabled={k.enabled}
            canChange={canChange}
            busy={busy}
            terminal={terminals[k.kit]}
            onAdd={() => askAdd(k.kit, k.marketplace, k.repo, k.marketplace_known)}
            onRemove={() => setPending({ kind: "remove", plugin: k.kit, marketplace: k.marketplace })}
          />
        ))}
        {pendingKits.map((p) => (
          <KitCard
            key={p.label}
            title={p.label}
            source="phr-foundry"
            description={null}
            recommended={recommendedFor(p)}
            state="absent"
            enabled
            canChange={canChange}
            busy={busy}
            onAdd={() => {}}
            onRemove={() => {}}
          />
        ))}
      </Section>

      <Section title="Also worth a look">
        {l.picks.map((p) => (
          <KitCard
            key={p.plugin}
            title={p.plugin}
            source={p.repo}
            description={p.blurb}
            recommended={false}
            state={p.installed ? "added" : "add"}
            enabled={p.enabled}
            canChange={canChange}
            busy={busy}
            terminal={terminals[p.plugin]}
            onAdd={() => askAdd(p.plugin, p.marketplace, p.repo, p.marketplace_known)}
            onRemove={() => setPending({ kind: "remove", plugin: p.plugin, marketplace: p.marketplace })}
          />
        ))}
      </Section>

      <p className="text-xs text-muted">{FOOTER}</p>

      {pending?.kind === "add" && <AddConfirm items={pending.items} busy={busy} onConfirm={confirmAdd} onClose={() => !busy && setPending(null)} />}
      {pending?.kind === "remove" && <RemoveConfirm plugin={pending.plugin} busy={busy} onConfirm={confirmRemove} onClose={() => !busy && setPending(null)} />}
    </div>
  );
}
