import type { Profile, ProfileInfo } from "../../bindings";
import { Button } from "../../components/ui/button";
import { Select } from "../../components/ui/select";
import { IconDownload } from "../../lib/actionIcons";
import AddButton from "./AddButton";
import type { SkillRow } from "./browse";
import SkillIcon from "./SkillIcon";

/** The role choice and the kits that role starts with. */
export default function RecommendedCard({
  profiles,
  role,
  onRole,
  kits,
  pending,
  locked,
  onAdd,
  onAddAll,
}: {
  profiles: ProfileInfo[];
  role: Profile | null;
  onRole: (p: Profile) => void;
  /** The kits recommended for `role`. */
  kits: SkillRow[];
  /** Kits `role` will get that aren't published yet. */
  pending: string[];
  locked: boolean;
  onAdd: (row: SkillRow) => void;
  onAddAll: () => void;
}) {
  const toAdd = kits.filter((k) => k.available && !k.installed).length;
  const allAdded = toAdd === 0 && kits.some((k) => k.installed);
  return (
    <section aria-label="Recommended" className="flex flex-col gap-3 rounded-md border border-border bg-surface p-4">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-sm font-semibold text-text">Recommended for</h2>
        <Select
          aria-label="Role"
          className="w-56"
          value={role ?? ""}
          onChange={(e) => onRole(e.target.value as Profile)}
        >
          {role === null && (
            <option value="" disabled>
              Choose your role
            </option>
          )}
          {profiles.map((p) => (
            <option key={p.profile} value={p.profile}>
              {p.label}
            </option>
          ))}
        </Select>
        {role !== null && toAdd > 0 && (
          <Button size="sm" className="ml-auto" disabled={locked} onClick={onAddAll}>
            <IconDownload aria-hidden />
            {`Add all recommended (${toAdd})`}
          </Button>
        )}
        {role !== null && allAdded && <span className="ml-auto text-xs font-medium text-success">All added</span>}
      </div>
      {role === null ? (
        <p className="text-sm text-muted">Choose your role to see what's recommended.</p>
      ) : (
        <ul className="flex flex-col divide-y divide-border">
          {kits.map((k) => (
            <li key={k.key} className="flex items-center gap-3 py-2">
              <SkillIcon row={k.key} />
              <span className="shrink-0 text-sm font-medium text-text">{k.name}</span>
              <span className="min-w-0 flex-1 truncate text-xs text-muted" title={k.description || undefined}>
                {k.description}
              </span>
              <AddButton name={k.name} installed={k.installed} available={k.available} disabled={locked} onAdd={() => onAdd(k)} />
            </li>
          ))}
          {pending.map((label) => (
            <li key={label} className="flex items-center gap-3 py-2">
              <SkillIcon />
              <span className="min-w-0 flex-1 truncate text-sm font-medium text-text">{label}</span>
              <span className="shrink-0 text-xs text-muted">Not on phr-foundry yet</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
