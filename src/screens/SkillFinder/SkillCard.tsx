import { Badge } from "../../components/ui/badge";
import AddButton from "./AddButton";
import type { SkillRow } from "./browse";
import SkillIcon from "./SkillIcon";

/** "2 skills" for a kit, the publisher for Anthropic's, else where it comes from. */
function metaOf(row: SkillRow): string {
  if (row.skills.length > 0) return `${row.skills.length} ${row.skills.length === 1 ? "skill" : "skills"}`;
  if (row.source === "anthropic") return row.publisher ? `by ${row.publisher}` : "Anthropic's list";
  return row.source === "foundry" ? row.marketplace : row.repo;
}

export default function SkillCard({
  row,
  locked,
  onOpen,
  onAdd,
}: {
  row: SkillRow;
  locked: boolean;
  onOpen: () => void;
  onAdd: () => void;
}) {
  const meta = metaOf(row);
  return (
    <li className="flex min-w-0 flex-col gap-2 rounded-md border border-border bg-surface p-3">
      <div className="flex min-w-0 items-center gap-2">
        <SkillIcon row={row.key} />
        <h3 className="min-w-0 flex-1">
          <button
            type="button"
            title={row.name}
            onClick={onOpen}
            className="block max-w-full truncate rounded text-left text-sm font-semibold text-text hover:text-accent focus-visible:outline-2 focus-visible:outline-accent"
          >
            {row.name}
          </button>
        </h3>
        {row.recommended && <Badge className="shrink-0">Recommended</Badge>}
      </div>
      <p className="line-clamp-3 break-words text-xs text-muted">{row.description}</p>
      <div className="mt-auto flex items-center justify-between gap-2 pt-1">
        <span className="min-w-0 truncate text-xs text-muted" title={meta}>
          {meta}
        </span>
        <AddButton name={row.name} installed={row.installed} available={row.available} disabled={locked} onAdd={onAdd} />
      </div>
    </li>
  );
}
